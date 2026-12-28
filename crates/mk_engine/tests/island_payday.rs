//! Payday comes every 14 days without anyone asking (Phase 4b Task 7, D62), and
//! somebody has to process it: the business's administration team, or its
//! owners until it has one.
//! A business that is short pays what it can and owes the rest until the owner
//! approves money from the founders, and a worker who dies is still paid.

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
use mk_engine::regional::economy::money::Holder;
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
/// hours on the books, and has no money at all.
fn clinic_with_a_nurse() -> (IslandLife, String) {
    let mut life = island();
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

/// Move all that Gem-D has to the bank, or $100,000 back.
fn owners_money(life: &mut IslandLife, take: bool) {
    let ledger = &mut life.money.as_mut().unwrap().ledger;
    let (owner, bank) = (person("Gem-D"), Holder::Bank);
    let (from, to, cents) = if take {
        (&owner, &bank, ledger.balance(&owner))
    } else {
        (&bank, &owner, 10_000_000)
    };
    ledger.transfer(0, from, to, cents, "for the test").unwrap();
}

#[test]
fn the_owner_pays_the_wages_his_business_cannot() {
    let (mut life, nurse) = clinic_with_a_nurse();
    let of = |life: &IslandLife, id: &str| balance(life, &person(id));
    let before = (of(&life, "Gem-D"), of(&life, &nurse));
    assert_eq!(of(&life, "Gem-K"), 0, "all the money is Gem-D's");
    reach_payday(&mut life);
    assert_eq!(of(&life, &nurse) - before.1, 10 * RATE);
    assert_eq!(owed(&life, &nurse), Some(0));
    assert!(before.0 - of(&life, "Gem-D") >= 10 * RATE);
    // Not a cent more than the wages and the KiwiSaver on them.
    assert_eq!(balance(&life, &Holder::Enterprise(town::HEALTH.into())), 0);
    life.audit_society().unwrap();
}

#[test]
fn a_business_that_is_short_owes_its_staff_when_its_owner_is_too() {
    let (mut life, nurse) = clinic_with_a_nurse();
    owners_money(&mut life, true);
    let before = balance(&life, &person(&nurse));
    reach_payday(&mut life);
    assert_eq!(
        balance(&life, &person(&nurse)),
        before,
        "no money to pay with"
    );
    assert_eq!(owed(&life, &nurse), Some(10 * RATE));
    owners_money(&mut life, false);

    let d = balance(&life, &person("Gem-D"));
    // Enough for the townspeople on the clinic's staff too, who are owed
    // for full-time shifts.
    let applied = fund(&mut life, 1_000_001).unwrap();
    assert!(matches!(
        applied,
        Applied::EnterpriseFunded {
            cents: 1_000_001,
            ..
        }
    ));
    assert_eq!(d - balance(&life, &person("Gem-D")), 1_000_001);

    reach_payday(&mut life);
    assert_eq!(balance(&life, &person(&nurse)) - before, 10 * RATE);
    assert_eq!(owed(&life, &nurse), Some(0));
    life.audit_society().unwrap();
}

#[test]
fn the_owners_money_is_refused_where_it_may_not_go() {
    let (mut life, nurse) = clinic_with_a_nurse();
    let everything = balance(&life, &person("Gem-D")) + 1;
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

    // A dead owner's money is his estate's, not the business's.
    kill(&mut life, "Gem-D");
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
    // Neither the clinic nor its owner has anything, so this payday only
    // records the debt.
    owners_money(&mut life, true);
    reach_payday(&mut life);
    assert_eq!(owed(&life, &nurse), Some(10 * RATE));
    owners_money(&mut life, false);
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
    assert_eq!(life.payroll_processors(town::HEALTH), ["Gem-D".to_string()]);

    let started_s = life.sim_time_s;
    until_paid(&mut life);

    let hours = (life.sim_time_s - started_s) as f64 / 3_600.0;
    assert!(hours >= pay().pay_run_hours, "took {hours} h");
    assert!(balance(&life, &person(&nurse)) > before);
    assert_eq!(processed_by(&life).as_deref(), Some("Gem-D"));
}

#[test]
fn with_nobody_to_process_it_the_pay_waits() {
    let (mut life, nurse) = clinic_with_a_nurse();
    fund(&mut life, 1_000_000).unwrap();
    let before = balance(&life, &person(&nurse));
    // The nurse is no administrator and no owner.
    // Gem-K would act for Gem-D's estate.
    kill(&mut life, "Gem-D");
    kill(&mut life, "Gem-K");
    call_payday(&mut life);
    for _ in 0..240 {
        life.advance(STEP).unwrap();
    }
    assert!(pay_waiting(&life));
    assert!(life.payroll_processors(town::HEALTH).is_empty());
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
    assert_eq!(life.payroll_processors(town::HEALTH), ["Gem-D".to_string()]);
}

#[test]
fn nobody_is_made_an_administrator_who_is_not_free_and_willing() {
    let (mut life, _) = clinic_with_a_nurse();
    let hire = |enterprise: &str| IslandCommand::HireAdministrator {
        enterprise: enterprise.to_string(),
    };
    assert!(life.apply_command(hire("No Such Business")).is_err());
    // Gem-D stands in for a townsperson who wants for nothing: beside their
    // savings the wage is no reason to give up their rest.
    life.townsfolk = std::iter::once("Gem-D".to_string()).collect();
    let gem_d = life.humans.registry.get_human_mut("Gem-D").unwrap();
    gem_d.needs.fatigue = 0.5;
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
