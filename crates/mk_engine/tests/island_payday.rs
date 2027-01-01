//! Payday comes every 14 days without anyone asking (Phase 4b Task 7, D62), and
//! somebody has to process it: the business's administration team, or its
//! owners until it has one.
//! The founders make up what the clinic and school are short of while they
//! have the money; after that a business pays what it can and owes the rest. A
//! worker who dies is still paid, and a founder who dies leaves the businesses
//! to their heirs.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
use mk_engine::regional::actions::{
    ExternalTimedActionCommand, NativeTimedActionCommand, TimedActionRequest,
};
use mk_engine::regional::commands::{Applied, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::economy::enterprise::{Enterprise, PayReference, PAY_PERIOD_S};
use mk_engine::regional::economy::money::{Holder, Movement};
use mk_engine::regional::embodiment::{AdmitExternalAccountRequest, DisconnectFallbackPolicy};
use mk_engine::regional::geophysics::is_buildable_cell;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::replay::replay_island;
use mk_engine::regional::town;
use mk_engine::validation::{default_reference_dir, ReferenceLibrary};
use mk_island::{DomainLevel, IslandProfile, IslandScenario};

const STEP: u64 = 60;
const RATE: i64 = 4_000;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"))
}

fn scenario() -> IslandScenario {
    let mut scenario =
        IslandScenario::load(&repo("fixtures/island/default_scenario.json")).expect("scenario");
    scenario.profile = IslandProfile::test_small();
    scenario.seed = [0; 32];
    scenario.seed[0] = 16;
    scenario.canon_path = repo("fixtures/island/canon.json");
    scenario.spin_up_years = 0;
    scenario.estate_patch.tree_cap = 50;
    scenario
}

fn island() -> IslandLife {
    static BOOTSTRAPPED: OnceLock<IslandLifeSnapshot> = OnceLock::new();
    let snapshot = BOOTSTRAPPED
        .get_or_init(|| {
            IslandLife::bootstrap(scenario(), canon())
                .expect("test island bootstraps")
                .snapshot()
        })
        .clone();
    IslandLife::restore(canon(), snapshot).expect("test island restores")
}

fn find_buildable_cell(life: &IslandLife) -> (usize, usize) {
    let mask = &life.physical.geophysics.land_mask;
    let elev = &life.physical.geophysics.elevation_m;
    let cell_m = life.domain.cell_size_m(DomainLevel::Medium);
    for r in 0..mask.nlat() {
        for c in 0..mask.nlon() {
            if is_buildable_cell(elev, mask, cell_m, r, c)
                && (r.abs_diff(life.placed.location.0) > 2
                    || c.abs_diff(life.placed.location.1) > 2)
                && life.town_cell != Some((r, c))
            {
                return (r, c);
            }
        }
    }
    panic!("expected at least one buildable land cell");
}

fn admit_external(
    life: &mut IslandLife,
    account_id: &str,
    name: &str,
    sex: BiologicalSex,
    cell: (usize, usize),
) -> String {
    let applied = life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            AdmitExternalAccountRequest {
                account_id: account_id.to_string(),
                provider_kind: "external.llm-v1".to_string(),
                fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
                minor_parent_placement: None,
                human: IslandCreateHuman {
                    name: name.to_string(),
                    biological_sex: sex,
                    birth_timestamp: "1996-05-10T04:00:00Z".to_string(),
                    age_years: 26.0,
                    height_cm: 172.0,
                    build: "average".to_string(),
                    hair_color: "dark_brown".to_string(),
                    eye_color: "brown".to_string(),
                    skin_tone: "olive".to_string(),
                    location: CreateLocation::IslandCell {
                        row: cell.0,
                        col: cell.1,
                    },
                    birthplace_here: true,
                    birth_latitude: 0.0,
                    birth_longitude: 0.0,
                },
            },
        )))
        .expect("external inhabitant admitted");
    match applied {
        Applied::ExternalAdmitted(admitted) => admitted.created.agent_id,
        other => panic!("unexpected Applied variant: {other:?}"),
    }
}

fn pay() -> PayReference {
    PayReference::from_reference(&ReferenceLibrary::load(&default_reference_dir()).unwrap())
        .unwrap()
}

fn balance(life: &IslandLife, holder: &Holder) -> i64 {
    life.money.as_ref().unwrap().ledger.balance(holder)
}

fn person(id: &str) -> Holder {
    Holder::Person(id.to_string())
}

fn clinic(life: &IslandLife) -> &Enterprise {
    life.money
        .as_ref()
        .unwrap()
        .enterprise(town::HEALTH)
        .unwrap()
}

/// What the clinic still owes `id` in wages; `None` once off the staff.
fn owed(life: &IslandLife, id: &str) -> Option<i64> {
    let staff = &clinic(life).staff;
    staff.iter().find(|s| s.person == id).map(|s| s.wages_owed)
}

