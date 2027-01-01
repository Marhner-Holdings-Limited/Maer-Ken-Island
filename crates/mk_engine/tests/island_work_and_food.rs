//! People choose whether to work, are paid only for the time they worked, and
//! live on food they really ate (owner, 2026-12-24): whoever cannot get any
//! starves, and feels it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::HumanStatus;
use mk_engine::humans::dying::Cause;
use mk_engine::humans::thought::generate_thought;
use mk_engine::humans::{ActionKind, HumanBeing};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::town::is_on_the_estate;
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

/// Hours on the books, not yet paid, of everyone employed.
fn hours(life: &IslandLife) -> BTreeMap<String, f64> {
    let money = life.money.as_ref().expect("the island has money");
    let mut hours = BTreeMap::new();
    for staff in money.enterprises.iter().flat_map(|e| &e.staff) {
        *hours.entry(staff.person.clone()).or_insert(0.0) += staff.hours_unpaid;
    }
    hours
}

/// Take away everything that can be eaten outside the estate's pantry, now
/// and for good.
fn strip_the_island_of_food(life: &mut IslandLife) {
    let edible = life.ecology.edible.as_mut().expect("the edible layer");
    edible.kgc_m2.fill(0.0);
    edible.share.fill(0.0);
}

/// Somebody grown from the town, nearly at the end of their body's stores.
fn half_starved(life: &mut IslandLife, energy_reserve: f64) -> String {
    let id = life
        .townsfolk
        .iter()
        .find(|id| {
            life.humans
                .registry
                .get_human(id)
                .is_some_and(|h| h.development.age_years >= 18.0)
        })
        .expect("a grown townsperson")
        .clone();
    let human = life.humans.registry.get_human_mut(&id).unwrap();
    human.needs.glucose = 0.2;
    human.needs.hunger = 0.8;
    human.needs.energy_reserve = energy_reserve;
    id
}

#[test]
fn staff_choose_to_work_and_earn_only_for_the_minutes_they_worked() {
    let mut life = island();
    let town = life.town_cell.expect("a town");
    let estate: BTreeSet<String> = life
        .money
        .iter()
        .flat_map(|m| &m.enterprises)
        .filter(|e| is_on_the_estate(&e.name))
        .flat_map(|e| e.staff.iter().map(|s| s.person.clone()))
        .collect();
    let farm = life.farm_cell().expect("a farm");
    // The estate's staff work there, and the others in the town.
    let at_work = |id: &str, h: &HumanBeing| {
        let place = if estate.contains(id) { farm } else { town };
        (h.position.row, h.position.col) == (place.0 as i32, place.1 as i32)
    };
    let staff: Vec<String> = hours(&life)
        .into_keys()
        .filter(|id| !estate.contains(id))
        .chain(estate.iter().cloned())
        .collect();
    assert!(!staff.is_empty());
    // One of them starts the day two cells out of town.
    let away_from_home = life.humans.registry.get_human_mut(&staff[0]).unwrap();
    away_from_home.position.row += 2;
    let (mut chose_work, mut idle_at_work, mut walked_in) = (0, 0, 0);
    let mut before = hours(&life);
    for _ in 0..DAY / STEP {
        let away: Vec<&String> = staff
            .iter()
            .filter(|id| {
                let h = life.humans.registry.get_human(id).unwrap();
                !at_work(id, h)
            })
            .collect();
        life.advance(STEP).expect("a minute passes");
        let after = hours(&life);
        for id in &staff {
            let h = life.humans.registry.get_human(id).unwrap();
            let at_their_work = at_work(id, h);
            let working = h.economy_action.kind == ActionKind::Work && !h.circadian.asleep;
            let earned = after[id] - before[id];
            chose_work += usize::from(working);
            walked_in += usize::from(working && at_their_work && away.contains(&id));
            assert!(
                earned <= STEP as f64 / 3_600.0 + 1e-9,
                "{id} earned {earned} h in a minute"
            );
            if !at_their_work || h.circadian.asleep {
                assert_eq!(earned, 0.0, "{id} was paid while away or asleep");
            }
            if at_their_work
                && matches!(
                    h.economy_action.kind,
                    ActionKind::Idle
                        | ActionKind::Rest
                        | ActionKind::SocialApproach
                        | ActionKind::Explore
                )
            {
                idle_at_work += 1;
                assert_eq!(earned, 0.0, "{id} was paid for being at work");
            }
        }
        before = after;
    }
    assert!(chose_work > 0, "nobody chose to work");
    assert!(idle_at_work > 0, "nobody was at work without working");
    assert!(walked_in > 0, "nobody walked in to work");
    assert!(before.values().sum::<f64>() > 1.0, "{before:?}");
}

