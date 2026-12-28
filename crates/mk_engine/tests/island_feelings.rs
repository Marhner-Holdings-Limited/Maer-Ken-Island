//! What happens to people moves their feelings, the feelings last as long as
//! real ones, and they tilt what people choose (D48).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanId, HumanSchema};
use mk_core::rng::RngRegistry;
use mk_engine::humans::autonomy::mood_odds;
use mk_engine::humans::character::{Spread, EMOTIONAL_STABILITY};
use mk_engine::humans::emotion::{Feeling, JOY_LASTS_H, SADNESS_LASTS_H};
use mk_engine::humans::lifecycle::conceive_embryo;
use mk_engine::humans::reproduction::{Pregnancy, GESTATION_YEARS};
use mk_engine::humans::{ActionKind, AgentWorldObservation, HumanBeing};
use mk_engine::regional::commands::IslandCommand;
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::town::HEALTH;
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

fn person<'a>(life: &'a IslandLife, id: &str) -> &'a HumanBeing {
    life.humans.registry.get_human(id).expect("they exist")
}

#[test]
fn the_figures_are_the_reference_packs() {
    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let table = |key: &str| {
        let item = library.item(ReferenceDomain::Humans, key).unwrap();
        item.table().unwrap().clone()
    };
    let lasts = table("emotion_episode_duration");
    assert_eq!(lasts.get("joy", "hours"), Some(JOY_LASTS_H));
    assert_eq!(lasts.get("sadness", "hours"), Some(SADNESS_LASTS_H));
    let odds = table("mood_activity_odds");
    for (action, activity) in [
        (ActionKind::Explore, "nature"),
        (ActionKind::WebSearch, "leisure"),
        (ActionKind::SocialApproach, "chatting"),
        (ActionKind::SeekFood, "eating"),
        (ActionKind::Work, "working"),
        (ActionKind::Rest, "resting"),
    ] {
        for (points, column) in [(-10.0, "odds_when_lower"), (10.0, "odds_when_higher")] {
            let cited = odds.get(activity, column).unwrap();
            assert!((mood_odds(action, points) - cited).abs() < 1e-5);
        }
        assert_eq!(mood_odds(action, 0.0), 1.0);
    }
}

/// How often each action is chosen in `ticks` weighings of the same moment, by
/// somebody this hungry and `mood` points from their usual mood.
fn choices(mood: f64, hunger: f64, ticks: u64) -> BTreeMap<String, u64> {
    let mut human =
        HumanBeing::from_schema(HumanId::new(1), HumanSchema::canonical_minimal("mood"));
    human.needs.fatigue = 0.3;
    human.needs.hunger = hunger;
    let observation = AgentWorldObservation {
        shelter_quality: 1.0,
        social_density: 0.3,
        wage_need: 0.6,
        ..AgentWorldObservation::default()
    };
    // Work and company draw them equally in their usual mood.
    let work = (human.genetics.heritable_stability * 0.6 + 0.6 * 0.4) * 0.7;
    human.genetics.extraversion = (work - 0.3 * 0.6) / 0.35;
    let registry = RngRegistry::new([7; 32]);
    let mut counts = BTreeMap::new();
    for tick in 0..ticks {
        let action = human.autonomous_mind.clone().choose_in_mood(
            mood,
            &human.needs,
            &observation,
            &human.genetics,
            &human.carrying,
            &human.dark_triad,
            &human.core_systems,
            &human.reproduction,
            &human.neurochemistry,
            Some(&human.formal_predictive_processing),
            None,
            1,
            tick,
            &registry,
        );
        *counts.entry(format!("{:?}", action.kind)).or_insert(0) += 1;
    }
    counts
}

#[test]
fn a_low_mood_seeks_company_and_a_good_one_works() {
    let count = |c: &BTreeMap<String, u64>, k: &str| c.get(k).copied().unwrap_or(0);
    let [low, usual, good] = [-30.0, 0.0, 30.0].map(|mood| choices(mood, 0.0, 4_000));
    for (kind, less, more) in [("SocialApproach", &good, &low), ("Work", &low, &good)] {
        assert!(
            count(&usual, kind) > 400,
            "{kind} is a real choice: {usual:?}"
        );
        assert!(count(less, kind) < count(&usual, kind), "{kind}");
        assert!(count(&usual, kind) < count(more, kind), "{kind}");
    }
}

#[test]
fn no_mood_keeps_the_hungry_from_eating() {
    for mood in [-50.0, 50.0] {
        let chosen = choices(mood, 1.0, 500);
        // Work earns a meal too, so the odd choice of it is not a mood's doing
        // alone.
        assert!(chosen["SeekFood"] > 475, "{mood}: {chosen:?}");
    }
}

#[test]
fn a_death_is_felt_by_the_partner_and_fades() {
    let mut life = island();
    let grown: Vec<String> = life
        .townsfolk
        .iter()
        .filter(|id| person(&life, id).development.age_years >= 18.0)
        .cloned()
        .collect();
    let (dying, partner, stranger) = (&grown[0], &grown[1], &grown[2]);
    for (a, b) in [(dying, partner), (partner, dying)] {
        life.humans.registry.get_human_mut(a).unwrap().pair_bond = Some(b.clone());
    }
    // Older than anybody lives: dead of old age within the minute.
    let body = life.humans.registry.get_human_mut(dying).unwrap();
    body.development.age_years = 200.0;
    let calm = person(&life, partner).emotion.mood_points();
    life.advance(STEP).unwrap();
    assert_ne!(
        person(&life, dying).profile.status,
        mk_core::human::HumanStatus::Alive
    );
    let grieving = person(&life, partner).emotion.mood_points();
    assert!(grieving < calm - 20.0, "{calm} then {grieving}");
    assert!(person(&life, stranger).emotion.mood_points() > -20.0);
    for _ in 0..5 * DAY / STEP {
        life.advance(STEP).unwrap();
    }
    let later = person(&life, partner).emotion.stirred_sadness;
    assert!(later < 0.2, "{later}");
}