/// An island whose clinic, the founders' own, has taken on a nurse with ten
/// hours on the books, and has no money at all. It has no accountant, so the
/// founders see to the pay.
fn clinic_with_a_nurse() -> (IslandLife, String) {
    let mut life = island();
    let bank = life.money.as_mut().unwrap().register_enterprise(town::BANK);
    bank.staff.clear();
    let cell = find_buildable_cell(&life);
    let nurse = admit_external(
        &mut life,
        "acct-nurse",
        "Nurse",
        BiologicalSex::Female,
        cell,
    );
    let money = life.money.as_mut().unwrap();
    let clinic = money.register_enterprise(town::HEALTH);
    clinic.hire(&pay(), &nurse, RATE).unwrap();
    clinic.record_hours(&pay(), &nurse, 10.0).unwrap();
    (life, nurse)
}

/// Bring the next payday to the coming tick, rather than run 14 days.
fn call_payday(life: &mut IslandLife) {
    life.money.as_mut().unwrap().next_payroll_s = Some(life.sim_time_s + STEP);
    life.advance(STEP).unwrap();
}

fn pay_waiting(life: &IslandLife) -> bool {
    clinic(life).payroll_due_s.is_some()
}

/// Run the island until the clinic's pay has been processed, at most three
/// days. Nobody is told to do it.
fn until_paid(life: &mut IslandLife) {
    for _ in 0..3 * 86_400 / STEP {
        if !pay_waiting(life) {
            return;
        }
        life.advance(STEP).unwrap();
    }
    panic!("nobody processed the clinic's pay in three days");
}

/// Payday, and somebody processing it.
fn reach_payday(life: &mut IslandLife) {
    call_payday(life);
    until_paid(life);
}

fn process_payroll(id: &str) -> IslandCommand {
    IslandCommand::NativeTimedAction(NativeTimedActionCommand {
        inhabitant_id: id.to_string(),
        request: TimedActionRequest::ProcessPayroll {
            enterprise: town::HEALTH.to_string(),
        },
    })
}

fn processed_by(life: &IslandLife) -> Option<String> {
    clinic(life).payslips.last().unwrap().processed_by.clone()
}

fn fund(life: &mut IslandLife, cents: i64) -> Result<Applied, String> {
    life.apply_command(IslandCommand::FundEnterprise {
        enterprise: town::HEALTH.to_string(),
        cents,
    })
    .map_err(|e| e.to_string())
}

/// Put every cent the founders have in the bank, or give it back.
fn bank_the_founders_money(life: &mut IslandLife) -> [i64; 2] {
    ["Gem-D", "Gem-K"].map(|founder| {
        let held = balance(life, &person(founder));
        move_money(life, &person(founder), &Holder::Bank, held);
        held
    })
}

fn give_it_back(life: &mut IslandLife, held: [i64; 2]) {
    for (founder, cents) in ["Gem-D", "Gem-K"].into_iter().zip(held) {
        move_money(life, &Holder::Bank, &person(founder), cents);
    }
}

fn move_money(life: &mut IslandLife, from: &Holder, to: &Holder, cents: i64) {
    let now_s = life.sim_time_s;
    let ledger = &mut life.money.as_mut().unwrap().ledger;
    ledger.transfer(now_s, from, to, cents, "test").unwrap();
}

fn kill(life: &mut IslandLife, id: &str) {
    let human = life.humans.registry.get_human_mut(id).unwrap();
    human.profile.status = HumanStatus::Dead;
    human.death_reason = Some("natural".to_string());
}

#[test]
fn payday_is_scheduled_from_the_start_and_on_older_saves() {
    let life = island();
    let money = life.money.as_ref().unwrap();
    assert_eq!(money.next_payroll_s, Some(life.sim_time_s + PAY_PERIOD_S));

    let mut older = life.snapshot();
    older.money.as_mut().unwrap().next_payroll_s = None;
    let restored = IslandLife::restore(canon(), older).unwrap();
    assert_eq!(
        restored.money.as_ref().unwrap().next_payroll_s,
        Some(restored.sim_time_s + PAY_PERIOD_S)
    );
}

#[test]
fn a_business_with_money_pays_its_staff_without_being_asked() {
    let (mut life, nurse) = clinic_with_a_nurse();
    fund(&mut life, 1_000_000).unwrap();
    let before = balance(&life, &person(&nurse));

    reach_payday(&mut life);

    assert_eq!(balance(&life, &person(&nurse)) - before, 10 * RATE);
    let next = life.money.as_ref().unwrap().next_payroll_s.unwrap();
    assert!(next > life.sim_time_s && next <= life.sim_time_s + PAY_PERIOD_S);
    // The founders' money is capital, not takings.
    assert_eq!(clinic(&life).month_income, 0);
    life.audit_society().unwrap();
}

