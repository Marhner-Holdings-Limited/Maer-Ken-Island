//! Boats and people on the open water (D83): nobody walks on the sea,
//! whoever leaves a boat swims, tires and cools, and a boat stays only
//! where something holds it.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::HumanStatus;
use mk_engine::regional::actions::{
    NativeTimedActionCommand, TimedActionError, TimedActionRequest, Vessel, VESSEL_CAPACITY_KG,
    VESSEL_WOOD_KG,
};
use mk_engine::regional::at_sea::{Mooring, WaterModel};
use mk_engine::regional::commands::{CommandError, IslandCommand};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_island::{IslandProfile, IslandScenario};

const STEP: u64 = 60;
const WHO: &str = "Gem-D";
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
            scenario.spin_up_years = 0;
            scenario.estate_patch.tree_cap = 50;
            IslandLife::bootstrap(scenario, canon()).unwrap().snapshot()
        })
        .clone();
    IslandLife::restore(canon(), snapshot).unwrap()
}

fn is_land(life: &IslandLife, cell: Cell) -> bool {
    *life.physical.geophysics.land_mask.get(cell.0, cell.1)
}

/// Every sea cell, with its distance (cells) from the nearest land.
fn sea_cells(life: &IslandLife) -> Vec<(Cell, usize)> {
    let mask = &life.physical.geophysics.land_mask;
    let land: Vec<Cell> = (0..mask.nlat())
        .flat_map(|r| (0..mask.nlon()).map(move |c| (r, c)))
        .filter(|c| is_land(life, *c))
        .collect();
    (0..mask.nlat())
        .flat_map(|r| (0..mask.nlon()).map(move |c| (r, c)))
        .filter(|c| !is_land(life, *c))
        .map(|c| {
            let far = land
                .iter()
                .map(|l| l.0.abs_diff(c.0).max(l.1.abs_diff(c.1)))
                .min()
                .unwrap();
            (c, far)
        })
        .collect()
}

/// The sea cell `far` cells off the land whose floor is shallowest.
fn sea(life: &IslandLife, far: usize) -> Cell {
    sea_cells(life)
        .into_iter()
        .filter(|(_, d)| *d == far)
        .min_by(|a, b| life.sea_depth_m(a.0).total_cmp(&life.sea_depth_m(b.0)))
        .expect("sea that far out")
        .0
}

fn land_beside(life: &IslandLife, sea: Cell) -> Cell {
    let mask = &life.physical.geophysics.land_mask;
    (0..mask.nlat())
        .flat_map(|r| (0..mask.nlon()).map(move |c| (r, c)))
        .filter(|c| is_land(life, *c))
        .find(|c| c.0.abs_diff(sea.0) <= 1 && c.1.abs_diff(sea.1) <= 1)
        .expect("land beside it")
}

/// Put a boat at `cell`, held as `mooring` says, with `aboard` in it.
fn boat(life: &mut IslandLife, cell: Cell, mooring: Mooring, aboard: &[&str]) -> u64 {
    let id = life.actions.next_vessel_id + 1;
    life.actions.next_vessel_id = id;
    life.actions.vessels.insert(
        id,
        Vessel {
            id,
            structure_id: 1,
            owner_id: WHO.to_string(),
            position: cell,
            wood_kg: VESSEL_WOOD_KG,
            capacity_kg: VESSEL_CAPACITY_KG,
            operator: None,
            at_m: None,
            mooring,
            aboard: aboard.iter().map(|s| s.to_string()).collect(),
            swamped: false,
        },
    );
    for who in aboard {
        stand(life, who, cell);
    }
    id
}

fn stand(life: &mut IslandLife, who: &str, cell: Cell) {
    life.humans
        .registry
        .get_human_mut(who)
        .unwrap()
        .set_runtime_position(mk_engine::humans::GridPosition::new(
            cell.0 as i32,
            cell.1 as i32,
        ));
    life.positions.0.remove(who);
}

