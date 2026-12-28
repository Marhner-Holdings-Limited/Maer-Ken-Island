//! People work shifts, ring in sick, take leave they were given, and are
//! warned when they do not come. Gem-D sees to it until a manager is hired
//! (owner, 2026-12-28; D70).

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::HumanStatus;
use mk_engine::humans::ActionKind;
use mk_engine::regional::actions::{NativeTimedActionCommand, TimedActionRequest};
use mk_engine::regional::commands::{Applied, IslandCommand};
use mk_engine::regional::economy::attendance::{
    Absence, Attendance, LeaveRequest, Plan, Reason, Shift, Warning, WarningLevel, SHIFTS_A_WEEK,
    SHIFT_H, SICK_DAYS_TAKEN_A_YEAR,
};
use mk_engine::regional::economy::enterprise::Employee;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::town;
use mk_engine::regional::training::{Trade, STUDY_YEAR_H};
use mk_engine::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};
use mk_island::{IslandProfile, IslandScenario};

const STEP: u64 = 60;
const DAY: u64 = 86_400;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"))
}

fn island() -> IslandLife {
    static BOOTSTRAPPED: OnceLock<IslandLifeSnapshot> = OnceLock::new();
    let snapshot = BOOTSTRAPPED
        .get_or_init(|| {
            let mut scenario =
                IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
            scenario.profile = IslandProfile::test_small();
            scenario.seed = [0; 32];
            scenario.seed[0] = 16;
            scenario.canon_path = repo("fixtures/island/canon.json");
            scenario.spin_up_years = 0;
            scenario.estate_patch.tree_cap = 50;
            IslandLife::bootstrap(scenario, canon())
                .expect("test island bootstraps")
                .snapshot()
        })
        .clone();
    IslandLife::restore(canon(), snapshot).expect("test island restores")
}

fn staff(life: &IslandLife) -> Vec<&Employee> {
    let money = life.money.as_ref().unwrap();
    money.enterprises.iter().flat_map(|e| &e.staff).collect()
}

fn clinic(life: &mut IslandLife) -> &mut Vec<Employee> {
    let money = life.money.as_mut().unwrap();
    let clinic = money
        .enterprises
        .iter_mut()
        .find(|e| e.name == town::HEALTH);
    &mut clinic.unwrap().staff
}

/// A shift the clinic's first worker is about to have missed.
fn miss_a_shift(life: &mut IslandLife) {
    let start_s = life.sim_time_s;
    let ending = start_s - 9 * 3_600;
    let worker = &mut clinic(life)[0];
    worker.attendance.last_start_s = Some(start_s);
    worker.attendance.shift = Some(Shift {
        start_s: ending,
        plan: Plan::NotGoing,
        worked_s: 0.0,
        nothing_to_do: false,
    });
}

fn until(life: &mut IslandLife, limit_s: u64, done: impl Fn(&mut IslandLife) -> bool) -> bool {
    for _ in 0..limit_s / STEP {
        if done(life) {
            return true;
        }
        life.advance(STEP).unwrap();
    }
    done(life)
}

#[test]
fn the_rate_of_illness_is_the_reference_packs() {
    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let days = library
        .item(ReferenceDomain::Industry, "days_absent_per_employee")
        .unwrap()
        .point();
    assert_eq!(days, Some(SICK_DAYS_TAKEN_A_YEAR));
}

#[test]
fn staff_work_most_of_five_shifts_a_week_and_only_on_them() {
    let mut life = island();
    let mut worked_off_shift = 0;
    for _ in 0..7 * DAY / STEP {
        life.advance(STEP).unwrap();
        for s in staff(&life) {
            let working = life
                .humans
                .registry
                .get_human(&s.person)
                .is_some_and(|h| h.economy_action.kind == ActionKind::Work);
            worked_off_shift += usize::from(working && s.attendance.shift.is_none());
        }
    }
    assert_eq!(worked_off_shift, 0);
    let week = SHIFTS_A_WEEK as f64 * SHIFT_H;
    // The garden has less than a week's work in it.
    let paid_by_the_hour: Vec<f64> = life
        .money
        .as_ref()
        .unwrap()
        .enterprises
        .iter()
        .filter(|e| e.name != town::ESTATE_FARM)
        .flat_map(|e| e.staff.iter().map(|s| s.hours_unpaid))
        .collect();
    let mean = paid_by_the_hour.iter().sum::<f64>() / paid_by_the_hour.len() as f64;
    assert!(
        (0.7 * week..=week).contains(&mean),
        "{mean} h of {week}: {paid_by_the_hour:?}"
    );
    assert!(paid_by_the_hour.iter().all(|h| *h <= week + 0.1));
}

