//! What the school and clinic are paid: tuition for teaching that was done,
//! and a fee for each visit to a doctor who is at work.

use std::path::PathBuf;
use std::sync::Arc;

use mk_core::canon::CanonLocked;
use mk_engine::humans::ActionKind;
use mk_engine::regional::actions::{NativeTimedActionCommand, TimedActionRequest};
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::life::IslandLife;
use mk_engine::regional::services::ServiceModels;
use mk_engine::regional::town::{household_of, HEALTH, SCHOOL};
use mk_engine::validation::ReferenceLibrary;
use mk_island::{IslandProfile, IslandScenario};

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn island() -> IslandLife {
    let mut scenario =
        IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
    scenario.profile = IslandProfile::test_small();
    scenario.seed = [0; 32];
    scenario.seed[0] = 16;
    scenario.canon_path = repo("fixtures/island/canon.json");
    scenario.spin_up_years = 0;
    scenario.estate_patch.tree_cap = 50;
    let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"));
    IslandLife::bootstrap(scenario, canon).expect("test island bootstraps")
}

fn models() -> ServiceModels {
    let library = ReferenceLibrary::load(&repo("fixtures/reference")).expect("packs");
    ServiceModels::from_reference(&library).expect("prices")
}

fn balance(life: &IslandLife, holder: Holder) -> i64 {
    life.money.as_ref().unwrap().ledger.balance(&holder)
}

#[test]
fn tuition_is_only_for_teaching_that_was_done() {
    let m = models();
    let month = 30 * 86_400;
    let whole = m.tuition_cents(1, month, 1.0);
    assert_eq!(m.tuition_cents(1, month, 0.0), 0);
    assert_eq!(m.tuition_cents(0, month, 1.0), 0);
    assert!((m.tuition_cents(1, month, 0.5) * 2 - whole).abs() <= 1);
    // Twelve-odd months make a year's $14,200.
    let year = whole as f64 * 365.25 / 30.0;
    assert!((year - 1_420_000.0).abs() < 100.0, "{year}");
}

/// The doctor at work in the town, and a neighbour whose household needs
/// one, with money.
fn a_patient_and_the_doctor(life: &mut IslandLife) -> String {
    let town = life.town_cell.unwrap();
    let doctor = life
        .money
        .as_ref()
        .unwrap()
        .enterprise(HEALTH)
        .unwrap()
        .staff[0]
        .person
        .clone();
    let homes = &mut life.housing.as_mut().unwrap().homes;
    let home = homes
        .iter_mut()
        .find(|h| Some(h.household.as_str()) != household_of(&doctor))
        .unwrap();
    home.care_due = 1.0;
    let patient = home.tenancy.tenant.clone();
    for (id, kind) in [(&doctor, ActionKind::Work), (&patient, ActionKind::Explore)] {
        let human = life.humans.registry.get_human_mut(id).unwrap();
        human.position.row = town.0 as i32;
        human.position.col = town.1 as i32;
        human.circadian.asleep = false;
        human.economy_action.kind = kind;
    }
    let now = life.sim_time_s;
    let founder = Holder::Person("Gem-D".into());
    let money = life.money.as_mut().unwrap();
    money
        .ledger
        .transfer(
            now,
            &founder,
            &Holder::Person(patient.clone()),
            1_000_000,
            "gift",
        )
        .unwrap();
    patient
}

fn visit(id: &str) -> NativeTimedActionCommand {
    NativeTimedActionCommand {
        inhabitant_id: id.to_string(),
        request: TimedActionRequest::SeeDoctor,
    }
}

#[test]
fn a_consultation_takes_time_and_is_paid_for_when_it_is_over() {
    let mut life = island();
    let patient = a_patient_and_the_doctor(&mut life);
    let clinic = Holder::Enterprise(HEALTH.into());
    let before = balance(&life, clinic.clone());
    life.submit_native_timed_action(visit(&patient)).unwrap();
    assert_eq!(balance(&life, clinic.clone()), before, "not paid yet");
    for _ in 0..240 {
        if !life.actions.has_active(&patient) {
            break;
        }
        life.advance(60).unwrap();
    }
    assert_eq!(balance(&life, clinic) - before, models().consultation_cents);
    life.money.as_ref().unwrap().ledger.audit().unwrap();
}