fn stands(life: &IslandLife, who: &str) -> Cell {
    let p = life.humans.registry.get_human(who).unwrap().position;
    (p.row as usize, p.col as usize)
}

fn alive(life: &IslandLife, who: &str) -> bool {
    matches!(
        life.humans.registry.get_human(who).unwrap().profile.status,
        HumanStatus::Alive
    )
}

fn order(life: &mut IslandLife, request: TimedActionRequest) -> Result<(), CommandError> {
    life.apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
        inhabitant_id: WHO.to_string(),
        request,
    }))
    .map(|_| ())
}

fn swim_to(cell: Cell) -> TimedActionRequest {
    TimedActionRequest::Swim {
        dest_row: cell.0,
        dest_col: cell.1,
    }
}

fn moved_m(life: &IslandLife, vid: u64, from: (f64, f64)) -> f64 {
    let at = life.boat_at_m(&life.actions.vessels[&vid]);
    (at.0 - from.0).hypot(at.1 - from.1)
}

#[test]
fn a_boat_nothing_holds_drifts_with_the_wind_and_water_and_a_held_one_does_not() {
    let mut life = island();
    let near = sea(&life, 1);
    let far = sea(&life, 4);
    let lost = boat(&mut life, far, Mooring::Adrift, &[]);
    let anchored = boat(&mut life, near, Mooring::Anchored, &[]);
    let tied = boat(&mut life, near, Mooring::Tied, &[]);
    let start = life.boat_at_m(&life.actions.vessels[&lost]);
    let moored = life.boat_at_m(&life.actions.vessels[&anchored]);
    let set = life.set_at_m_s(
        start,
        WaterModel::from_reference(
            mk_engine::regional::labour::LabourTable::load_default()
                .unwrap()
                .library(),
        )
        .unwrap()
        .boat_leeway,
    );
    for _ in 0..10 {
        life.advance(STEP).unwrap();
    }
    let gone = moved_m(&life, lost, start);
    let expected = set.0.hypot(set.1) * 600.0;
    println!(
        "depth {} set {set:?} gone {gone} expected {expected} sea {} C",
        life.sea_depth_m(far),
        life.sea_temperature_c(far)
    );
    assert!(gone > 0.0);
    assert!(
        (gone - expected).abs() < 0.05 * expected,
        "{gone} {expected}"
    );
    assert_eq!(moved_m(&life, anchored, moored), 0.0);
    assert_eq!(moved_m(&life, tied, moored), 0.0);
}

#[test]
fn whoever_hops_out_is_swimming_and_gets_colder_and_may_make_the_shore() {
    let mut life = island();
    let out = sea(&life, 1);
    let shore = land_beside(&life, out);
    let vid = boat(&mut life, out, Mooring::Anchored, &[WHO]);
    life.advance(STEP).unwrap();
    assert_eq!(stands(&life, WHO), out, "nobody walks off over the sea");
    order(&mut life, swim_to(shore)).unwrap();
    assert!(life.actions.in_the_sea.contains_key(WHO));
    assert!(!life.actions.vessels[&vid].aboard.contains(WHO));
    let before = life.actions.in_the_sea[WHO];
    life.advance(STEP).unwrap();
    let after = life.actions.in_the_sea[WHO];
    let pace = (after.x_m - before.x_m).hypot(after.y_m - before.y_m) / STEP as f64;
    assert!((0.05..1.5).contains(&pace), "{pace} m/s");
    let mut minutes = 1;
    while life.actions.in_the_sea.contains_key(WHO) && minutes < 600 {
        life.advance(STEP).unwrap();
        minutes += 1;
    }
    println!(
        "sea {} C, {minutes} min, alive {}",
        life.sea_temperature_c(out),
        alive(&life, WHO)
    );
    // The boat is where it was anchored, with nobody in it.
    assert!(life.actions.vessels[&vid].aboard.is_empty());
    assert_eq!(life.actions.vessels[&vid].position, out);
    assert!(is_land(&life, stands(&life, WHO)) || !alive(&life, WHO));
    assert!(!life.actions.has_active(WHO));
}