#[test]
fn gem_d_takes_the_time_to_warn_whoever_did_not_come() {
    let mut life = island();
    life.advance(10 * 3_600).unwrap();
    let shaky = clinic(&mut life)[0].person.clone();
    assert_eq!(
        life.attendance_reviewers(town::HEALTH, false)[0],
        "Gem-D".to_string()
    );
    let review = |id: &str| {
        IslandCommand::NativeTimedAction(NativeTimedActionCommand {
            inhabitant_id: id.to_string(),
            request: TimedActionRequest::ReviewAttendance {
                enterprise: town::HEALTH.to_string(),
            },
        })
    };
    assert!(
        life.apply_command(review("Gem-D")).is_err(),
        "nothing to look at"
    );
    miss_a_shift(&mut life);
    life.advance(STEP).unwrap();
    let missed = clinic(&mut life)[0].attendance.absences.clone();
    assert_eq!(missed.len(), 1);
    assert_eq!(missed[0].reason, Reason::NoShow);
    assert!(
        life.apply_command(review(&shaky)).is_err(),
        "not theirs to see to"
    );
    assert!(until(&mut life, 2 * DAY, |l| {
        !clinic(l)[0].attendance.warnings.is_empty()
    }));
    let warning = clinic(&mut life)[0].attendance.warnings[0].clone();
    assert_eq!(warning.by, "Gem-D");
    assert_eq!(warning.level, WarningLevel::First);
    assert_eq!(warning.shift_s, missed[0].shift_s);
    // It took her a quarter of an hour, and it hurt.
    assert!(warning.at_s >= life.sim_time_s.saturating_sub(2 * STEP));
    let human = life.humans.registry.get_human(&shaky).unwrap();
    assert!(human.emotion.stirred_sadness > 0.0);
}

#[test]
fn after_a_final_warning_the_grower_is_sacked_paid_up_and_replaced() {
    let mut life = island();
    life.advance(10 * 3_600).unwrap();
    let now_s = life.sim_time_s;
    let farm = |life: &IslandLife| {
        let money = life.money.as_ref().unwrap();
        money.enterprise(town::ESTATE_FARM).unwrap().clone()
    };
    let grower = farm(&life).staff[0].person.clone();
    let business = life
        .money
        .as_mut()
        .unwrap()
        .register_enterprise(town::ESTATE_FARM);
    let worker = &mut business.staff[0];
    worker.leave_balance_hours = 12.0;
    worker.attendance.warnings.push(Warning {
        at_s: now_s - 9 * 3_600,
        level: WarningLevel::Final,
        by: "Gem-D".to_string(),
        shift_s: 0,
    });
    worker.attendance.absences.push(Absence {
        shift_s: now_s - 3_600,
        reason: Reason::NoShow,
        seen_by: None,
    });
    let feeling = |life: &IslandLife| {
        let h = life.humans.registry.get_human(&grower).unwrap();
        h.emotion.stirred_sadness
    };
    let before = feeling(&life);
    assert!(until(&mut life, 2 * DAY, |l| !farm(l).sacked.is_empty()));
    assert!(feeling(&life) > before);
    let gone = farm(&life).sacked[0].clone();
    assert_eq!(gone.person, grower);
    assert!(gone.leave_hours_unpaid >= 12.0, "their leave is paid out");
    assert!(gone.is_owed() && life.money.as_ref().unwrap().owes_wages(&grower));

    // Somebody else has the garden before long, and never them.
    assert!(until(&mut life, 2 * DAY, |l| !farm(l).staff.is_empty()));
    assert_ne!(farm(&life).staff[0].person, grower);
    life.audit_society().unwrap();
}