#[test]
fn a_business_that_is_short_owes_its_staff_until_the_founders_fund_it() {
    let (mut life, nurse) = clinic_with_a_nurse();
    let before = balance(&life, &person(&nurse));
    let savings = bank_the_founders_money(&mut life);
    reach_payday(&mut life);
    assert_eq!(
        balance(&life, &person(&nurse)),
        before,
        "no money to pay with"
    );
    assert_eq!(owed(&life, &nurse), Some(10 * RATE));

    give_it_back(&mut life, savings);
    let (d, k) = (
        balance(&life, &person("Gem-D")),
        balance(&life, &person("Gem-K")),
    );
    let applied = fund(&mut life, 100_001).unwrap();
    assert!(matches!(
        applied,
        Applied::EnterpriseFunded { cents: 100_001, .. }
    ));
    assert_eq!(d - balance(&life, &person("Gem-D")), 50_001);
    assert_eq!(k - balance(&life, &person("Gem-K")), 50_000);

    reach_payday(&mut life);
    assert_eq!(balance(&life, &person(&nurse)) - before, 10 * RATE);
    assert_eq!(owed(&life, &nurse), Some(0));
    life.audit_society().unwrap();
}

#[test]
fn founders_money_is_refused_where_it_may_not_go() {
    let (mut life, nurse) = clinic_with_a_nurse();
    let everything = 2 * balance(&life, &person("Gem-D")) + 2;
    life.money
        .as_mut()
        .unwrap()
        .enterprises
        .push(Enterprise::new("Nurse's Own", vec![(person(&nurse), 1.0)]));
    let digest = life.state_digest();
    for (enterprise, cents) in [
        (town::HEALTH, 0),
        (town::HEALTH, -5),
        (town::HEALTH, everything),
        ("No Such Business", 100),
        ("Nurse's Own", 100),
    ] {
        let refused = life.apply_command(IslandCommand::FundEnterprise {
            enterprise: enterprise.to_string(),
            cents,
        });
        assert!(refused.is_err(), "{enterprise} {cents}");
    }
    assert_eq!(life.state_digest(), digest, "a refusal changes nothing");

    // A dead founder's money is their estate's, not the business's.
    kill(&mut life, "Gem-K");
    assert!(fund(&mut life, 100).is_err());
}

#[test]
fn a_worker_who_dies_unpaid_leaves_their_wages_to_their_estate() {
    let (mut life, nurse) = clinic_with_a_nurse();
    fund(&mut life, 1_000_000).unwrap();
    let saved = balance(&life, &person(&nurse));
    kill(&mut life, &nurse);
    life.advance(STEP).unwrap();
    assert!(life.society.estates.contains_key(&nurse), "wages are due");

    reach_payday(&mut life);

    assert_eq!(
        life.society.estates[&nurse].frozen_balance_cents,
        saved + 10 * RATE
    );
    assert_eq!(owed(&life, &nurse), None, "paid up, off the staff");
    let settled = life
        .apply_command(IslandCommand::SettleDeceasedEstate {
            deceased_id: nurse.clone(),
        })
        .unwrap();
    let Applied::DeceasedEstateSettled(settled) = settled else {
        panic!("the estate settles");
    };
    assert_eq!(settled.transferred_cents, saved + 10 * RATE);
    assert_eq!(balance(&life, &person(&nurse)), 0);
}

#[test]
fn wages_that_arrive_after_an_estate_is_settled_follow_it() {
    let (mut life, nurse) = clinic_with_a_nurse();
    kill(&mut life, &nurse);
    life.advance(STEP).unwrap();
    // Neither the clinic nor its owners have anything, so this payday only
    // records the debt.
    let savings = bank_the_founders_money(&mut life);
    reach_payday(&mut life);
    give_it_back(&mut life, savings);
    assert_eq!(owed(&life, &nurse), Some(10 * RATE));
    life.apply_command(IslandCommand::SettleDeceasedEstate {
        deceased_id: nurse.clone(),
    })
    .unwrap();

    fund(&mut life, 1_000_000).unwrap();
    let bank = balance(&life, &Holder::Bank);
    // Payday called early by the operator this time: the same rules hold.
    let called = life
        .apply_command(IslandCommand::RunEnterprisePayroll)
        .unwrap();
    // The school may owe wages too: its teacher works when they choose to.
    assert!(matches!(called, Applied::PaydayCalled { businesses } if businesses >= 1));
    assert!(pay_waiting(&life), "the clinic's pay is called");
    assert_eq!(
        balance(&life, &Holder::Bank),
        bank,
        "calling it pays nobody"
    );
    until_paid(&mut life);

    assert_eq!(balance(&life, &person(&nurse)), 0, "no money is stranded");
    assert_eq!(balance(&life, &Holder::Bank) - bank, 10 * RATE, "no heirs");
    assert_eq!(owed(&life, &nurse), None);
    life.audit_society().unwrap();
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.state_digest(), life.state_digest());
}