#[test]
fn far_from_land_a_swimmer_drowns_in_the_time_the_cold_or_tiredness_allows() {
    let mut life = island();
    let out = sea(&life, 5);
    stand(&mut life, WHO, out);
    let water = WaterModel::from_reference(
        mk_engine::regional::labour::LabourTable::load_default()
            .unwrap()
            .library(),
    )
    .unwrap();
    let sea_c = life.sea_temperature_c(out);
    let mut minutes = 0;
    while alive(&life, WHO) {
        life.advance(STEP).unwrap();
        minutes += 1;
        assert!(minutes < 3 * 24 * 60, "nobody swims for days");
        if alive(&life, WHO) {
            assert!(!is_land(&life, stands(&life, WHO)));
        }
    }
    let h = life.humans.registry.get_human(WHO).unwrap();
    println!(
        "sea {sea_c} C, drowned after {minutes} min at {} C, fatigue {}",
        h.body.body_temperature_c, h.needs.fatigue
    );
    assert_eq!(h.death_reason.as_deref(), Some("drowned"));
    let cold_min = (1..=minutes)
        .find(|m| water.cooled_c(0.0, *m as f64 * 60.0, sea_c) >= water.fails_at_c)
        .unwrap_or(minutes);
    assert!(minutes <= cold_min + 10, "{minutes} {cold_min}");
    // The books still close over a body lost at sea.
    for _ in 0..400 {
        life.advance(STEP).unwrap();
    }
}

#[test]
fn the_cold_stops_a_swimmer_as_it_stopped_those_who_were_timed() {
    let water = WaterModel::from_reference(
        mk_engine::regional::labour::LabourTable::load_default()
            .unwrap()
            .library(),
    )
    .unwrap();
    // Ducharme & Lounsbury 2007: 47 minutes in water of 10-14 degrees.
    let last = |sea_c: f64| {
        (1..100_000)
            .find(|m| water.cooled_c(0.0, *m as f64 * 60.0, sea_c) >= water.fails_at_c)
            .unwrap_or(usize::MAX)
    };
    assert_eq!(last(12.0), 47);
    assert!(last(5.0) < last(12.0) && last(12.0) < last(18.0));
    // Tipton et al. 1999: all ten swimmers lasted 90 minutes at 25 degrees.
    assert_eq!(last(25.0), usize::MAX);
    assert!((water.swim_m_s - 0.408).abs() < 0.001);
}

#[test]
fn an_anchor_holds_where_the_rope_reaches_the_bottom_and_can_be_raised_again() {
    let mut life = island();
    let shallow = sea(&life, 1);
    let deep = sea_cells(&life)
        .into_iter()
        .max_by(|a, b| life.sea_depth_m(a.0).total_cmp(&life.sea_depth_m(b.0)))
        .unwrap()
        .0;
    println!(
        "shallow {} m, deep {} m",
        life.sea_depth_m(shallow),
        life.sea_depth_m(deep)
    );
    let vid = boat(&mut life, shallow, Mooring::Adrift, &[WHO]);
    order(&mut life, TimedActionRequest::DropAnchor { vessel_id: vid }).unwrap();
    while life.actions.has_active(WHO) {
        life.advance(STEP).unwrap();
    }
    assert_eq!(life.actions.vessels[&vid].mooring, Mooring::Anchored);
    let at = life.boat_at_m(&life.actions.vessels[&vid]);
    for _ in 0..20 {
        life.advance(STEP).unwrap();
    }
    assert_eq!(moved_m(&life, vid, at), 0.0);
    order(
        &mut life,
        TimedActionRequest::RaiseAnchor { vessel_id: vid },
    )
    .unwrap();
    while life.actions.has_active(WHO) {
        life.advance(STEP).unwrap();
    }
    life.advance(STEP).unwrap();
    assert!(moved_m(&life, vid, at) > 0.0);

    let mut life = island();
    let vid = boat(&mut life, deep, Mooring::Adrift, &[WHO]);
    assert!(matches!(
        order(&mut life, TimedActionRequest::DropAnchor { vessel_id: vid }),
        Err(CommandError::TimedAction(
            TimedActionError::WaterTooDeep { .. }
        ))
    ));
}