#[test]
fn a_manager_once_hired_sees_to_the_staff_and_gem_d_to_the_manager() {
    let mut life = island();
    life.advance(10 * 3_600).unwrap();
    let hire = || IslandCommand::HireManager {
        enterprise: town::HEALTH.to_string(),
    };
    let Ok(Applied::ManagerHired {
        person: manager, ..
    }) = life.apply_command(hire())
    else {
        panic!("somebody takes the job");
    };
    assert!(life.apply_command(hire()).is_err(), "one manager is enough");
    assert_eq!(
        life.attendance_reviewers(town::HEALTH, false),
        std::slice::from_ref(&manager)
    );
    assert_eq!(life.attendance_reviewers(town::HEALTH, true)[0], "Gem-D");
    miss_a_shift(&mut life);
    assert!(until(&mut life, 3 * DAY, |l| {
        !clinic(l)[0].attendance.warnings.is_empty()
    }));
    assert_eq!(clinic(&mut life)[0].attendance.warnings[0].by, manager);
    // With the manager gone it is Gem-D's again.
    let h = life.humans.registry.get_human_mut(&manager).unwrap();
    h.profile.status = HumanStatus::Dead;
    assert_eq!(life.attendance_reviewers(town::HEALTH, false)[0], "Gem-D");
}

#[test]
fn leave_is_asked_of_gem_d_and_paid() {
    let mut life = island();
    let now_s = life.sim_time_s;
    let worker = &mut clinic(&mut life)[0];
    worker.leave_balance_hours = 40.0;
    worker.attendance.leave = Some(LeaveRequest {
        from_s: now_s + 2 * DAY,
        shifts_left: 1,
        approved: false,
    });
    assert!(until(&mut life, 2 * DAY, |l| {
        clinic(l)[0]
            .attendance
            .leave
            .as_ref()
            .is_some_and(|l| l.approved)
    }));
    assert!(until(&mut life, 4 * DAY, |l| {
        clinic(l)[0].leave_hours_unpaid > 0.0
    }));
    let worker = &clinic(&mut life)[0];
    assert_eq!(worker.leave_hours_unpaid, SHIFT_H);
    assert!(worker.attendance.warnings.is_empty());
}

#[test]
fn rosters_survive_a_save_and_older_saves_have_none() {
    let mut life = island();
    assert!(until(&mut life, 2 * DAY, |l| {
        staff(l).iter().any(|s| s.attendance.shift.is_some())
    }));
    let digest = life.state_digest();
    let mut restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.state_digest(), digest);
    for l in [&mut life, &mut restored] {
        l.advance(DAY).unwrap();
    }
    assert_eq!(life.state_digest(), restored.state_digest());

    let mut old = serde_json::to_value(staff(&life)[0]).unwrap();
    old.as_object_mut().unwrap().remove("attendance");
    let old: Employee = serde_json::from_value(old).unwrap();
    assert_eq!(old.attendance, Attendance::default());
}

#[test]
fn people_without_jobs_train_and_then_fill_the_places_that_need_it() {
    let mut life = island();
    assert!(until(&mut life, 3 * DAY, |l| {
        l.training.studying.values().any(|s| s.hours > 1.0)
    }));
    let employed: Vec<String> = staff(&life).iter().map(|s| s.person.clone()).collect();
    for id in life.training.studying.keys() {
        assert!(!employed.contains(id), "{id} has a job");
    }
    let teacher = |life: &IslandLife| {
        let school = life.money.as_ref().unwrap().enterprise(town::SCHOOL);
        school.unwrap().staff.first().map(|s| s.person.clone())
    };
    let first = teacher(&life).expect("a teacher came with the town");
    assert!(life.training.is_trained(&first, Trade::Teacher));

    // The teacher is gone, and nobody untrained is given the class.
    let school = life
        .money
        .as_mut()
        .unwrap()
        .register_enterprise(town::SCHOOL);
    school.sack(&first).unwrap();
    life.advance(DAY).unwrap();
    assert_eq!(teacher(&life), None);
    assert!(!life.training.is_trained(&first, Trade::Nurse));

    // Three years of study later, somebody can take it.
    let (student, study) = life
        .training
        .studying
        .iter_mut()
        .find(|(_, s)| s.trade == Trade::Teacher)
        .expect("somebody is training to teach");
    let student = student.clone();
    study.hours = 3.0 * STUDY_YEAR_H;
    assert!(until(&mut life, 5 * DAY, |l| teacher(l).is_some()));
    assert_eq!(teacher(&life), Some(student.clone()));
    assert!(!life.training.studying.contains_key(&student));
}
