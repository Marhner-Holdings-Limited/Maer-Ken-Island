//! People grow close to those they spend time with, go to and talk to friends
//! before strangers, mourn them, and tell each other where food is (D49).

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
use mk_core::rng::RngRegistry;
use mk_engine::humans::bonds::{Closeness, CASUAL_FRIEND_H, CLOSE_FRIEND_H, FRIEND_H};
use mk_engine::humans::emotion::Feeling;
use mk_engine::humans::{ActionKind, HumanBeing, HumanSystem};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::place_memory::KnownPlaces;
use mk_engine::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};
use mk_island::{IslandProfile, IslandScenario};

const STEP: u64 = 60;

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

/// Grown townspeople of different households, who start as strangers.
fn strangers(life: &IslandLife) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for id in &life.townsfolk {
        let p = person(life, id);
        if p.development.age_years >= 18.0 && found.iter().all(|f| !p.time_together.contains_key(f))
        {
            found.push(id.clone());
        }
    }
    found
}

#[test]
fn the_figures_are_the_reference_packs() {
    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let table = |key: &str| {
        let item = library.item(ReferenceDomain::Humans, key).unwrap();
        item.table().unwrap().clone()
    };
    let hours = table("friendship_hours");
    assert_eq!(hours.get("casual friend", "hours"), Some(CASUAL_FRIEND_H));
    assert_eq!(hours.get("friend", "hours"), Some(FRIEND_H));
    assert_eq!(hours.get("close friend", "hours"), Some(CLOSE_FRIEND_H));
    assert_eq!(
        table("time_use").get("socialising and communicating", "everybody"),
        Some(mk_engine::humans::needs::COMPANY_SATISFIES_H)
    );
    let craving = library
        .item(ReferenceDomain::Humans, "isolation_that_brings_craving")
        .unwrap();
    assert_eq!(
        craving.point(),
        Some(mk_engine::humans::needs::COMPANY_WEARS_OFF_H)
    );
    let outings = table("outings");
    let out = |row: &str| outings.get(row, "everybody").unwrap();
    let hours_out = out("sport, exercise and recreation") + out("other leisure, including travel");
    assert!((hours_out - mk_engine::humans::needs::OUTINGS_SATISFY_H).abs() < 1e-9);
    let effort = table("social_effort_by_layer");
    let get = |layer: &str, column: &str| effort.get(layer, column).unwrap();
    for (layer, closeness) in [
        ("closest", Closeness::CloseFriend),
        ("next", Closeness::Friend),
    ] {
        assert_eq!(
            closeness.social_effort(),
            get(layer, "effort_percent") / get(layer, "people")
        );
    }
    let rest = 100.0 - get("closest", "effort_percent") - get("next", "effort_percent");
    assert_eq!(Closeness::Acquaintance.social_effort(), rest / 135.0);
}

#[test]
fn households_arrive_close_and_everyone_else_as_strangers() {
    let life = island();
    assert_eq!(
        person(&life, "Gem-D").closeness_to("Gem-K"),
        Closeness::CloseFriend
    );
    let household = |id: &str| id.rsplit_once('-').unwrap().0.to_string();
    let mut lived_together = 0;
    for a in &life.townsfolk {
        for b in life.townsfolk.iter().filter(|b| *b != a) {
            let together = household(a) == household(b);
            lived_together += usize::from(together);
            let expected = if together {
                Closeness::CloseFriend
            } else {
                Closeness::Acquaintance
            };
            assert_eq!(person(&life, a).closeness_to(b), expected, "{a} {b}");
        }
    }
    assert!(lived_together > 0);
}

#[test]
fn an_hour_of_talk_is_an_hour_closer_for_both_and_survives_a_save() {
    let mut life = island();
    let hours = |life: &IslandLife| {
        (
            person(life, "Gem-D").time_together["Gem-K"],
            person(life, "Gem-K").time_together["Gem-D"],
        )
    };
    let before = hours(&life);
    let talked_minutes = |life: &IslandLife| -> usize {
        life.humans
            .conversation_log()
            .filter(|e| {
                e.lines
                    .iter()
                    .all(|l| l.speaker_name == "Gem-D" || l.speaker_name == "Gem-K")
            })
            .map(|e| e.lines.len() / 2)
            .sum()
    };
    // Long enough for them to be up and about.
    for _ in 0..24 * 60 {
        life.advance(STEP).unwrap();
        if talked_minutes(&life) >= 30 {
            break;
        }
    }
    let minutes = talked_minutes(&life);
    assert!(minutes >= 30, "they talked for {minutes} minutes");
    let after = hours(&life);
    assert!((after.0 - before.0 - minutes as f64 / 60.0).abs() < 1e-9);
    assert_eq!(after.0, after.1);

    let digest = life.state_digest();
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(hours(&restored), after);
    assert_eq!(restored.state_digest(), digest);
    life.humans.spend_time_together("Gem-D", "Gem-K", 1.0);
    assert_ne!(life.state_digest(), digest, "how close they are is state");
}