#[test]
fn funding_hiring_and_paying_replay_to_the_same_island() {
    let mut life = island();
    let enterprise = life.money.as_ref().unwrap().enterprises[0].name.clone();
    life.advance(STEP).unwrap();
    life.apply_command(IslandCommand::FundEnterprise {
        enterprise,
        cents: 12_345,
    })
    .unwrap();
    life.advance(STEP).unwrap();
    let hired = life.apply_command(IslandCommand::HireAdministrator {
        enterprise: town::HEALTH.to_string(),
    });
    let Ok(Applied::AdministratorHired { person: admin, .. }) = hired else {
        panic!("somebody is hired: {hired:?}");
    };
    // A shift worked gives payday something to pay.
    life.apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
        inhabitant_id: admin.clone(),
        request: TimedActionRequest::WorkEnterpriseShift {
            enterprise: town::HEALTH.to_string(),
            hours: 1.0,
        },
    }))
    .unwrap();
    life.advance(3_600 + STEP).unwrap();
    life.apply_command(IslandCommand::RunEnterprisePayroll)
        .unwrap();
    assert!(pay_waiting(&life));
    until_paid(&mut life);
    assert_eq!(processed_by(&life), Some(admin));
    let replayed = replay_island(canon(), scenario(), life.replay_log(), life.tick).unwrap();
    assert_eq!(replayed.state_digest(), life.state_digest());
}

#[test]
fn an_owner_processes_the_pay_and_it_takes_their_time() {
    let (mut life, nurse) = clinic_with_a_nurse();
    fund(&mut life, 1_000_000).unwrap();
    let before = balance(&life, &person(&nurse));
    call_payday(&mut life);
    assert!(pay_waiting(&life));
    assert_eq!(
        life.payroll_processors(town::HEALTH),
        ["Gem-D".to_string(), "Gem-K".to_string()]
    );

    let started_s = life.sim_time_s;
    until_paid(&mut life);

    let hours = (life.sim_time_s - started_s) as f64 / 3_600.0;
    assert!(hours >= pay().pay_run_hours, "took {hours} h");
    assert!(balance(&life, &person(&nurse)) > before);
    let by = processed_by(&life).unwrap();
    assert!(by == "Gem-D" || by == "Gem-K", "{by}");
}

/// The bank's accountant does it for every business of the founders'.
#[test]
fn the_accountant_processes_the_pay_of_every_business() {
    let mut life = island();
    let books = life.money.as_ref().unwrap();
    let accountant = &books.enterprise(town::BANK).unwrap().staff[0].person;
    for business in &books.enterprises {
        assert_eq!(
            life.payroll_processors(&business.name),
            std::slice::from_ref(accountant),
            "{}",
            business.name
        );
    }
    let accountant = accountant.clone();
    fund(&mut life, 1_000_000).unwrap();
    call_payday(&mut life);
    until_paid(&mut life);
    assert_eq!(processed_by(&life), Some(accountant));
}

#[test]
fn the_founders_make_up_the_clinics_pay_while_they_have_the_money() {
    let (mut life, nurse) = clinic_with_a_nurse();
    let had = balance(&life, &person(&nurse));
    let founders =
        |life: &IslandLife| ["Gem-D", "Gem-K"].map(|founder| balance(life, &person(founder)));
    // Gem-K has less than half of what is due, so Gem-D makes up the rest.
    let spare = founders(&life)[1] - 1_000;
    move_money(&mut life, &person("Gem-K"), &Holder::Bank, spare);
    let [d, k] = founders(&life);
    // The farm has takings of its own, so what it is short of is not its bill.
    let books = life.money.as_mut().unwrap();
    books.register_enterprise(town::ESTATE_FARM).staff.clear();

    reach_payday(&mut life);

    assert_eq!(balance(&life, &person(&nurse)) - had, 10 * RATE);
    assert_eq!(owed(&life, &nurse), Some(0));
    let [d_after, k_after] = founders(&life);
    // The school's teacher may have been paid the same way meanwhile.
    let businesses = &life.money.as_ref().unwrap().enterprises;
    let bill: i64 = businesses
        .iter()
        .filter(|e| town::OWNERS_COVER_PAY.contains(&e.name.as_str()))
        .flat_map(|e| &e.payslips)
        .map(|s| s.paid + s.kiwisaver_paid)
        .sum();
    assert_eq!(k_after, 0);
    assert_eq!(
        (d + k) - (d_after + k_after),
        bill,
        "exactly what was short"
    );
    assert_eq!(clinic(&life).month_income, 0, "their money is not takings");
    life.audit_society().unwrap();
}

#[test]
fn a_dead_founders_businesses_and_money_pass_to_their_partner() {
    let (mut life, nurse) = clinic_with_a_nurse();
    let savings = balance(&life, &person("Gem-K"));
    let before = balance(&life, &person("Gem-D"));
    kill(&mut life, "Gem-K");
    life.advance(STEP).unwrap();

    let money = life.money.as_ref().unwrap();
    let all_theirs = vec![(person("Gem-D"), 1.0)];
    assert_eq!(money.owners, all_theirs);
    assert!(money
        .enterprises
        .iter()
        .all(|e| e.shareholders == all_theirs));
    assert!(balance(&life, &person("Gem-D")) >= before + savings - 100_000);
    assert_eq!(balance(&life, &person("Gem-K")), 0);
    assert_eq!(life.payroll_processors(town::HEALTH), ["Gem-D".to_string()]);

    // Life goes on: wages are met, and the owner may still put money in.
    let had = balance(&life, &person(&nurse));
    reach_payday(&mut life);
    assert_eq!(balance(&life, &person(&nurse)) - had, 10 * RATE);
    fund(&mut life, 100).unwrap();
    life.audit_society().unwrap();

    // The dead stay dead in a save.
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.state_digest(), life.state_digest());
    let gem_k = restored.humans.registry.get_human("Gem-K").unwrap();
    assert_eq!(gem_k.profile.status, HumanStatus::Dead);
}

