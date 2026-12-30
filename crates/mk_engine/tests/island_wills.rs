//! Wills and inheritance (`regional/wills.rs`, D71): Gem-D makes their own
//! will, somebody looks after what the dead leave, and it goes to whoever the
//! will or the law says.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::HumanStatus;
use mk_engine::regional::actions::{NativeTimedActionCommand, TimedActionRequest};
use mk_engine::regional::commands::IslandCommand;
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::town;
use mk_engine::regional::wills::{Will, Wishes, SHARED_OUT_AFTER_S};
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

fn person(id: &str) -> Holder {
    Holder::Person(id.to_string())
}

fn balance(life: &IslandLife, id: &str) -> i64 {
    life.money.as_ref().unwrap().ledger.balance(&person(id))
}

fn kill(life: &mut IslandLife, id: &str) {
    let human = life.humans.registry.get_human_mut(id).unwrap();
    human.profile.status = HumanStatus::Dead;
    human.death_reason = Some("natural".to_string());
    life.advance(STEP).unwrap();
}

/// Six months go by for `id`'s estate, and nothing else.
fn six_months_pass(life: &mut IslandLife, id: &str) {
    let estate = life.society.estates.get_mut(id).unwrap();
    assert!(life.sim_time_s < estate.died_s + SHARED_OUT_AFTER_S);
    // Told as a death long ago rather than half a year of island.
    life.sim_time_s += SHARED_OUT_AFTER_S;
    life.settle_estates_that_are_due().unwrap();
    life.sim_time_s -= SHARED_OUT_AFTER_S;
}

fn saves(life: &IslandLife) {
    life.audit_society().unwrap();
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.state_digest(), life.state_digest());
}

fn two_townspeople(life: &IslandLife) -> [String; 2] {
    let mut grown = life.townsfolk.iter().filter(|id| {
        let human = life.humans.registry.get_human(id).unwrap();
        human.development.age_years >= 18.0
    });
    [(); 2].map(|()| grown.next().unwrap().clone())
}

#[test]
fn gem_d_makes_a_will_of_their_own() {
    let mut life = island();
    assert!(life.society.wills.is_empty(), "nobody wrote it for them");
    // Somebody this careful sees to it within days, not a month.
    let gem_d = life.humans.registry.get_human_mut("Gem-D").unwrap();
    gem_d.profile.temperament_matrix.conscientiousness = 1.0;
    gem_d.profile.neurocognitive_profile.task_initiation_cost = 0.0;
    for _ in 0..14 * DAY / STEP {
        if life.society.wills.contains_key("Gem-D") {
            break;
        }
        life.advance(STEP).unwrap();
    }
    let will = life.society.wills.get("Gem-D").expect("a will by now");
    let shares = &will.wishes.shares;
    let whole: f64 = shares.iter().map(|(_, share)| share).sum();
    assert!((whole - 1.0).abs() < 1e-9);
    assert!(shares.iter().any(|(who, _)| who == "Gem-K"), "{shares:?}");
    assert_ne!(will.witnesses[0], will.witnesses[1]);
    for witness in &will.witnesses {
        assert!(witness != "Gem-D" && shares.iter().all(|(who, _)| who != witness));
    }
    saves(&life);
}

#[test]
fn a_will_leaves_the_whole_to_other_people() {
    let mut life = island();
    let [a, b] = two_townspeople(&life);
    let mut make = |executor: &str, shares: &[(&str, f64)]| {
        life.submit_native_timed_action(NativeTimedActionCommand {
            inhabitant_id: "Gem-D".to_string(),
            request: TimedActionRequest::MakeWill {
                wishes: Wishes {
                    executor: executor.to_string(),
                    shares: shares.iter().map(|(w, s)| (w.to_string(), *s)).collect(),
                },
            },
        })
    };
    assert!(make(&a, &[(&b, 0.5)]).is_err(), "half is left over");
    assert!(make(&a, &[(&b, 0.5), (&b, 0.5)]).is_err());
    assert!(make(&a, &[("Gem-D", 1.0)]).is_err());
    assert!(make("Gem-D", &[(&b, 1.0)]).is_err());
    assert!(make(&a, &[("nobody", 1.0)]).is_err());
    assert!(make(&a, &[(&b, 1.0)]).is_ok());
}