#[test]
fn nobody_sees_a_doctor_who_is_not_at_work() {
    let mut life = island();
    let patient = a_patient_and_the_doctor(&mut life);
    let doctor = life
        .money
        .as_ref()
        .unwrap()
        .enterprise(HEALTH)
        .unwrap()
        .staff[0]
        .person
        .clone();
    life.humans
        .registry
        .get_human_mut(&doctor)
        .unwrap()
        .economy_action
        .kind = ActionKind::Rest;
    assert!(life.submit_native_timed_action(visit(&patient)).is_err());
}

#[test]
fn a_family_is_billed_for_a_taught_month_and_not_for_an_untaught_one() {
    for (taught_h, billed) in [(0.0, false), (10_000.0, true)] {
        let mut life = island();
        if !billed {
            // Nor does anybody teach in the month's last minute.
            let school = life.money.as_mut().unwrap().enterprises.iter_mut();
            school
                .filter(|e| e.name == SCHOOL)
                .for_each(|e| e.staff.clear());
        }
        let now = life.sim_time_s;
        life.housing.as_mut().unwrap().taught_h = taught_h;
        life.money.as_mut().unwrap().next_month_s = now + 1;
        life.advance(60).unwrap();
        let homes = &life.housing.as_ref().unwrap().homes;
        // Nobody has money at the start, so what was billed is still owed.
        assert_eq!(homes.iter().any(|h| h.school_bill.owed > 0), billed);
        assert!(life.money.as_ref().unwrap().enterprise(SCHOOL).is_some());
    }
}

fn school_hours(life: &IslandLife) -> f64 {
    let school = life.money.as_ref().unwrap().enterprise(SCHOOL).unwrap();
    school.staff.iter().map(|s| s.hours_unpaid).sum()
}

#[test]
fn a_teacher_at_the_doctors_is_neither_teaching_nor_paid() {
    let mut life = island();
    a_patient_and_the_doctor(&mut life);
    let school = life.money.as_ref().unwrap().enterprise(SCHOOL).unwrap();
    let teacher = school.staff[0].person.clone();
    let town = life.town_cell.unwrap();
    let homes = &mut life.housing.as_mut().unwrap().homes;
    let home = homes
        .iter_mut()
        .find(|h| Some(h.household.as_str()) == household_of(&teacher))
        .unwrap();
    home.care_due = 1.0;
    let human = life.humans.registry.get_human_mut(&teacher).unwrap();
    human.position.row = town.0 as i32;
    human.position.col = town.1 as i32;
    human.circadian.asleep = false;
    let now = life.sim_time_s;
    let (from, to) = (
        Holder::Person("Gem-D".into()),
        Holder::Person(teacher.clone()),
    );
    let ledger = &mut life.money.as_mut().unwrap().ledger;
    ledger.transfer(now, &from, &to, 1_000_000, "gift").unwrap();
    // Only the one at the doctor's is on the books.
    let staff = life.money.as_mut().unwrap().enterprises.iter_mut();
    staff
        .filter(|e| e.name == SCHOOL)
        .for_each(|e| e.staff.retain(|s| s.person == teacher));

    life.submit_native_timed_action(visit(&teacher)).unwrap();
    life.advance(60).unwrap();
    assert!(life.actions.has_active(&teacher), "still at the doctor's");
    assert_eq!(school_hours(&life), 0.0);
    assert_eq!(life.housing.as_ref().unwrap().taught_h, 0.0);
}

#[test]
fn an_administrators_hours_are_paid_but_are_not_teaching() {
    let mut life = island();
    let staff = life.money.as_mut().unwrap().enterprises.iter_mut();
    staff
        .filter(|e| e.name == SCHOOL)
        .flat_map(|e| &mut e.staff)
        .for_each(|s| s.admin = true);
    for _ in 0..1_440 {
        life.advance(60).unwrap();
        if school_hours(&life) > 0.0 {
            break;
        }
    }
    assert!(school_hours(&life) > 0.0, "somebody worked");
    assert_eq!(life.housing.as_ref().unwrap().taught_h, 0.0);
}