#[test]
fn with_no_owner_left_the_staff_see_to_the_pay() {
    let (mut life, nurse) = clinic_with_a_nurse();
    fund(&mut life, 1_000_000).unwrap();
    let before = balance(&life, &person(&nurse));
    kill(&mut life, "Gem-D");
    kill(&mut life, "Gem-K");
    life.advance(STEP).unwrap();
    assert_eq!(
        life.money.as_ref().unwrap().owners,
        vec![(Holder::Bank, 1.0)],
        "they left nobody"
    );
    let staff: Vec<String> = clinic(&life)
        .staff
        .iter()
        .map(|s| s.person.clone())
        .collect();
    assert_eq!(life.payroll_processors(town::HEALTH), staff);

    reach_payday(&mut life);
    assert!(staff.contains(&processed_by(&life).unwrap()));
    assert_eq!(balance(&life, &person(&nurse)) - before, 10 * RATE);
    // The island runs on without them.
    life.advance(86_400).unwrap();
    life.audit_society().unwrap();
}

#[test]
fn with_nobody_to_process_it_the_pay_waits() {
    let (mut life, nurse) = clinic_with_a_nurse();
    fund(&mut life, 1_000_000).unwrap();
    let businesses = &mut life.money.as_mut().unwrap().enterprises;
    let clinic = businesses.iter_mut().find(|e| e.name == town::HEALTH);
    // An outside agent is all the staff there is, and decides for itself.
    clinic.unwrap().staff.retain(|s| s.person == nurse);
    let before = balance(&life, &person(&nurse));
    kill(&mut life, "Gem-D");
    kill(&mut life, "Gem-K");
    call_payday(&mut life);
    for _ in 0..240 {
        life.advance(STEP).unwrap();
    }
    assert!(pay_waiting(&life));
    assert_eq!(balance(&life, &person(&nurse)), before);
}

#[test]
fn an_administrator_takes_the_pay_over_from_the_owners() {
    let (mut life, nurse) = clinic_with_a_nurse();
    fund(&mut life, 1_000_000).unwrap();
    let hire = || IslandCommand::HireAdministrator {
        enterprise: town::HEALTH.to_string(),
    };
    let employed = |life: &IslandLife, id: &str| {
        let businesses = &life.money.as_ref().unwrap().enterprises;
        businesses
            .iter()
            .any(|e| e.staff.iter().any(|s| s.person == id))
    };
    let free: Vec<String> = life
        .townsfolk
        .iter()
        .filter(|id| !employed(&life, id))
        .cloned()
        .collect();
    let Applied::AdministratorHired { person: admin, .. } = life.apply_command(hire()).unwrap()
    else {
        panic!("somebody is hired");
    };
    assert!(free.contains(&admin));
    assert!(employed(&life, &admin));
    assert_eq!(
        life.payroll_processors(town::HEALTH),
        std::slice::from_ref(&admin)
    );

    assert!(
        life.apply_command(process_payroll(&admin)).is_err(),
        "no payday yet"
    );
    call_payday(&mut life);
    for id in ["Gem-D", nurse.as_str()] {
        assert!(
            life.apply_command(process_payroll(id)).is_err(),
            "{id} is not on the administration team"
        );
    }
    until_paid(&mut life);
    assert_eq!(processed_by(&life), Some(admin.clone()));
    // The administrator is paid for the time it took.
    let slips = &clinic(&life).payslips;
    let own = slips.iter().find(|s| s.person == admin).unwrap();
    assert!(own.hours_worked >= pay().pay_run_hours, "{own:?}");
    assert!(own.paid > 0);

    // An administrator who dies leaves it to the owners again.
    kill(&mut life, &admin);
    assert_eq!(
        life.payroll_processors(town::HEALTH),
        ["Gem-D".to_string(), "Gem-K".to_string()]
    );
}

#[test]
fn nobody_is_made_an_administrator_who_is_not_free_and_willing() {
    let (mut life, _) = clinic_with_a_nurse();
    let hire = |enterprise: &str| IslandCommand::HireAdministrator {
        enterprise: enterprise.to_string(),
    };
    assert!(life.apply_command(hire("No Such Business")).is_err());
    // Gem-K stands in for a townsperson who wants for nothing: beside their
    // savings the wage is no reason to give up their rest.
    life.townsfolk = std::iter::once("Gem-K".to_string()).collect();
    let gem_k = life.humans.registry.get_human_mut("Gem-K").unwrap();
    gem_k.needs.fatigue = 0.5;
    let digest = life.state_digest();
    assert!(life.apply_command(hire(town::HEALTH)).is_err());
    assert_eq!(life.state_digest(), digest, "a refusal changes nothing");
}