#[test]
fn without_a_will_gem_k_looks_after_it_all_and_then_has_it() {
    let mut life = island();
    let before = balance(&life, "Gem-D");
    kill(&mut life, "Gem-D");
    assert!(life.society.estates.contains_key("Gem-D"));

    // Gem-K runs the businesses, and lives on the estate meanwhile.
    assert_eq!(life.payroll_processors(town::HEALTH), ["Gem-K"]);
    assert_eq!(balance(&life, "Gem-K"), 0);
    life.advance(DAY).unwrap();
    assert!(life.society.estates.contains_key("Gem-D"), "not yet");
    saves(&life);

    six_months_pass(&mut life, "Gem-D");
    assert_eq!(balance(&life, "Gem-D"), 0);
    let has = balance(&life, "Gem-K");
    assert!(has > before * 9 / 10, "{has} of {before}");
    let money = life.money.as_ref().unwrap();
    assert_eq!(money.owners, [(person("Gem-K"), 1.0)]);
    for business in &money.enterprises {
        assert_eq!(business.shareholders, money.owners, "{}", business.name);
    }
    let properties = &life.placed.property.properties;
    assert!(properties.iter().any(|p| p.owner_agent_ids == ["Gem-K"]));

    // And can put money into them.
    life.apply_command(IslandCommand::FundEnterprise {
        enterprise: town::HEALTH.to_string(),
        cents: 1_000,
    })
    .unwrap();
    assert_eq!(balance(&life, "Gem-K"), has - 1_000);
    saves(&life);
}

#[test]
fn a_will_is_followed_and_its_executor_sees_to_it() {
    let mut life = island();
    let [friend, dead] = two_townspeople(&life);
    let shares = [("Gem-K", 0.5), (friend.as_str(), 0.25), (&dead, 0.25)];
    let will = Will {
        made_s: life.sim_time_s,
        wishes: Wishes {
            executor: friend.clone(),
            shares: shares.map(|(who, s)| (who.to_string(), s)).to_vec(),
        },
        witnesses: ["x".to_string(), "y".to_string()],
    };
    life.society.wills.insert("Gem-D".to_string(), will);
    kill(&mut life, &dead);
    kill(&mut life, "Gem-D");
    assert_eq!(
        life.payroll_processors(town::HEALTH),
        std::slice::from_ref(&friend)
    );

    let had = balance(&life, &friend);
    six_months_pass(&mut life, "Gem-D");
    // What the dead would have had goes to the others in their shares.
    let (k, friends) = (balance(&life, "Gem-K"), balance(&life, &friend) - had);
    assert!((k - 2 * friends).abs() <= 2, "{k} {friends}");
    let owners = life.money.as_ref().unwrap().owners.clone();
    assert_eq!(owners[0].0, person("Gem-K"));
    assert_eq!(owners[1].0, person(&friend));
    assert!((owners[0].1 - 2.0 / 3.0).abs() < 1e-9);

    // Both have a say now, and the wages are still paid.
    assert_eq!(
        life.payroll_processors(town::HEALTH),
        ["Gem-K".to_string(), friend]
    );
    let owed = |life: &IslandLife| -> i64 {
        let money = life.money.as_ref().unwrap();
        let clinic = money.enterprise(town::HEALTH).unwrap();
        clinic.staff.iter().map(|s| s.wages_owed).sum()
    };
    life.advance(2 * DAY).unwrap();
    life.apply_command(IslandCommand::RunEnterprisePayroll)
        .unwrap();
    life.advance(2 * DAY).unwrap();
    let clinic = life.money.as_ref().unwrap().enterprise(town::HEALTH);
    assert!(clinic.unwrap().payslips.iter().any(|slip| slip.paid > 0));
    assert_eq!(owed(&life), 0);
    saves(&life);
}
