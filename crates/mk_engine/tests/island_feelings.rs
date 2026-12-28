//! What happens to people moves their feelings, the feelings last as long as
//! real ones, and they tilt what people choose (D48).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanId, HumanSchema};
use mk_core::rng::RngRegistry;
use mk_engine::humans::autonomy::mood_odds;
use mk_engine::humans::comprehensive_emotion::TAXONOMY;
use mk_engine::humans::dark_triad::{
    MACHIAVELLIANISM, MACHIAVELLIANISM_WITH_NARCISSISM, MACHIAVELLIANISM_WITH_PSYCHOPATHY,
    NARCISSISM, PSYCHOPATHY, PSYCHOPATHY_WITH_NARCISSISM,
};
use mk_engine::humans::emotion::{Feeling, JOY_LASTS_H, SADNESS_LASTS_H};
use mk_engine::humans::feelings::{FORGIVENESS_LOG_ODDS, STRAY_IN_A_YEAR};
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
    // The rest by their own name, or by the nearest the source asked about.
    for feeling in Feeling::ALL {
        let asked = match feeling {
            Feeling::Love | Feeling::Nostalgia => "being_touched",
            Feeling::Hate | Feeling::Resentment => "hatred",
            Feeling::Pity => "compassion",
            Feeling::Despair => "desperation",
            Feeling::Embarrassment => "shame",
            Feeling::Envy => "jealousy",
            Feeling::Contempt => "disgust",
            Feeling::Triumph => "pride",
            Feeling::Awe => "admiration",
            Feeling::Curiosity | Feeling::Schadenfreude => "enthusiasm",
            named => named.name(),
        };
        assert_eq!(
            lasts.get(asked, "hours"),
            Some(feeling.lasts_h()),
            "{feeling:?}"
        );
    }
    let ratings = table("emotion_word_ratings");
    for emotion in &TAXONOMY {
        let rated = ["valence", "arousal", "dominance"].map(|c| ratings.get(emotion.name, c));
        assert_eq!(rated, emotion.rated.map(Some), "{}", emotion.name);
    }
    let (norms, inherited) = (table("dark_triad_norms"), table("dark_triad_heritability"));
    for (name, norm) in [
        ("narcissism", NARCISSISM),
        ("machiavellianism", MACHIAVELLIANISM),
        ("psychopathy", PSYCHOPATHY),
    ] {
        let columns = ["men_mean", "men_sd", "women_mean", "women_sd", "alpha"];
        let ours = [
            norm.men.0,
            norm.men.1,
            norm.women.0,
            norm.women.1,
            norm.alpha,
        ];
        assert_eq!(columns.map(|c| norms.get(name, c)), ours.map(Some));
        assert_eq!(
            inherited.get(name, "additive_genetic"),
            Some(norm.heritability)
        );
    }
    let together = table("dark_triad_correlations");
    for (pair, r) in [
        (
            "machiavellianism_psychopathy",
            MACHIAVELLIANISM_WITH_PSYCHOPATHY,
        ),
        (
            "machiavellianism_narcissism",
            MACHIAVELLIANISM_WITH_NARCISSISM,
        ),
        ("psychopathy_narcissism", PSYCHOPATHY_WITH_NARCISSISM),
    ] {
        assert_eq!(together.get(pair, "r"), Some(r));
    }
    assert_eq!(
        table("forgiveness_over_time").get("3_months", "log_odds"),
        Some(FORGIVENESS_LOG_ODDS)
    );
    assert_eq!(
        table("affair_in_a_year").get("married", "share"),
        Some(STRAY_IN_A_YEAR)
    );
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

#[test]
fn pay_that_comes_gladdens_and_pay_that_does_not_saddens() {
    for funded in [true, false] {
        let mut life = island();
        if funded {
            life.apply_command(IslandCommand::FundEnterprise {
                enterprise: HEALTH.to_string(),
                cents: 1_000_000,
            })
            .expect("the founders fund the clinic");
        } else {
            // The founders would make up the pay if they had anything.
            let (now_s, money) = (life.sim_time_s, life.money.as_mut().unwrap());
            for founder in ["Gem-D", "Gem-K"] {
                let founder = Holder::Person(founder.to_string());
                let held = money.ledger.balance(&founder);
                money
                    .ledger
                    .transfer(now_s, &founder, &Holder::Bank, held, "spent")
                    .expect("it is theirs");
            }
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
        let change = person(&life, &worker).emotion.mood_points() - before;
        if funded {
            assert!(change > 5.0, "paid: {change}");
        } else {
            assert!(change < -5.0, "unpaid: {change}");
        }
        let worker = person(&life, &worker);
        for owner in ["Gem-D", "Gem-K"] {
            assert_eq!(worker.grudge_against(owner) > 0.1, !funded, "{owner}");
        }
        assert_eq!(worker.emotion.stirred(Feeling::Anger) > 0.1, !funded);
        assert_eq!(worker.emotion.stirred(Feeling::Relief) > 0.1, funded);
    }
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
fn everyone_feels_all_of_them_and_no_two_people_are_alike() {
    let mut life = island();
    for _ in 0..2 * 60 {
        life.advance(STEP).unwrap();
    }
    let mut natures = std::collections::BTreeSet::new();
    for human in life.humans.registry.iter() {
        assert_eq!(human.comprehensive_emotion.felt.len(), TAXONOMY.len());
        let strong = human.comprehensive_emotion.strongest(1)[0].1;
        assert!(strong > 0.1, "{}: {strong}", human.agent_id());
        if life.townsfolk.contains(human.agent_id()) {
            natures.insert(format!("{:?}", human.dark_triad.facets()));
        }
    }
    assert_eq!(natures.len(), life.townsfolk.len());
}

#[test]
fn feelings_survive_a_save_and_old_saves_load_without_them() {
    let mut life = island();
    let id = life.townsfolk.iter().next().unwrap().clone();
    let other = life.townsfolk.iter().nth(1).unwrap().clone();
    let wronged = life.humans.registry.get_human_mut(&id).unwrap();
    wronged.wronged_by(&other, 0.6);
    wronged.moved_by(mk_engine::humans::feelings::ATTACKED, 1.0);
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