#[test]
fn an_outside_agent_decides_for_itself_when_to_process_the_pay() {
    let (mut life, nurse) = clinic_with_a_nurse();
    fund(&mut life, 1_000_000).unwrap();
    let businesses = &mut life.money.as_mut().unwrap().enterprises;
    let clinic = businesses.iter_mut().find(|e| e.name == town::HEALTH);
    let staff = &mut clinic.unwrap().staff;
    staff.iter_mut().find(|s| s.person == nurse).unwrap().admin = true;
    call_payday(&mut life);
    for _ in 0..240 {
        life.advance(STEP).unwrap();
    }
    assert!(pay_waiting(&life), "nobody acts for {nurse}");

    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-nurse".to_string(),
            command_id: "pay-1".to_string(),
            request: TimedActionRequest::ProcessPayroll {
                enterprise: town::HEALTH.to_string(),
            },
        },
    ))
    .unwrap();
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.state_digest(), life.state_digest());
    until_paid(&mut life);
    assert_eq!(processed_by(&life), Some(nurse));
}

/// Somebody of their own mind on the clinic's staff, who owns none of it.
fn native_staff(life: &IslandLife) -> String {
    let money = life.money.as_ref().unwrap();
    let staff = &clinic(life).staff;
    staff
        .iter()
        .find(|s| life.townsfolk.contains(&s.person) && !money.owns_a_share(&s.person))
        .expect("the practice has somebody of its own")
        .person
        .clone()
}

#[test]
fn whoever_is_never_paid_walks_out_and_is_still_owed() {
    let mut life = island();
    let worker = native_staff(&life);
    let post = clinic(&life).staff.iter().position(|s| s.person == worker);
    let everything = balance(&life, &clinic(&life).holder());
    if everything > 0 {
        let clinic = clinic(&life).holder();
        move_money(&mut life, &clinic, &Holder::Bank, everything);
    }
    let savings = bank_the_founders_money(&mut life);
    let liked = life.what_they_want(&worker);

    let mut paydays = 0;
    while clinic(&life).staff.iter().any(|s| s.person == worker) {
        assert!(paydays < 12, "they work half a year for nothing");
        let staffed = life.money.as_mut().unwrap();
        staffed
            .register_enterprise(town::HEALTH)
            .record_hours(&pay(), &worker, 10.0)
            .unwrap();
        reach_payday(&mut life);
        paydays += 1;
    }
    let soured = life.what_they_want(&worker);
    let work = mk_engine::regional::choice::Work::ServeTown;
    assert!(soured.aspiration_score(work) < liked.aspiration_score(work));
    let due = |life: &IslandLife| {
        let gone = &clinic(life).former;
        gone.iter()
            .find(|s| s.person == worker)
            .map(|s| s.wages_owed)
    };
    assert!(due(&life).unwrap() > 0, "leaving does not settle the debt");
    assert_eq!(clinic(&life).vacancies[0].left_by, worker);

    // It saves, and nobody takes the post of a business that does not pay.
    let mut life = IslandLife::restore(canon(), life.snapshot()).unwrap();
    life.advance(STEP).unwrap();
    life.audit_society().unwrap();
    for _ in 0..86_400 / STEP {
        life.advance(STEP).unwrap();
    }
    assert!(!clinic(&life).vacancies.is_empty());

    // Once it pays what it owes, they have their money.
    give_it_back(&mut life, savings);
    fund(&mut life, 2_000_000).unwrap();
    let had = balance(&life, &person(&worker));
    reach_payday(&mut life);
    assert_eq!(due(&life), None, "paid in full");
    assert!(balance(&life, &person(&worker)) > had);

    // Only somebody who knows the work may take it up: they come back to
    // their own post, or it stays open.
    for _ in 0..86_400 / STEP {
        life.advance(STEP).unwrap();
    }
    let back = clinic(&life).staff.iter().position(|s| s.person == worker);
    assert!(back == post || clinic(&life).vacancies.iter().any(|v| v.left_by == worker));
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.state_digest(), life.state_digest());
}

/// Leave earned at work is taken: a fortnight off on full pay, with nobody
/// at the practice away at the same time.
#[test]
fn whoever_has_earned_a_fortnight_off_takes_it_on_full_pay() {
    let mut life = island();
    let worker = native_staff(&life);
    fund(&mut life, 5_000_000).unwrap();
    let post = |life: &IslandLife| {
        let staff = &clinic(life).staff;
        staff.iter().find(|s| s.person == worker).cloned().unwrap()
    };
    for staff in &mut life
        .money
        .as_mut()
        .unwrap()
        .register_enterprise(town::HEALTH)
        .staff
    {
        staff.leave_balance_hours = if staff.person == worker { 170.0 } else { 160.0 };
        staff.hours_unpaid = 1.0;
    }
    assert!(clinic(&life).staff.len() > 1);
    reach_payday(&mut life);

    let off = post(&life);
    assert_eq!(off.leave_hours_unpaid, 80.0);
    let away = |s: &&mk_engine::regional::economy::enterprise::Employee| s.leave_hours_unpaid > 0.0;
    assert_eq!(clinic(&life).staff.iter().filter(away).count(), 1);
    for _ in 0..3 * 86_400 / STEP {
        life.advance(STEP).unwrap();
    }
    assert_eq!(post(&life).hours_unpaid, off.hours_unpaid, "they are away");

    let had = balance(&life, &person(&worker));
    reach_payday(&mut life);
    let slip = clinic(&life)
        .payslips
        .iter()
        .rev()
        .find(|s| s.person == worker)
        .unwrap();
    assert_eq!(slip.leave_hours_taken, 80.0);
    assert!(slip.paid >= 80 * slip.hourly_cents);
    assert!(balance(&life, &person(&worker)) > had);
}

