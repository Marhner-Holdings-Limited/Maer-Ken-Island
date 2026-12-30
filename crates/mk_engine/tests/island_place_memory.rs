//! People look for food among the places they have seen for themselves (R6,
//! D47) or been told of (D49), and not always where it still is.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::materials::cells_around;
use mk_island::{DomainLevel, IslandProfile, IslandScenario};

const STEP: u64 = 60;
const DAY: u64 = 86_400;

type Cell = (usize, usize);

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

fn grid(life: &IslandLife) -> (usize, usize) {
    (
        life.domain.rows(DomainLevel::Medium),
        life.domain.cols(DomainLevel::Medium),
    )
}

fn index(life: &IslandLife, cell: Cell) -> usize {
    cell.0 * grid(life).1 + cell.1
}

/// Nothing grows to eat on `cell` from now on.
fn strip(life: &mut IslandLife, cell: Cell) {
    let i = index(life, cell);
    let edible = life.ecology.edible.as_mut().expect("the edible layer");
    edible.kgc_m2[i] = 0.0;
    edible.share[i] = 0.0;
}

/// A hungry grown townsperson, and the town's cell where they stand.
fn hungry_townsperson(life: &mut IslandLife) -> (String, Cell) {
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
    let needs = &mut life.humans.registry.get_human_mut(&id).unwrap().needs;
    needs.glucose = 0.2;
    needs.hunger = 0.8;
    needs.energy_reserve = 0.5;
    (id, life.town_cell.expect("the island has a town"))
}

fn knows(life: &IslandLife, id: &str, cell: Cell) -> bool {
    let i = index(life, cell);
    life.known_places
        .0
        .get(id)
        .is_some_and(|k| k.food.get(&i).copied().flatten().is_some())
}

/// Bare ground for two cells around the town, and a cell of the ring outside
/// it with food: out of sight, and within a day's walk there and back.
fn bare_town(life: &mut IslandLife, town: Cell) -> Cell {
    let (rows, cols) = grid(life);
    let near = cells_around(town, 2, rows, cols);
    for cell in &near {
        strip(life, *cell);
    }
    cells_around(town, 3, rows, cols)
        .into_iter()
        .find(|c| !near.contains(c) && life.ecology.edible_kgc_m2(*c) > 0.0)
        .expect("food outside the bare ground")
}

/// The first trip to gather food `id` makes in two days.
fn first_trip(life: &mut IslandLife, id: &str) -> Option<Cell> {
    for _ in 0..2 * DAY / STEP {
        life.advance(STEP).expect("a minute passes");
        if let Some(trip) = life.foraging.get(id).filter(|t| !t.buying && t.kgc > 0.0) {
            return Some(trip.cell);
        }
    }
    None
}

#[test]
fn nobody_sets_out_for_food_they_have_never_seen() {
    let mut life = island();
    let (id, town) = hungry_townsperson(&mut life);
    bare_town(&mut life, town);
    let (rows, cols) = grid(&life);
    let mut visited: BTreeSet<Cell> = BTreeSet::new();
    for _ in 0..2 * DAY / STEP {
        visited.extend(
            life.humans
                .registry
                .iter()
                .map(|h| (h.position.row as usize, h.position.col as usize)),
        );
        let before = life.foraging.contains_key(&id);
        life.advance(STEP).expect("a minute passes");
        if let Some(trip) = life.foraging.get(&id).filter(|t| !t.buying && t.kgc > 0.0) {
            let (cell, new) = (trip.cell, !before);
            assert!(!new || knows(&life, &id, cell), "set out for {cell:?}");
            // It is out of sight of the town, so they, or somebody who told
            // them (D49), had to go and look before they could find it.
            let seen_from = cells_around(cell, 2, rows, cols);
            assert!(!seen_from.contains(&town));
            assert!(
                seen_from.iter().any(|c| visited.contains(c)),
                "nobody has been near {cell:?}"
            );
            return;
        }
    }
    panic!("never found any food by looking");
}

#[test]
fn somebody_who_remembers_food_goes_straight_to_it() {
    let mut life = island();
    let (id, town) = hungry_townsperson(&mut life);
    let far = bare_town(&mut life, town);
    let i = index(&life, far);
    life.known_places
        .0
        .entry(id.clone())
        .or_default()
        .food
        .insert(i, Some(1.0));
    assert_eq!(first_trip(&mut life, &id), Some(far));
}

#[test]
fn a_remembered_patch_that_has_gone_is_found_bare_and_not_gone_back_to() {
    let mut life = island();
    let (id, town) = hungry_townsperson(&mut life);
    let far = bare_town(&mut life, town);
    let i = index(&life, far);
    life.known_places
        .0
        .entry(id.clone())
        .or_default()
        .food
        .insert(i, Some(1.0));
    // Somebody else has had it all since.
    strip(&mut life, far);
    let short = life.shortfalls.food;
    assert_eq!(first_trip(&mut life, &id), Some(far));
    for _ in 0..DAY / STEP {
        life.advance(STEP).expect("a minute passes");
        if !knows(&life, &id, far) {
            let at = life.humans.registry.get_human(&id).unwrap().position;
            assert_eq!((at.row as usize, at.col as usize), far, "they walked there");
            assert!(life.shortfalls.food > short);
            assert!(life.foraging.get(&id).is_none_or(|t| t.cell != far));
            return;
        }
    }
    panic!("never found out that the patch was bare");
}

#[test]
fn a_full_patch_next_door_beats_a_picked_over_one_underfoot() {
    let mut life = island();
    // They see the ground around them only by day, and the island starts at
    // night.
    let town = life.town_cell.expect("the island has a town");
    while life.is_dark_at(town) {
        life.advance(STEP).expect("a minute passes");
    }
    let (id, town) = hungry_townsperson(&mut life);
    let i = index(&life, town);
    let edible = life.ecology.edible.as_mut().unwrap();
    assert!(edible.kgc_m2[i] > 0.0, "the town's cell grows food");
    edible.kgc_m2[i] *= 0.01;
    // Whatever they set out for while it was full, they choose again.
    life.foraging.remove(&id);
    let went = first_trip(&mut life, &id).expect("a trip for food");
    assert_ne!(went, town, "stayed to pick over a hundredth of a crop");
}

#[test]
fn what_people_know_is_their_own_and_survives_a_save() {
    let mut life = island();
    for _ in 0..DAY / STEP {
        life.advance(STEP).expect("a minute passes");
    }
    assert!(life.known_places.0.len() > 1);
    let (id, town) = hungry_townsperson(&mut life);
    let far = bare_town(&mut life, town);
    let i = index(&life, far);
    for known in life.known_places.0.values_mut() {
        known.food.remove(&i);
    }
    life.known_places
        .0
        .get_mut(&id)
        .unwrap()
        .food
        .insert(i, Some(1.0));
    let mut restored = IslandLife::restore(canon(), life.snapshot()).expect("restores");
    assert_eq!(restored.known_places, life.known_places);
    let knowing = restored
        .known_places
        .0
        .values()
        .filter(|k| k.food.contains_key(&i))
        .count();
    assert_eq!(knowing, 1, "only the one who saw it");
    for _ in 0..6 * 60 {
        life.advance(STEP).unwrap();
        restored.advance(STEP).unwrap();
    }
    assert_eq!(restored.state_digest(), life.state_digest());
}