/// How payday changes the mood (points) of a clinic worker this emotionally
/// stable, when the clinic has the money to pay and when it has not.
fn payday(funded: bool, stability: f64) -> f64 {
    let mut life = island();
    if funded {
        life.apply_command(IslandCommand::FundEnterprise {
            enterprise: HEALTH.to_string(),
            cents: 1_000_000,
        })
        .expect("the owner funds the clinic");
    } else {
        // Nor has its owner, who would make up the wages.
        let ledger = &mut life.money.as_mut().unwrap().ledger;
        let owner = Holder::Person("Gem-D".to_string());
        let all = ledger.balance(&owner);
        ledger
            .transfer(0, &owner, &Holder::Bank, all, "for the test")
            .unwrap();
    }
    let clinic = life
        .money
        .as_mut()
        .unwrap()
        .enterprises
        .iter_mut()
        .find(|e| e.name == HEALTH)
        .expect("the town has a clinic");
    clinic.staff[0].hours_unpaid = 10.0;
    let worker = clinic.staff[0].person.clone();
    life.humans
        .registry
        .get_human_mut(&worker)
        .unwrap()
        .profile
        .temperament_matrix
        .emotional_stability = stability as f32;
    life.apply_command(IslandCommand::RunEnterprisePayroll)
        .expect("payday is called");
    let slips = |life: &IslandLife| {
        let money = life.money.as_ref().unwrap();
        let clinic = money.enterprises.iter().find(|e| e.name == HEALTH);
        clinic.unwrap().payslips.len()
    };
    let mut before = 0.0;
    for _ in 0..3 * DAY / STEP {
        before = person(&life, &worker).emotion.mood_points();
        life.advance(STEP).unwrap();
        if slips(&life) > 0 {
            break;
        }
    }
    assert!(slips(&life) > 0, "somebody processed the pay");
    person(&life, &worker).emotion.mood_points() - before
}

#[test]
fn pay_that_comes_gladdens_and_pay_that_does_not_saddens() {
    let paid = payday(true, EMOTIONAL_STABILITY.usual);
    let unpaid = payday(false, EMOTIONAL_STABILITY.usual);
    assert!(paid > 5.0, "paid: {paid}");
    assert!(unpaid < -5.0, "unpaid: {unpaid}");
}

#[test]
fn the_less_stable_take_missing_pay_harder_and_are_as_glad_of_it() {
    let Spread { usual, sd } = EMOTIONAL_STABILITY;
    let (shaky, steady) = (payday(false, usual - sd), payday(false, usual + sd));
    // 1.55 and 0.45 of what it does to most people.
    assert!((shaky / steady - 3.44).abs() < 0.2, "{shaky} {steady}");
    let (shaky, steady) = (payday(true, usual - sd), payday(true, usual + sd));
    assert!((shaky - steady).abs() < 1.0, "{shaky} {steady}");
}

#[test]
fn a_new_child_gladdens_both_parents() {
    let mut life = island();
    let id = |sex: BiologicalSex| {
        life.humans
            .registry
            .iter()
            .find(|h| h.development.age_years >= 18.0 && *h.biological_sex() == sex)
            .expect("a grown person")
            .agent_id()
            .to_string()
    };
    let (mother, father) = (id(BiologicalSex::Female), id(BiologicalSex::Male));
    let embryo = conceive_embryo(
        person(&life, &mother),
        person(&life, &father),
        &RngRegistry::new([9; 32]),
        life.tick,
    )
    .expect("a child is conceived");
    life.humans
        .registry
        .get_human_mut(&mother)
        .unwrap()
        .reproduction
        .pregnancy = Some(Pregnancy {
        father_id: father.clone(),
        conceived_tick: life.tick,
        gestation_years: GESTATION_YEARS,
        embryo: Box::new(embryo),
    });
    life.advance(STEP).unwrap();
    for parent in [&mother, &father] {
        let mood = person(&life, parent).emotion.mood_points();
        assert!(mood > 25.0, "{parent}: {mood}");
    }
}

#[test]
fn feelings_survive_a_save_and_old_saves_load_without_them() {
    let mut life = island();
    let id = life.townsfolk.iter().next().unwrap().clone();
    life.humans
        .registry
        .get_human_mut(&id)
        .unwrap()
        .emotion
        .feel(Feeling::Sadness, 0.5);
    let mut restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    for _ in 0..3 * 60 {
        life.advance(STEP).unwrap();
        restored.advance(STEP).unwrap();
    }
    assert_eq!(life.state_digest(), restored.state_digest());

    let emotion = &person(&life, &id).emotion;
    let mut old = serde_json::to_value(emotion).unwrap();
    let fields = old.as_object_mut().unwrap();
    fields.remove("stirred_joy").unwrap();
    fields.remove("stirred_sadness").unwrap();
    let old: mk_engine::humans::EmotionSnapshot = serde_json::from_value(old).unwrap();
    assert_eq!(old.mood_points(), 0.0);
}