/// Holiday pay earned and never taken is their estate's.
#[test]
fn a_dead_workers_holiday_pay_goes_to_their_estate() {
    let (mut life, nurse) = clinic_with_a_nurse();
    fund(&mut life, 1_000_000).unwrap();
    let saved = balance(&life, &person(&nurse));
    let staff = &clinic(&life).staff;
    let leave_h = staff
        .iter()
        .find(|s| s.person == nurse)
        .unwrap()
        .leave_balance_hours;
    assert!(leave_h > 0.0);
    kill(&mut life, &nurse);
    for _ in 0..86_400 / STEP + 1 {
        life.advance(STEP).unwrap();
    }
    reach_payday(&mut life);
    assert_eq!(
        life.society.estates[&nurse].frozen_balance_cents,
        saved + ((10.0 + leave_h) * RATE as f64).round() as i64
    );
    assert_eq!(owed(&life, &nurse), None, "paid up, off the staff");
}

/// Somebody with a job leaves it for an open one they would sooner have, and
/// stays where they are if they like it.
#[test]
fn people_leave_a_job_for_one_they_would_sooner_have() {
    use mk_engine::regional::choice::Work;
    let at = |life: &IslandLife, name: &str, id: &str| {
        let business = life.money.as_ref().unwrap().enterprise(name).unwrap();
        business.staff.iter().any(|s| s.person == id)
    };
    let a_day_with_a_post_open = |liking_farming: f64, liking_serving: f64| {
        let mut life = island();
        let worker = native_staff(&life);
        fund(&mut life, 1_000_000).unwrap();
        // Everybody else in town has seen enough of farming.
        for id in life.townsfolk.clone() {
            let (farm, serve) = if id == worker {
                (liking_farming, liking_serving)
            } else {
                (-1.0, 1.0)
            };
            let mut will = life.what_they_want(&id);
            will.liking.insert(Work::Farm, farm);
            will.liking.insert(Work::ServeTown, serve);
            life.wills.0.insert(id, will);
        }
        let farm = life
            .money
            .as_mut()
            .unwrap()
            .register_enterprise(town::ESTATE_FARM);
        let farmer = farm.staff[0].person.clone();
        assert_ne!(farmer, worker);
        farm.resign(&farmer).unwrap();
        for _ in 0..2 * 86_400 / STEP {
            life.advance(STEP).unwrap();
            if at(&life, town::ESTATE_FARM, &worker) {
                break;
            }
        }
        (life, worker)
    };

    let (life, worker) = a_day_with_a_post_open(1.0, -1.0);
    assert!(at(&life, town::ESTATE_FARM, &worker), "they go");
    assert!(!at(&life, town::HEALTH, &worker));
    assert!(clinic(&life).vacancies.iter().any(|v| v.left_by == worker));
    life.audit_society().unwrap();

    let (life, worker) = a_day_with_a_post_open(-1.0, 1.0);
    assert!(at(&life, town::HEALTH, &worker), "they stay");
}

/// Somebody without a job learns a profession beside whoever practises it,
/// for as long as the degree takes, and can then follow them; nobody else can.
#[test]
fn a_profession_is_learnt_beside_whoever_practises_it() {
    use mk_engine::regional::apprentices::Profession;
    let mut life = island();
    fund(&mut life, 1_000_000).unwrap();
    let dir = mk_engine::validation::default_reference_dir();
    let library = &mk_engine::validation::ReferenceLibrary::load(&dir).unwrap();
    assert_eq!(Profession::Teacher.hours(library), Ok(3_600.0));
    assert_eq!(Profession::Doctor.hours(library), Ok(7_200.0));
    for _ in 0..3 * 86_400 / STEP {
        life.advance(STEP).unwrap();
    }
    let teacher = Profession::Teacher;
    let pupil = life.apprentices.learning[&teacher].clone();
    let businesses = &life.money.as_ref().unwrap().enterprises;
    let mut staff = businesses.iter().flat_map(|e| &e.staff);
    assert!(staff.all(|s| s.person != pupil), "they have no job");
    let learnt = life.apprentices.hours[&pupil][&teacher];
    assert!(learnt > 0.0 && learnt < 3.0 * 24.0, "{learnt} h");
    assert!(!life.has_learnt(&pupil, teacher));
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.state_digest(), life.state_digest());

    // The teacher dies. Whoever is half taught cannot follow them.
    let school = life.money.as_mut().unwrap();
    let school = school.register_enterprise(town::SCHOOL);
    let old = school.staff[0].person.clone();
    school.resign(&old).unwrap();
    life.humans
        .registry
        .get_human_mut(&old)
        .unwrap()
        .profile
        .status = mk_core::human::HumanStatus::Dead;
    let teaches = |life: &IslandLife| {
        let school = life.money.as_ref().unwrap().enterprise(town::SCHOOL);
        school.unwrap().staff.first().map(|s| s.person.clone())
    };
    let mut lost = IslandLife::restore(canon(), life.snapshot()).unwrap();
    for _ in 0..2 * 86_400 / STEP {
        lost.advance(STEP).unwrap();
    }
    assert_eq!(teaches(&lost), None);
    assert_eq!(
        lost.apprentices.hours[&pupil][&teacher], learnt,
        "no teacher"
    );

    // Whoever learnt it all can.
    let hours = life.apprentices.hours.get_mut(&pupil).unwrap();
    hours.insert(teacher, 3_600.0);
    for _ in 0..2 * 86_400 / STEP {
        life.advance(STEP).unwrap();
    }
    assert_eq!(teaches(&life), Some(pupil));
    life.audit_society().unwrap();
}