#[test]
fn a_boat_out_on_the_water_has_to_be_swum_to() {
    let mut life = island();
    let out = sea(&life, 1);
    let shore = land_beside(&life, out);
    let vid = boat(&mut life, out, Mooring::Anchored, &[]);
    stand(&mut life, WHO, shore);
    let board = TimedActionRequest::TravelSea {
        vessel_id: vid,
        dest_row: out.0,
        dest_col: out.1,
    };
    assert!(matches!(
        order(&mut life, board),
        Err(CommandError::TimedAction(
            TimedActionError::VesselOutOfReach(_)
        ))
    ));
    order(
        &mut life,
        TimedActionRequest::SwimToVessel { vessel_id: vid },
    )
    .unwrap();
    let mut minutes = 0;
    while life.actions.has_active(WHO) && minutes < 600 {
        life.advance(STEP).unwrap();
        minutes += 1;
    }
    println!("swam out in {minutes} min, alive {}", alive(&life, WHO));
    assert!(minutes > 5);
    assert!(life.actions.vessels[&vid].aboard.contains(WHO) || !alive(&life, WHO));
}

#[test]
fn the_hungry_and_thirsty_row_home_and_tie_up_there() {
    let mut life = island();
    let out = sea(&life, 3);
    let vid = boat(&mut life, out, Mooring::Adrift, &[WHO]);
    life.humans
        .registry
        .get_human_mut(WHO)
        .unwrap()
        .needs
        .thirst = 0.8;
    let mut minutes = 0;
    while life.actions.vessels[&vid].aboard.contains(WHO) && minutes < 3_000 {
        assert!(!is_land(&life, stands(&life, WHO)), "still in the boat");
        life.advance(STEP).unwrap();
        minutes += 1;
    }
    println!("home in {minutes} min");
    assert!(alive(&life, WHO) && is_land(&life, stands(&life, WHO)));
    assert!(
        minutes > 30,
        "three cells of rowing take real time: {minutes}"
    );
    assert_eq!(life.actions.vessels[&vid].mooring, Mooring::Tied);
}

#[test]
fn a_swim_and_a_drift_carry_on_the_same_from_a_save() {
    let mut life = island();
    let out = sea(&life, 4);
    boat(&mut life, out, Mooring::Adrift, &[]);
    let near = sea(&life, 1);
    boat(&mut life, near, Mooring::Anchored, &[WHO]);
    let shore = land_beside(&life, near);
    order(&mut life, swim_to(shore)).unwrap();
    for _ in 0..10 {
        life.advance(STEP).unwrap();
    }
    let json = serde_json::to_string(&life.snapshot()).unwrap();
    let mut again = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(life.state_digest(), again.state_digest());
    for _ in 0..60 {
        life.advance(STEP).unwrap();
        again.advance(STEP).unwrap();
    }
    assert_eq!(life.state_digest(), again.state_digest());
}

#[test]
fn someone_in_a_boat_in_an_old_save_is_still_in_it() {
    let mut life = island();
    let out = sea(&life, 1);
    let vid = boat(&mut life, out, Mooring::Tied, &[]);
    stand(&mut life, WHO, out);
    let mut json = serde_json::to_value(life.snapshot()).unwrap();
    let vessel = &mut json["actions"]["vessels"][vid.to_string()];
    for new in ["at_m", "mooring", "aboard"] {
        vessel.as_object_mut().unwrap().remove(new);
    }
    let mut life = IslandLife::restore(canon(), serde_json::from_value(json).unwrap()).unwrap();
    life.advance(STEP).unwrap();
    assert!(life.actions.vessels[&vid].aboard.contains(WHO));
    assert!(life.actions.in_the_sea.is_empty());
    assert_eq!(stands(&life, WHO), out);
}