#[test]
fn nobody_without_a_job_ever_chooses_work() {
    let mut life = island();
    let staff = hours(&life);
    for _ in 0..12 * 60 {
        life.advance(STEP).expect("a minute passes");
        for h in life.humans.registry.iter() {
            assert!(
                staff.contains_key(h.agent_id()) || h.economy_action.kind != ActionKind::Work,
                "{} works at no job",
                h.agent_id()
            );
        }
    }
}

#[test]
fn whoever_finds_nothing_to_eat_starves_however_green_the_land() {
    let mut life = island();
    strip_the_island_of_food(&mut life);
    let id = half_starved(&mut life, 0.02);
    for _ in 0..4 * DAY / STEP {
        life.advance(STEP).expect("a minute passes");
        let h = life.humans.registry.get_human(&id).unwrap();
        if h.profile.status != HumanStatus::Alive {
            assert_eq!(h.death_reason.as_deref(), Some("starvation"));
            return;
        }
        assert!(h.needs.energy_reserve <= 0.02, "fed by nothing");
    }
    panic!("lived four days on an empty island with two hundredths of their stores");
}

#[test]
fn the_same_person_recovers_by_going_out_for_food() {
    let mut life = island();
    let id = half_starved(&mut life, 0.05);
    let mut fed = false;
    let mut was_out = false;
    for _ in 0..2 * DAY / STEP {
        let reserve = life
            .humans
            .registry
            .get_human(&id)
            .unwrap()
            .needs
            .energy_reserve;
        let out = life.foraging.contains_key(&id);
        let walking_there = life
            .foraging
            .get(&id)
            .is_some_and(|t| t.worked_s + 60.0 < t.out_s);
        life.advance(STEP).expect("a minute passes");
        let h = life.humans.registry.get_human(&id).unwrap();
        assert_eq!(h.profile.status, HumanStatus::Alive, "{:?}", h.death_reason);
        was_out |= out;
        if h.needs.energy_reserve > reserve + 1e-6 {
            // They eat what they pick, so not before they reach the food.
            assert!(out && !walking_there, "fed before reaching any food");
            fed = true;
        }
    }
    assert!(was_out && fed, "out {was_out}, fed {fed}");
    let h = life.humans.registry.get_human(&id).unwrap();
    assert!(h.needs.energy_reserve > 0.5, "{}", h.needs.energy_reserve);
}

#[test]
fn someone_starving_feels_it_and_drops_everything_to_live() {
    let mut well = island();
    let mut failing = island();
    let id = half_starved(&mut well, 1.0);
    assert_eq!(id, half_starved(&mut failing, 0.1));
    let human = |life: &IslandLife| life.humans.registry.get_human(&id).unwrap().clone();
    assert!(human(&well).dying().is_none());
    for life in [&mut well, &mut failing] {
        life.advance(STEP).expect("a minute passes");
    }
    let (calm, afraid) = (human(&well), human(&failing));
    let dying = afraid.dying().expect("they feel it");
    assert_eq!(dying.cause, Cause::Starvation);
    assert!(afraid.sensory.overall_pain_level >= dying.nearness);
    assert!(afraid.emotion.current.fear > calm.emotion.current.fear + 0.5);
    assert!(afraid.strength() < 1.0);
    assert!(generate_thought(&afraid).contains("starving to death"));

    // Awake, they do nothing but look for food until they have eaten.
    let mut looked = 0;
    for _ in 0..DAY / STEP {
        failing.advance(STEP).expect("a minute passes");
        let h = human(&failing);
        if h.dying().is_none() {
            break;
        }
        if !h.circadian.asleep && !failing.water_trips.contains_key(&id) {
            assert!(
                matches!(
                    h.economy_action.kind,
                    ActionKind::SeekFood | ActionKind::Rest
                ),
                "starving, chose {:?}",
                h.economy_action.kind
            );
            looked += 1;
        }
    }
    assert!(looked > 0);
    let h = human(&failing);
    assert!(h.dying().is_none(), "{:?}", h.dying());
    // Safe again, they are still shaken, and calm down over the days after.
    let shaken = h.emotion.current.fear;
    assert!(shaken > calm.emotion.current.fear);
    failing.advance(2 * DAY).expect("two days pass");
    assert!(human(&failing).emotion.current.fear < shaken);
}

#[test]
fn a_restored_island_works_and_eats_exactly_as_the_one_that_ran_on() {
    let mut straight = island();
    let mut halted = island();
    for _ in 0..8 * 60 {
        straight.advance(STEP).unwrap();
        halted.advance(STEP).unwrap();
    }
    let mut halted = IslandLife::restore(canon(), halted.snapshot()).expect("restores");
    for _ in 0..8 * 60 {
        straight.advance(STEP).unwrap();
        halted.advance(STEP).unwrap();
    }
    assert_eq!(straight.state_digest(), halted.state_digest());
}