/// The farm is short, its grower has walked out, and it can neither earn nor
/// hire while it owes them. The founders settle it, and it opens again.
#[test]
fn a_farm_its_grower_left_unpaid_opens_again() {
    let mut life = island();
    let farm = |life: &IslandLife| {
        let money = life.money.as_ref().unwrap();
        money.enterprise(town::ESTATE_FARM).unwrap().clone()
    };
    let grower = farm(&life).staff[0].person.clone();
    let till = balance(&life, &farm(&life).holder());
    if till > 0 {
        let holder = farm(&life).holder();
        move_money(&mut life, &holder, &Holder::Bank, till);
    }
    let books = life.money.as_mut().unwrap();
    let books = books.register_enterprise(town::ESTATE_FARM);
    books.record_hours(&pay(), &grower, 10.0).unwrap();
    books.resign(&grower).unwrap();
    assert!(farm(&life).is_behind_on_pay() || farm(&life).former[0].is_owed());

    let left = farm(&life).staff.len();

    call_payday(&mut life);
    for _ in 0..3 * 86_400 / STEP {
        life.advance(STEP).unwrap();
        if farm(&life).staff.len() > left {
            break;
        }
    }
    let farms = farm(&life);
    let slip = farms.payslips.iter().find(|s| s.person == grower).cloned();
    let slip = slip.expect("the grower's pay was processed");
    assert!(
        slip.person == grower && slip.paid > 0 && slip.owed == 0,
        "{slip:?}"
    );
    assert_eq!(farm(&life).staff.len(), left + 1, "somebody takes it on");
    life.audit_society().unwrap();
}

/// The farm keeps its grower: the founders make up what it is short of on
/// payday, before anybody has to walk out.
#[test]
fn the_founders_make_up_the_farms_pay_and_the_grower_stays() {
    let mut life = island();
    let farm = |life: &IslandLife| {
        let money = life.money.as_ref().unwrap();
        money.enterprise(town::ESTATE_FARM).unwrap().clone()
    };
    let grower = farm(&life).staff[0].person.clone();
    let till = balance(&life, &farm(&life).holder());
    if till > 0 {
        let holder = farm(&life).holder();
        move_money(&mut life, &holder, &Holder::Bank, till);
    }
    let books = life.money.as_mut().unwrap();
    let books = books.register_enterprise(town::ESTATE_FARM);
    books.record_hours(&pay(), &grower, 10.0).unwrap();
    let takings = farm(&life).month_income;

    call_payday(&mut life);
    for _ in 0..3 * 86_400 / STEP {
        if farm(&life).payroll_due_s.is_none() {
            break;
        }
        life.advance(STEP).unwrap();
    }

    let farms = farm(&life);
    let slip = farms.payslips.iter().find(|s| s.person == grower).cloned();
    let slip = slip.expect("the grower's pay was processed");
    assert!(
        slip.person == grower && slip.paid > 0 && slip.owed == 0,
        "{slip:?}"
    );
    assert!(farm(&life).staff.iter().any(|s| s.person == grower));
    // It came through the farm's account, from both founders alike.
    let ledger = &life.money.as_ref().unwrap().ledger;
    let put_in = |founder: &str| -> i64 {
        let to = Holder::Enterprise(town::ESTATE_FARM.into());
        let from = Movement::Paid {
            from: person(founder),
        };
        ledger
            .log()
            .iter()
            .filter(|t| t.memo == "owners cover wages" && t.to == to && t.movement == from)
            .map(|t| t.cents)
            .sum()
    };
    let (d, k) = (put_in("Gem-D"), put_in("Gem-K"));
    assert!(d > 0 && (d - k).abs() <= 1, "{d} and {k} cents");
    let sold = farm(&life).month_income - takings;
    assert!(sold < d + k, "their money is not takings");
    life.audit_society().unwrap();
}