fn water() -> WaterModel {
    WaterModel::from_reference(
        mk_engine::regional::labour::LabourTable::load_default()
            .unwrap()
            .library(),
    )
    .unwrap()
}

/// Set the wind over the whole island (m/s, towards the east and north).
fn blow(life: &mut IslandLife, east: f64, north: f64) {
    let wind = &mut life.physical.weather.wind;
    for r in 0..wind.nlat() {
        for c in 0..wind.nlon() {
            let here = wind.get_mut(r, c);
            here.u_east = east;
            here.v_north = north;
        }
    }
}

/// Advance in this wind until the boat goes over.
fn until_it_goes_over(life: &mut IslandLife, vid: u64, east: f64, north: f64) -> usize {
    for minute in 0..24 * 60 {
        if life.actions.vessels[&vid].swamped {
            return minute;
        }
        blow(life, east, north);
        life.advance(STEP).unwrap();
    }
    panic!("a gale never turned it over");
}

#[test]
fn waves_grow_with_the_wind_and_the_open_water_and_fall_with_gravity() {
    let w = water();
    let g = 9.80665;
    // Worked by hand from the Coastal Engineering Manual's equations: wind
    // of 10 m/s over 20 km. CD 0.00145, u* 0.3808 m/s.
    let sea = w.waves(10.0, 20_000.0, g);
    assert!((sea.height_m - 0.710).abs() < 0.002, "{sea:?}");
    assert!((sea.period_s - 2.798).abs() < 0.02, "{sea:?}");
    assert!(w.waves(15.0, 20_000.0, g).height_m > sea.height_m);
    assert!(w.waves(10.0, 5_000.0, g).height_m < sea.height_m);
    assert_eq!(w.waves(0.0, 20_000.0, g).height_m, 0.0);
    assert_eq!(w.waves(10.0, 0.0, g).height_m, 0.0);
    // Heavier water makes lower waves of the same wind, once full grown.
    let open = |g: f64| w.waves(4.0, f64::INFINITY, g).height_m;
    assert!(open(2.0 * g) < open(g) && open(g).is_finite());

    // MGN 526's rule for a boat of 4.15 m.
    assert!((w.capsizing_sea_m - 0.631).abs() < 0.001);
    let calm = w.capsizes(w.waves(5.0, 5_000.0, g), 3_600.0);
    let gale = w.capsizes(w.waves(20.0, 50_000.0, g), 3_600.0);
    assert!(calm < 1e-9, "{calm}");
    assert!(gale > 0.99, "{gale}");
}

#[test]
fn a_gale_turns_the_boat_over_and_whoever_was_in_it_holds_on() {
    let mut life = island();
    let out = sea(&life, 5);
    let vid = boat(&mut life, out, Mooring::Adrift, &[WHO]);
    let minutes = until_it_goes_over(&mut life, vid, 18.0, 0.0);
    println!("over after {minutes} min");
    let vessel = life.actions.vessels[&vid].clone();
    assert!(vessel.aboard.is_empty() && vessel.operator.is_none());
    assert_eq!(life.actions.in_the_sea[WHO].holds, Some(vid));
    assert!(matches!(
        order(
            &mut life,
            TimedActionRequest::TravelSea {
                vessel_id: vid,
                dest_row: out.0,
                dest_col: out.1,
            },
        ),
        Err(CommandError::TimedAction(TimedActionError::NotAboard(_)))
    ));
    // They go where it goes, and last longer than a swimmer would.
    let water = water();
    let sea_c = life.sea_temperature_c(out);
    let swimmer_min = (1..100_000)
        .find(|m| water.cooled_c(0.0, *m as f64 * 60.0, sea_c) >= water.fails_at_c)
        .unwrap();
    let mut held = 0;
    while life.actions.in_the_sea.contains_key(WHO) && held < 10_000 {
        let s = life.actions.in_the_sea[WHO];
        if s.holds.is_none() {
            break;
        }
        blow(&mut life, 0.0, 0.0);
        life.advance(STEP).unwrap();
        held += 1;
        if let Some(s) = life.actions.in_the_sea.get(WHO) {
            if s.holds.is_some() {
                let hull = life.boat_at_m(&life.actions.vessels[&vid]);
                assert_eq!((s.x_m, s.y_m), hull);
            }
        }
    }
    println!(
        "held on {held} min, a swimmer lasts {swimmer_min}, alive {}",
        alive(&life, WHO)
    );
    assert!(held > swimmer_min, "{held} {swimmer_min}");
}