/// Who `chooser` talks to over `ticks`, when they reach out and `friend` and
/// a crowd of strangers are all beside them.
fn talks_with_friend(hours: f64, ticks: u64) -> u64 {
    let mut system = HumanSystem::new();
    let mut add = |id: String| {
        let mut h = HumanBeing::new(id, BiologicalSex::Female);
        h.economy_action.kind = ActionKind::Idle;
        system.registry.add_human_no_storage(h);
    };
    add("chooser".into());
    (0..12).for_each(|i| add(format!("stranger-{i}")));
    // Last of the crowd: beyond the few that are looked at in passing.
    add("friend".into());
    system
        .registry
        .get_human_mut("chooser")
        .unwrap()
        .economy_action
        .kind = ActionKind::SocialApproach;
    system.spend_time_together("chooser", "friend", hours);
    let rng = RngRegistry::new([3; 32]);
    (0..ticks)
        .filter(|&tick| {
            system.step_dialogue(&rng, tick);
            system
                .take_talking()
                .iter()
                .any(|(a, b)| a == "friend" || b == "friend")
        })
        .count() as u64
}

#[test]
fn people_talk_to_friends_far_more_than_to_strangers_but_not_only() {
    // All twelve strangers are within reach of somebody reaching out, so the
    // friend's share is their social effort over everybody's.
    for (hours, closeness) in [
        (CLOSE_FRIEND_H, Closeness::CloseFriend),
        (FRIEND_H, Closeness::Friend),
        (0.0, Closeness::Acquaintance),
    ] {
        let strangers = 12.0 * Closeness::Acquaintance.social_effort();
        let expected = closeness.social_effort() / (closeness.social_effort() + strangers);
        let share = talks_with_friend(hours, 2_000) as f64 / 2_000.0;
        assert!(
            (share - expected).abs() < 0.04,
            "{closeness:?}: {share} against {expected}"
        );
    }
}

#[test]
fn a_close_friend_is_mourned_and_a_passing_acquaintance_is_not() {
    let mut life = island();
    let people = strangers(&life);
    let (dying, friend, acquaintance) = (&people[0], &people[1], &people[2]);
    life.humans
        .spend_time_together(dying, friend, CLOSE_FRIEND_H);
    life.humans
        .spend_time_together(dying, acquaintance, FRIEND_H - 1.0);
    let mood = |life: &IslandLife, id: &str| person(life, id).emotion.mood_points();
    let before = (mood(&life, friend), mood(&life, acquaintance));
    // Older than anybody lives: dead of old age within the minute.
    life.humans
        .registry
        .get_human_mut(dying)
        .unwrap()
        .development
        .age_years = 200.0;
    life.advance(STEP).unwrap();
    assert_ne!(person(&life, dying).profile.status, HumanStatus::Alive);
    // As a sibling is, times how strongly this person feels things.
    let mourner = person(&life, friend);
    let intensity = mourner.profile.temperament_matrix.emotional_intensity;
    let grief = 0.3 * (0.75 + 0.5 * f64::from(intensity));
    let sorrow = mourner.emotion.stirred(Feeling::Sadness);
    assert!((sorrow - grief).abs() < 0.02, "{sorrow} against {grief}");
    assert!(mood(&life, friend) < before.0);
    assert!(mood(&life, acquaintance) > before.1 - 5.0);
}

#[test]
fn a_partner_who_was_also_a_close_friend_is_mourned_once() {
    let feels = |also_friends: bool| {
        let mut life = island();
        let people = strangers(&life);
        let (dying, partner) = (&people[0], &people[1]);
        for (a, b) in [(dying, partner), (partner, dying)] {
            life.humans.registry.get_human_mut(a).unwrap().pair_bond = Some(b.clone());
        }
        if also_friends {
            life.humans
                .spend_time_together(dying, partner, CLOSE_FRIEND_H);
        }
        let body = life.humans.registry.get_human_mut(dying).unwrap();
        body.development.age_years = 200.0;
        life.advance(STEP).unwrap();
        life.advance(STEP).unwrap();
        // Every loss shakes their trust, so a second one would add to it.
        person(&life, partner).social_systems.experiential_trust
    };
    let (alone, both) = (feels(false), feels(true));
    assert!(alone < -0.05, "{alone}");
    assert!((alone - both).abs() < 0.01, "{alone} {both}");
}

#[test]
fn talking_passes_on_the_nearest_place_the_other_has_not_heard_of() {
    let mut knows = KnownPlaces::default();
    knows
        .food
        .extend([(3, Some(1.0)), (5, Some(2.0)), (4, None), (9, Some(1.0))]);
    knows.water.extend([2, 8]);
    let mut hears = KnownPlaces::default();
    // Seen bare with their own eyes: what they are told does not undo it.
    hears.food.insert(3, None);
    knows.tell(&mut hears, |cell| cell);
    assert_eq!(
        hears.food.clone().into_iter().collect::<Vec<_>>(),
        [(3, None), (5, Some(2.0))]
    );
    assert_eq!(hears.water.clone().into_iter().collect::<Vec<_>>(), [2]);
    knows.tell(&mut hears, |cell| cell);
    assert!(hears.food.contains_key(&9) && !hears.food.contains_key(&4));
    let told_everything = hears.clone();
    knows.tell(&mut hears, |cell| cell);
    assert_eq!(hears, told_everything);
}

#[test]
fn somebody_told_of_food_in_conversation_knows_it() {
    let mut life = island();
    // A place neither can see from where they talk.
    let far = 0;
    let teller = |life: &mut IslandLife| {
        let known = life.known_places.0.entry("Gem-D".to_string()).or_default();
        known.food.insert(far, Some(1.0));
    };
    teller(&mut life);
    let mut heard = false;
    for _ in 0..24 * 60 {
        life.advance(STEP).unwrap();
        heard = life.known_places.0["Gem-K"].food.contains_key(&far);
        if heard {
            break;
        }
    }
    assert!(heard, "a day together and never told");
    assert!(person(&life, "Gem-D").time_together["Gem-K"] > CLOSE_FRIEND_H);
}
