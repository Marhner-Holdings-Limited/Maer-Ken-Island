//! Staff are paid every 14 days without anyone asking (Phase 4b Task 7, D62).
//! A business that is short pays what it can and owes the rest until the owner
//! approves money from the founders, and a worker who dies is still paid.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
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
fn reach_payday(life: &mut IslandLife) {
    life.money.as_mut().unwrap().next_payroll_s = Some(life.sim_time_s + STEP);
    life.advance(STEP).unwrap();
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
    assert_eq!(next, life.sim_time_s + PAY_PERIOD_S);
    // The founders' money is capital, not takings.
    assert_eq!(clinic(&life).month_income, 0);
    life.audit_society().unwrap();
}

#[test]
fn a_business_that_is_short_owes_its_staff_until_the_founders_fund_it() {
    let (mut life, nurse) = clinic_with_a_nurse();
    let before = balance(&life, &person(&nurse));
    reach_payday(&mut life);
    assert_eq!(
        balance(&life, &person(&nurse)),
        before,
        "no money to pay with"
    );
    assert_eq!(owed(&life, &nurse), Some(10 * RATE));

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
    // The clinic has nothing, so this payday only records the debt.
    reach_payday(&mut life);
    assert_eq!(owed(&life, &nurse), Some(10 * RATE));
    life.apply_command(IslandCommand::SettleDeceasedEstate {
        deceased_id: nurse.clone(),
    })
    .unwrap();

    fund(&mut life, 1_000_000).unwrap();
    let bank = balance(&life, &Holder::Bank);
    // Paid by the operator's own pay run this time: the same rules hold.
    life.apply_command(IslandCommand::RunEnterprisePayroll)
        .unwrap();

    assert_eq!(balance(&life, &person(&nurse)), 0, "no money is stranded");
    assert_eq!(balance(&life, &Holder::Bank) - bank, 10 * RATE, "no heirs");
    assert_eq!(owed(&life, &nurse), None);
    life.audit_society().unwrap();
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.state_digest(), life.state_digest());
}

#[test]
fn funding_a_business_replays_to_the_same_island() {
    let mut life = island();
    let enterprise = life.money.as_ref().unwrap().enterprises[0].name.clone();
    life.advance(STEP).unwrap();
    life.apply_command(IslandCommand::FundEnterprise {
        enterprise,
        cents: 12_345,
    })
    .unwrap();
    life.advance(STEP).unwrap();
    let replayed = replay_island(canon(), scenario(), life.replay_log(), life.tick).unwrap();
    assert_eq!(replayed.state_digest(), life.state_digest());
}