#[test]
fn a_boat_washed_ashore_is_tipped_out_and_can_be_used_again() {
    let mut life = island();
    let out = sea(&life, 1);
    let shore = land_beside(&life, out);
    let vid = boat(&mut life, out, Mooring::Adrift, &[]);
    life.actions.vessels.get_mut(&vid).unwrap().swamped = true;
    let toward = |a: usize, b: usize| (b as f64 - a as f64) * 15.0;
    for _ in 0..24 * 60 {
        if life.actions.vessels[&vid].mooring == Mooring::Aground {
            break;
        }
        assert!(life.actions.vessels[&vid].swamped);
        blow(&mut life, toward(out.1, shore.1), toward(out.0, shore.0));
        life.advance(STEP).unwrap();
    }
    assert_eq!(life.actions.vessels[&vid].mooring, Mooring::Aground);
    assert!(!life.actions.vessels[&vid].swamped);
}

#[test]
fn somebody_who_cannot_swim_goes_under_in_minutes() {
    let mut life = island();
    assert!(life.can_swim("Gem-D") && life.can_swim("Gem-K"));
    let others: Vec<String> = life
        .humans
        .registry
        .iter()
        .filter(|h| h.development.age_years >= 18.0)
        .map(|h| h.agent_id().to_string())
        .filter(|id| !id.starts_with("Gem-"))
        .collect();
    let unable: Vec<&String> = others.iter().filter(|id| !life.can_swim(id)).collect();
    println!("{} of {} cannot swim", unable.len(), others.len());
    assert!(!unable.is_empty() && unable.len() < others.len());
    let who = unable[0].clone();
    let out = sea(&life, 5);
    stand(&mut life, &who, out);
    assert!(matches!(
        life.apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
            inhabitant_id: who.clone(),
            request: swim_to((out.0, out.1 + 1)),
        })),
        Err(CommandError::TimedAction(TimedActionError::CannotSwim))
    ));
    for _ in 0..3 {
        life.advance(STEP).unwrap();
    }
    assert!(!alive(&life, &who));
    let h = life.humans.registry.get_human(&who).unwrap();
    assert_eq!(h.death_reason.as_deref(), Some("drowned"));
}

#[test]
fn a_rower_makes_for_the_shore_when_the_sea_gets_up() {
    let mut life = island();
    let out = sea(&life, 1);
    let vid = boat(&mut life, out, Mooring::Anchored, &[WHO]);
    blow(&mut life, 0.0, 0.0);
    life.advance(STEP).unwrap();
    assert!(!life.actions.has_active(WHO), "nothing drives them in");
    let at = life.boat_at_m(&life.actions.vessels[&vid]);
    // A wind that raises enough of a sea here, from whichever side is open.
    let (east, north) = [(14.0, 0.0), (-14.0, 0.0), (0.0, 14.0), (0.0, -14.0)]
        .into_iter()
        .max_by(|a, b| {
            let mut height = |w: &(f64, f64)| {
                blow(&mut life, w.0, w.1);
                life.waves_at(at).height_m
            };
            height(a).total_cmp(&height(b))
        })
        .unwrap();
    blow(&mut life, east, north);
    assert!(life.waves_at(at).height_m >= water().capsizing_sea_m);
    life.advance(STEP).unwrap();
    assert!(
        life.actions.has_active(WHO) || life.actions.vessels[&vid].swamped,
        "they row for the shore"
    );
}
