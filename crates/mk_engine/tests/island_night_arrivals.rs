//! People who come ashore after dark, alone and knowing nothing of the
//! island, can still live off the land (R6, D86): in the dark they make out
//! only the ground they stand on.

use std::path::PathBuf;
use std::sync::Arc;

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::life::IslandLife;
use mk_engine::regional::materials::{cells_around, water_available_kg};
use mk_island::{DomainLevel, IslandProfile, IslandScenario};

const STEP: u64 = 60;
const DAYS: u64 = 14;

type Cell = (usize, usize);

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn island() -> IslandLife {
    let canon =
        Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("the canon loads"));
    let mut scenario =
        IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
    scenario.profile = IslandProfile::test_small();
    scenario.seed = [0; 32];
    scenario.seed[0] = 16;
    scenario.canon_path = repo("fixtures/island/canon.json");
    scenario.spin_up_years = 0;
    scenario.estate_patch.tree_cap = 50;
    IslandLife::bootstrap(scenario, canon).expect("the test island bootstraps")
}

fn apart(a: Cell, b: Cell) -> usize {
    a.0.abs_diff(b.0).max(a.1.abs_diff(b.1))
}

/// Eight wild places with something growing and water within two cells, well
/// away from the estate, the town and each other.
fn landings(life: &IslandLife) -> Vec<Cell> {
    let medium = DomainLevel::Medium;
    let (rows, cols) = (life.domain.rows(medium), life.domain.cols(medium));
    let area = life.domain.cell_area_m2(medium);
    let mut taken = vec![life.placed.location];
    taken.extend(life.town_cell);
    let settled = taken.len();
    for cell in (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c))) {
        let lives = *life.physical.geophysics.land_mask.get(cell.0, cell.1)
            && life.ecology.edible_kgc_m2(cell) > 0.0
            && cells_around(cell, 2, rows, cols)
                .iter()
                .any(|&c| water_available_kg(&life.physical.hydrology, c, area) > 10.0);
        if lives && taken.iter().all(|t| apart(*t, cell) > 6) {
            taken.push(cell);
        }
        if taken.len() == settled + 8 {
            break;
        }
    }
    taken.split_off(settled)
}

#[test]
fn people_who_arrive_after_dark_live_off_the_land() {
    let mut life = island();
    let spots = landings(&life);
    assert_eq!(spots.len(), 8, "{spots:?}");
    while !life.is_dark_at(spots[0]) {
        life.advance(STEP).expect("the day passes");
    }
    let people: Vec<(String, Cell)> = spots
        .iter()
        .enumerate()
        .map(|(i, spot)| {
            let id = life
                .create_human(IslandCreateHuman {
                    name: format!("Castaway{i}"),
                    biological_sex: if i % 2 == 0 {
                        BiologicalSex::Male
                    } else {
                        BiologicalSex::Female
                    },
                    birth_timestamp: "2001-03-04T05:06:07Z".into(),
                    age_years: 30.0,
                    height_cm: 172.0,
                    build: "average".into(),
                    hair_color: "black".into(),
                    eye_color: "brown".into(),
                    skin_tone: "olive".into(),
                    location: CreateLocation::IslandCell {
                        row: spot.0,
                        col: spot.1,
                    },
                    birthplace_here: true,
                    birth_latitude: 0.0,
                    birth_longitude: 0.0,
                })
                .expect("somebody comes ashore")
                .agent_id;
            (id, *spot)
        })
        .collect();

    let day_s = life.canon.rotation_period_s.round() as u64;
    let mut dark_minutes = 0_u64;
    let mut trips_in_the_dark = 0_u64;
    for _ in 0..DAYS * day_s / STEP {
        life.advance(STEP).expect("a minute passes");
        for (id, _) in &people {
            let Some(h) = life.humans.registry.get_human(id) else {
                continue;
            };
            if life.is_dark_at((h.position.row as usize, h.position.col as usize)) {
                dark_minutes += 1;
                trips_in_the_dark += u64::from(life.foraging.contains_key(id));
            }
        }
    }
    println!("dark {dark_minutes} person-minutes, {trips_in_the_dark} of them after food");
    assert!(dark_minutes > 0 && trips_in_the_dark > 0);
    let mut lost = Vec::new();
    for (id, spot) in &people {
        let h = life.humans.registry.get_human(id);
        let alive = h.is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive));
        println!(
            "{id} from {spot:?}: alive {alive}, energy {:.2}, thirst {:.2}, knows {} places",
            h.map_or(0.0, |h| h.needs.energy_reserve),
            h.map_or(1.0, |h| h.needs.thirst),
            life.known_places.0.get(id).map_or(0, |k| k.food.len()),
        );
        if !alive || h.is_some_and(|h| h.needs.energy_reserve < 0.5) {
            lost.push(id);
        }
    }
    assert!(lost.is_empty(), "dead or starving: {lost:?}");
}
