//! Gate 3 acceptance tests for shared timed action integration:
//! - Both `CognitionProvider::Native` and `CognitionProvider::External`
//!   inhabitants route through one authoritative timed action path (`actions.rs`).
//! - Land travel, coastal vessel building, sea travel (with ocean currents),
//!   coastal fishing (with `FishStock` depletion & 6-hourly regeneration),
//!   forest harvesting, charcoal processing, placer mining, slope-checked
//!   knowledge-gated construction, and food/water consumption all execute on
//!   the real `IslandLife` engine with closed carbon/water audits.
//! - Mixed-provider action logs replay deterministically without live model
//!   calls, snapshots round-trip mid-action, and native-only islands keep
//!   an unchanged `state_digest()`.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::BiologicalSex;
use mk_engine::regional::actions::{
    ExternalTimedActionCommand, NativeTimedActionCommand, TimedActionError, TimedActionRequest,
    VESSEL_WOOD_KG,
};
use mk_engine::regional::commands::{Applied, CommandError, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, DisconnectFallbackPolicy, EmbodimentError,
    ExternalAccountLifecycleCommand,
};
use mk_engine::regional::geology::Lithology;
use mk_engine::regional::geophysics::is_buildable_cell;
use mk_engine::regional::industry::fishery::Resilience;
use mk_engine::regional::labour::LabourTable;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::materials::{Material, SOIL_DRINKABLE_FRACTION};
use mk_engine::regional::replay::replay_island;
use mk_engine::regional::resources::SiteKind;
use mk_engine::regional::skills::{LearningRates, Task};
use mk_engine::resource_economy::RecipeId;
use mk_island::{DomainLevel, IslandProfile, IslandScenario};

const STEP: u64 = 60;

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

fn placer_island() -> IslandLife {
    static BOOTSTRAPPED: OnceLock<IslandLifeSnapshot> = OnceLock::new();
    let snapshot = BOOTSTRAPPED
        .get_or_init(|| {
            for s in 1u8..=64 {
                let mut sc = scenario();
                sc.seed = [0; 32];
                sc.seed[0] = s;
                if let Ok(life) = IslandLife::bootstrap(sc, canon()) {
                    let has_placer = life.resources.as_ref().is_some_and(|r| {
                        r.sites().iter().any(|site| {
                            matches!(site.kind, SiteKind::PlacerGold) && !site.is_exhausted()
                        })
                    });
                    let has_primary = life.resources.as_ref().is_some_and(|r| {
                        r.sites()
                            .iter()
                            .any(|site| matches!(site.kind, SiteKind::Primary(_)))
                    });
                    if has_placer && has_primary {
                        return life.snapshot();
                    }
                }
            }
            let mut full = IslandScenario::load(&repo("fixtures/island/default_scenario.json"))
                .expect("default scenario");
            full.spin_up_years = 0;
            full.estate_patch.tree_cap = 50;
            IslandLife::bootstrap(full, canon())
                .expect("default island bootstraps")
                .snapshot()
        })
        .clone();
    IslandLife::restore(canon(), snapshot).expect("placer island restores")
}

fn external_request(
    account_id: &str,
    name: &str,
    sex: BiologicalSex,
    location: CreateLocation,
) -> AdmitExternalAccountRequest {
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
            location,
            birthplace_here: true,
            birth_latitude: 0.0,
            birth_longitude: 0.0,
        },
    }
}

fn advance_until_idle(life: &mut IslandLife, inhabitant_id: &str, max_steps: usize) -> usize {
    let mut steps = 0;
    while life.actions.has_active(inhabitant_id) {
        assert!(
            steps < max_steps,
            "timed action for '{inhabitant_id}' did not finish within {max_steps} steps"
        );
        life.advance(STEP).expect("island advances");
        steps += 1;
    }
    steps
}

fn find_coastal_pair_and_open_sea(
    life: &IslandLife,
) -> ((usize, usize), (usize, usize), (usize, usize)) {
    let mask = &life.physical.geophysics.land_mask;
    let rows = mask.nlat();
    let cols = mask.nlon();
    let neighbors = |r: usize, c: usize| {
        let mut out = Vec::new();
        for dr in [-1isize, 0, 1] {
            for dc in [-1isize, 0, 1] {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                if nr >= 0 && nr < rows as isize && nc >= 0 && nc < cols as isize {
                    out.push((nr as usize, nc as usize));
                }
            }
        }
        out
    };
    for r in 0..rows {
        for c in 0..cols {
            if !*mask.get(r, c) {
                continue;
            }
            for (sr, sc) in neighbors(r, c) {
                if *mask.get(sr, sc) {
                    continue;
                }
                for (sr2, sc2) in neighbors(sr, sc) {
                    if !*mask.get(sr2, sc2) && (sr2, sc2) != (sr, sc) {
                        return ((r, c), (sr, sc), (sr2, sc2));
                    }
                }
            }
        }
    }
    panic!("test island has no coastal land cell adjacent to two connected sea cells");
}

fn find_adjacent_land_pair(life: &IslandLife, from: (usize, usize)) -> (usize, usize) {
    let mask = &life.physical.geophysics.land_mask;
    let rows = mask.nlat();
    let cols = mask.nlon();
    for dr in [-1isize, 0, 1] {
        for dc in [-1isize, 0, 1] {
            if dr == 0 && dc == 0 {
                continue;
            }
            let nr = from.0 as isize + dr;
            let nc = from.1 as isize + dc;
            if nr >= 0
                && nr < rows as isize
                && nc >= 0
                && nc < cols as isize
                && *mask.get(nr as usize, nc as usize)
            {
                return (nr as usize, nc as usize);
            }
        }
    }
    panic!("cell {from:?} has no adjacent land cell");
}

fn find_inland_cell(life: &IslandLife) -> (usize, usize) {
    let mask = &life.physical.geophysics.land_mask;
    let rows = mask.nlat();
    let cols = mask.nlon();
    for r in 1..rows.saturating_sub(1) {
        for c in 1..cols.saturating_sub(1) {
            if !*mask.get(r, c) {
                continue;
            }
            let all_land = (-1..=1).all(|dr| {
                (-1..=1).all(|dc| *mask.get((r as isize + dr) as usize, (c as isize + dc) as usize))
            });
            if all_land {
                return (r, c);
            }
        }
    }
    life.placed.location
}

fn standing_cell(life: &IslandLife, id: &str) -> (usize, usize) {
    let h = life.humans.registry.get_human(id).expect("human exists");
    (h.position.row as usize, h.position.col as usize)
}

#[test]
fn shared_timed_land_travel_and_sea_vessel_gate_for_both_providers() {
    let mut life = island();
    let (coast_land, dock_sea, open_sea) = find_coastal_pair_and_open_sea(&life);
    let inland = find_inland_cell(&life);

    // Admit two external agents: one on coastal land, one inland.
    let ext_coastal = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-sailor",
                "Kai",
                BiologicalSex::Male,
                CreateLocation::IslandCell {
                    row: coast_land.0,
                    col: coast_land.1,
                },
            ),
        )))
        .expect("admit coastal")
    {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
        other => panic!("unexpected: {other:?}"),
    };
    let ext_inland = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-hiker",
                "Miri",
                BiologicalSex::Female,
                CreateLocation::IslandCell {
                    row: inland.0,
                    col: inland.1,
                },
            ),
        )))
        .expect("admit inland")
    {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
        other => panic!("unexpected: {other:?}"),
    };

    // 1. Timed land travel for both Native (Gem-D) and External (Miri).
    let gem_start = standing_cell(&life, "Gem-D");
    let gem_dest = find_adjacent_land_pair(&life, gem_start);
    let miri_dest = find_adjacent_land_pair(&life, inland);

    let gem_started = match life
        .apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
            inhabitant_id: "Gem-D".to_string(),
            request: TimedActionRequest::TravelLand {
                dest_row: gem_dest.0,
                dest_col: gem_dest.1,
            },
        }))
        .expect("native travel starts")
    {
        Applied::TimedActionStarted(s) => s,
        other => panic!("unexpected: {other:?}"),
    };
    assert!(gem_started.duration_s > STEP as f64);

    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-hiker".to_string(),
            command_id: "cmd-walk-1".to_string(),
            request: TimedActionRequest::TravelLand {
                dest_row: miri_dest.0,
                dest_col: miri_dest.1,
            },
        },
    ))
    .expect("external travel starts");

    // Must not teleport on step 1.
    life.advance(STEP).expect("step 1");
    assert_eq!(standing_cell(&life, "Gem-D"), gem_start);
    assert_eq!(standing_cell(&life, &ext_inland), inland);

    advance_until_idle(&mut life, "Gem-D", 12_000);
    advance_until_idle(&mut life, &ext_inland, 12_000);
    assert_eq!(standing_cell(&life, "Gem-D"), gem_dest);
    assert_eq!(standing_cell(&life, &ext_inland), miri_dest);

    // 2. Walking onto sea without a vessel is refused.
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-sailor".to_string(),
                command_id: "cmd-sea-walk-fail".to_string(),
                request: TimedActionRequest::TravelLand {
                    dest_row: dock_sea.0,
                    dest_col: dock_sea.1,
                },
            },
        )),
        Err(CommandError::TimedAction(
            TimedActionError::SeaRequiresVessel { .. }
        ))
    ));

    // 3. Building a vessel without enough wood is refused; harvest wood first.
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-sailor".to_string(),
                command_id: "cmd-vessel-no-wood".to_string(),
                request: TimedActionRequest::BuildVessel {
                    dock_row: dock_sea.0,
                    dock_col: dock_sea.1,
                },
            },
        )),
        Err(CommandError::TimedAction(
            TimedActionError::InsufficientStock {
                material: Material::Wood,
                ..
            }
        ))
    ));

    // Harvest enough wood on the coastal land cell (which has forest biomass).
    assert!(*life.ecology.biomass_kgc_m2.get(coast_land.0, coast_land.1) > 0.0);
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-sailor".to_string(),
            command_id: "cmd-harvest-for-boat".to_string(),
            request: TimedActionRequest::HarvestForest { kg_wanted: 200.0 },
        },
    ))
    .expect("harvest wood for vessel");
    advance_until_idle(&mut life, &ext_coastal, 12_000);
    assert!(life.materials.stock_kg(Material::Wood) >= VESSEL_WOOD_KG);

    // Build vessel docked at adjacent sea cell.
    let wood_before = life.materials.stock_kg(Material::Wood);
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-sailor".to_string(),
            command_id: "cmd-build-vessel".to_string(),
            request: TimedActionRequest::BuildVessel {
                dock_row: dock_sea.0,
                dock_col: dock_sea.1,
            },
        },
    ))
    .expect("build vessel");
    assert!(
        (life.materials.stock_kg(Material::Wood) - (wood_before - VESSEL_WOOD_KG)).abs() < 1e-9
    );
    advance_until_idle(&mut life, &ext_coastal, 12_000);
    assert_eq!(life.actions.vessels.len(), 1);
    let vessel_id = *life.actions.vessels.keys().next().expect("vessel id");
    assert_eq!(life.actions.vessels[&vessel_id].position, dock_sea);

    // 4. Sail onto dock_sea and then open_sea; reject concurrent operator hijack.
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-sailor".to_string(),
            command_id: "cmd-board-1".to_string(),
            request: TimedActionRequest::TravelSea {
                vessel_id,
                dest_row: dock_sea.0,
                dest_col: dock_sea.1,
            },
        },
    ))
    .expect("board vessel");
    advance_until_idle(&mut life, &ext_coastal, 12_000);
    assert_eq!(standing_cell(&life, &ext_coastal), dock_sea);

    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-sailor".to_string(),
            command_id: "cmd-sail-1".to_string(),
            request: TimedActionRequest::TravelSea {
                vessel_id,
                dest_row: open_sea.0,
                dest_col: open_sea.1,
            },
        },
    ))
    .expect("sail to open sea");
    assert!(matches!(
        life.apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
            inhabitant_id: "Gem-D".to_string(),
            request: TimedActionRequest::TravelSea {
                vessel_id,
                dest_row: open_sea.0,
                dest_col: open_sea.1,
            },
        })),
        Err(CommandError::TimedAction(TimedActionError::VesselInUse(_)))
    ));
    advance_until_idle(&mut life, &ext_coastal, 12_000);
    assert_eq!(standing_cell(&life, &ext_coastal), open_sea);
    assert_eq!(life.actions.vessels[&vessel_id].position, open_sea);
}

#[test]
fn forest_harvest_charcoal_processing_and_placer_mining_deplete_real_world() {
    let mut life = placer_island();
    let placer_site = life
        .resources
        .as_ref()
        .expect("resources surveyed")
        .sites()
        .iter()
        .find(|s| matches!(s.kind, SiteKind::PlacerGold) && !s.is_exhausted())
        .expect("at least one PlacerGold site")
        .clone();
    let primary_site = life
        .resources
        .as_ref()
        .expect("resources")
        .sites()
        .iter()
        .find(|s| matches!(s.kind, SiteKind::Primary(_)))
        .expect("at least one Primary site")
        .clone();
    let forest_cell = if *life
        .ecology
        .biomass_kgc_m2
        .get(placer_site.cell.0, placer_site.cell.1)
        > 0.0
    {
        placer_site.cell
    } else {
        life.placed.location
    };

    let miner_id = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-miner",
                "Sione",
                BiologicalSex::Male,
                CreateLocation::IslandCell {
                    row: placer_site.cell.0,
                    col: placer_site.cell.1,
                },
            ),
        )))
        .expect("admit miner")
    {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
        other => panic!("unexpected: {other:?}"),
    };
    let forester_id = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-forester",
                "Hemi",
                BiologicalSex::Male,
                CreateLocation::IslandCell {
                    row: forest_cell.0,
                    col: forest_cell.1,
                },
            ),
        )))
        .expect("admit forester")
    {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
        other => panic!("unexpected: {other:?}"),
    };

    // 1. Forest harvest depletes real ecology biomass and trains Task::Felling.
    let biomass_before = *life
        .ecology
        .biomass_kgc_m2
        .get(forest_cell.0, forest_cell.1);
    assert!(biomass_before > 0.0);
    let wood_before = life.materials.stock_kg(Material::Wood);
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-forester".to_string(),
            command_id: "cmd-harvest-1".to_string(),
            request: TimedActionRequest::HarvestForest { kg_wanted: 100.0 },
        },
    ))
    .expect("harvest starts");
    advance_until_idle(&mut life, &forester_id, 12_000);
    assert!(
        *life
            .ecology
            .biomass_kgc_m2
            .get(forest_cell.0, forest_cell.1)
            < biomass_before
    );
    assert!((life.materials.stock_kg(Material::Wood) - (wood_before + 100.0)).abs() < 1e-6);
    assert!(life
        .skills
        .0
        .get(&forester_id)
        .and_then(|m| m.get(&Task::Felling))
        .is_some_and(|s| s.units >= 1.0));

    // 2. Charcoal processing converts Wood -> Charcoal and closes carbon audit.
    let char_before = life.materials.stock_kg(Material::Charcoal);
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-forester".to_string(),
            command_id: "cmd-charcoal-1".to_string(),
            request: TimedActionRequest::ProcessCharcoal { wood_kg: 40.0 },
        },
    ))
    .expect("charcoal starts");
    assert!((life.actions.reserved_wood_kg - 40.0).abs() < 1e-9);
    advance_until_idle(&mut life, &forester_id, 12_000);
    assert_eq!(life.actions.reserved_wood_kg, 0.0);
    assert!(life.materials.stock_kg(Material::Charcoal) > char_before);

    // 3. Placer mining depletes ResourceSite.remaining_t and banks Material::Gold.
    let gold_before = life.materials.stock_kg(Material::Gold);
    let rem_before = placer_site.remaining_t;
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-miner".to_string(),
            command_id: "cmd-mine-1".to_string(),
            request: TimedActionRequest::MinePlacer {
                site_id: placer_site.id,
            },
        },
    ))
    .expect("mine starts");
    advance_until_idle(&mut life, &miner_id, 12_000);
    let rem_after = life
        .resources
        .as_ref()
        .unwrap()
        .site(placer_site.id)
        .unwrap()
        .remaining_t;
    assert!(rem_after < rem_before);
    assert!(life.materials.stock_kg(Material::Gold) > gold_before);

    // Wrong cell or buried primary deposit is refused.
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-miner".to_string(),
                command_id: "cmd-mine-primary".to_string(),
                request: TimedActionRequest::MinePlacer {
                    site_id: primary_site.id,
                },
            },
        )),
        Err(CommandError::TimedAction(
            TimedActionError::WrongCellForSite { .. }
        ))
    ));
}

/// The next cell from `from` on a shortest way over land to `to`.
fn next_cell_on_land(
    life: &IslandLife,
    from: (usize, usize),
    to: (usize, usize),
) -> (usize, usize) {
    let land = &life.physical.geophysics.land_mask;
    let mut seen = std::collections::BTreeSet::from([to]);
    let mut queue = std::collections::VecDeque::from([to]);
    while let Some(cell) = queue.pop_front() {
        for row in cell.0.saturating_sub(1)..=(cell.0 + 1).min(land.nlat() - 1) {
            for col in cell.1.saturating_sub(1)..=(cell.1 + 1).min(land.nlon() - 1) {
                if (row, col) == from {
                    return cell;
                }
                if *land.get(row, col) && seen.insert((row, col)) {
                    queue.push_back((row, col));
                }
            }
        }
    }
    panic!("no way over land from {from:?} to {to:?}");
}

/// Walk the external fisher over land to `to`, a cell at a time.
fn walk_to(life: &mut IslandLife, id: &str, to: (usize, usize), command: &str) {
    for step in 0..12 {
        let at = standing_cell(life, id);
        if at == to {
            return;
        }
        let (dest_row, dest_col) = next_cell_on_land(life, at, to);
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-fisher".to_string(),
                command_id: format!("{command}-{step}"),
                request: TimedActionRequest::TravelLand { dest_row, dest_col },
            },
        ))
        .expect("walks");
        advance_until_idle(life, id, 12_000);
    }
    assert_eq!(standing_cell(life, id), to);
}

#[test]
fn coastal_fishing_depletes_regenerates_fish_stock_and_feeds_inhabitants() {
    let mut life = island();
    // No farm: what it kills for the shop would be counted with the catch.
    life.stall = None;
    // This sea has no fish in it until the test puts them there.
    life.actions.fishery = None;
    let (coast_land, dock_sea, _) = find_coastal_pair_and_open_sea(&life);

    let fisher_id = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-fisher",
                "Moana",
                BiologicalSex::Female,
                CreateLocation::IslandCell {
                    row: coast_land.0,
                    col: coast_land.1,
                },
            ),
        )))
        .expect("admit fisher")
    {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
        other => panic!("unexpected: {other:?}"),
    };

    // Harvest wood & build vessel.
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-fisher".to_string(),
            command_id: "cmd-wood".to_string(),
            request: TimedActionRequest::HarvestForest { kg_wanted: 150.0 },
        },
    ))
    .expect("harvest");
    advance_until_idle(&mut life, &fisher_id, 12_000);

    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-fisher".to_string(),
            command_id: "cmd-boat".to_string(),
            request: TimedActionRequest::BuildVessel {
                dock_row: dock_sea.0,
                dock_col: dock_sea.1,
            },
        },
    ))
    .expect("build boat");
    advance_until_idle(&mut life, &fisher_id, 12_000);
    let vessel_id = *life.actions.vessels.keys().next().expect("vessel");

    // Eat before going out: anyone who puts to sea hungry soon rows home.
    let hunger = |life: &IslandLife| {
        let fisher = life.humans.registry.get_human(&fisher_id);
        fisher.expect("fisher").needs.hunger
    };
    let mut minutes = 0;
    while hunger(&life) > 0.3 {
        assert!(minutes < 5_000, "still hungry: {}", hunger(&life));
        life.advance(STEP).expect("island advances");
        minutes += 1;
    }
    walk_to(&mut life, &fisher_id, coast_land, "cmd-to-boat");

    // Sail onto dock_sea.
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-fisher".to_string(),
            command_id: "cmd-board".to_string(),
            request: TimedActionRequest::TravelSea {
                vessel_id,
                dest_row: dock_sea.0,
                dest_col: dock_sea.1,
            },
        },
    ))
    .expect("board");
    advance_until_idle(&mut life, &fisher_id, 12_000);

    // Fishing before fishery is enabled is refused.
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-fisher".to_string(),
                command_id: "cmd-fish-disabled".to_string(),
                request: TimedActionRequest::Fish {
                    vessel_id,
                    wanted_kg: 12.0,
                },
            },
        )),
        Err(CommandError::TimedAction(TimedActionError::NoFisheryStock))
    ));

    // The sea floor falls away too steeply here for an anchor to reach it.
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-fisher".to_string(),
                command_id: "cmd-anchor".to_string(),
                request: TimedActionRequest::DropAnchor { vessel_id },
            },
        )),
        Err(CommandError::TimedAction(
            TimedActionError::WaterTooDeep { .. }
        ))
    ));

    // Enable coastal fishery & fish 100 kg.
    life.apply_command(IslandCommand::EnableCoastalFishery {
        resilience: Resilience::High,
        carrying_capacity_t: 1.0,
    })
    .expect("enable fishery");
    let meat_before = life.materials.stock_kg(Material::Meat);
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-fisher".to_string(),
            command_id: "cmd-fish-1".to_string(),
            request: TimedActionRequest::Fish {
                vessel_id,
                wanted_kg: 100.0,
            },
        },
    ))
    .expect("fish starts");
    advance_until_idle(&mut life, &fisher_id, 12_000);

    let stock_after_fish = life.actions.fishery.as_ref().unwrap().stock.biomass_t;
    assert!(stock_after_fish < 1.0);
    // Hunger takes them home before they have the 100 kg they wanted, with
    // what they had caught by then (owner, 2026-12-29).
    let caught_kg = life.actions.fishery.as_ref().unwrap().stock.landed_t * 1_000.0;
    println!("caught {caught_kg} kg");
    assert!(caught_kg > 1.0 && caught_kg <= 100.0 + 1e-6, "{caught_kg}");
    assert!((life.materials.stock_kg(Material::Meat) - (meat_before + caught_kg)).abs() < 1e-6);

    // Advance across 6-hourly ecology cadences -> FishStock regenerates. So
    // near capacity, growth too small to record exactly waits for more.
    let six_hours_steps =
        (life.scenario.cadences.hydrology_ecology_resource_seconds / STEP) as usize + 1;
    for _ in 0..8 {
        for _ in 0..six_hours_steps {
            life.advance(STEP).expect("advance 6h");
        }
        let fishery = life.actions.fishery.as_ref().unwrap();
        if fishery.stock.biomass_t > stock_after_fish {
            break;
        }
        assert!(fishery.pending_regen_dt_s > 0.0);
    }
    let stock_after_regen = life.actions.fishery.as_ref().unwrap().stock.biomass_t;
    assert!(stock_after_regen > stock_after_fish);

    // Go back to the coast, a cell at a time: she may still be at sea, or have
    // walked to food she knows of. Then consume caught Meat and water.
    walk_to(&mut life, &fisher_id, coast_land, "cmd-back");
    assert_eq!(standing_cell(&life, &fisher_id), coast_land);

    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-fisher".to_string(),
            command_id: "cmd-eat-fish".to_string(),
            request: TimedActionRequest::ConsumeFood {
                material: Material::Meat,
                kg_wanted: 0.5,
            },
        },
    ))
    .expect("eat fish");
    advance_until_idle(&mut life, &fisher_id, 12_000);
    assert!(life.materials.stock_kg(Material::Meat) < meat_before + caught_kg);

    // Ensure current cell has drinkable soil moisture or surface water for water test.
    if life
        .physical
        .hydrology
        .soil_water
        .get(coast_land.0, coast_land.1)
        .moisture_fraction
        < SOIL_DRINKABLE_FRACTION
        && *life
            .physical
            .hydrology
            .surface_water
            .get(coast_land.0, coast_land.1)
            <= 0.0
    {
        // Native Gem-D at home always has tank/soil water; test ConsumeWater with Gem-D too.
        let drunk_before = life.water_drunk_kg.get("Gem-D").copied().unwrap_or(0.0);
        life.apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
            inhabitant_id: "Gem-D".to_string(),
            request: TimedActionRequest::ConsumeWater { kg_wanted: 0.5 },
        }))
        .expect("native consume water");
        advance_until_idle(&mut life, "Gem-D", 12_000);
        assert!(life.water_drunk_kg.get("Gem-D").copied().unwrap_or(0.0) > drunk_before);
    } else {
        let drunk_before = life.water_drunk_kg.get(&fisher_id).copied().unwrap_or(0.0);
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-fisher".to_string(),
                command_id: "cmd-drink-1".to_string(),
                request: TimedActionRequest::ConsumeWater { kg_wanted: 0.5 },
            },
        ))
        .expect("external consume water");
        advance_until_idle(&mut life, &fisher_id, 12_000);
        assert!(life.water_drunk_kg.get(&fisher_id).copied().unwrap_or(0.0) > drunk_before);
    }
}

#[test]
fn slope_checked_knowledge_gated_timed_construction_and_provider_guards() {
    let mut life = island();
    let (coast_land, dock_sea, _) = find_coastal_pair_and_open_sea(&life);
    let build_cell = {
        let mask = &life.physical.geophysics.land_mask;
        let elev = &life.physical.geophysics.elevation_m;
        let cell_m = life.domain.cell_size_m(DomainLevel::Medium);
        (0..mask.nlat())
            .flat_map(|r| (0..mask.nlon()).map(move |c| (r, c)))
            .find(|&(r, c)| {
                is_buildable_cell(elev, mask, cell_m, r, c)
                    && *life.ecology.biomass_kgc_m2.get(r, c) > 0.0
            })
            .expect("buildable vegetated cell")
    };

    let builder_id = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-builder",
                "Rangi",
                BiologicalSex::Male,
                CreateLocation::IslandCell {
                    row: build_cell.0,
                    col: build_cell.1,
                },
            ),
        )))
        .expect("admit builder")
    {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
        other => panic!("unexpected: {other:?}"),
    };

    // Harvest timber for construction.
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-builder".to_string(),
            command_id: "cmd-harvest-timber".to_string(),
            request: TimedActionRequest::HarvestForest { kg_wanted: 200.0 },
        },
    ))
    .expect("harvest");
    advance_until_idle(&mut life, &builder_id, 12_000);

    // 1. A stone house is beyond somebody who has never built (R7).
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-builder".to_string(),
                command_id: "cmd-stonehouse-locked".to_string(),
                request: TimedActionRequest::ConstructStructure {
                    recipe: RecipeId::StoneHouse,
                    row: build_cell.0,
                    col: build_cell.1,
                    wood_kg: 150.0,
                },
            },
        )),
        Err(CommandError::TimedAction(TimedActionError::NotYetSkilled(
            RecipeId::StoneHouse
        )))
    ));

    // 2. Non-structure recipe and sea cell are rejected without consuming wood.
    let wood_before = life.materials.stock_kg(Material::Wood);
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-builder".to_string(),
                command_id: "cmd-non-structure".to_string(),
                request: TimedActionRequest::ConstructStructure {
                    recipe: RecipeId::Planks,
                    row: build_cell.0,
                    col: build_cell.1,
                    wood_kg: 40.0,
                },
            },
        )),
        Err(CommandError::TimedAction(TimedActionError::InvalidRecipe(
            _
        )))
    ));
    let _ = coast_land;
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-builder".to_string(),
                command_id: "cmd-sea-build".to_string(),
                request: TimedActionRequest::ConstructStructure {
                    recipe: RecipeId::WoodenShelter,
                    row: dock_sea.0,
                    col: dock_sea.1,
                    wood_kg: 40.0,
                },
            },
        )),
        Err(CommandError::TimedAction(
            TimedActionError::NotAtBuildSite { .. }
        ))
    ));
    assert!((life.materials.stock_kg(Material::Wood) - wood_before).abs() < 1e-9);

    // 3. Build WoodenShelter and verify structure registration + occupancy check.
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-builder".to_string(),
            command_id: "cmd-build-shelter".to_string(),
            request: TimedActionRequest::ConstructStructure {
                recipe: RecipeId::WoodenShelter,
                row: build_cell.0,
                col: build_cell.1,
                wood_kg: 50.0,
            },
        },
    ))
    .expect("shelter starts");
    assert!((life.materials.stock_kg(Material::Wood) - (wood_before - 50.0)).abs() < 1e-9);

    // A second inhabitant cannot start a concurrent build at the same cell.
    // The first build has reserved its materials but has not placed the structure yet.
    let wood_while_reserved = life.materials.stock_kg(Material::Wood);
    life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
        external_request(
            "acct-builder-two",
            "Kiri",
            BiologicalSex::Female,
            CreateLocation::IslandCell {
                row: build_cell.0,
                col: build_cell.1,
            },
        ),
    )))
    .expect("admit second builder at shared work site");
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-builder-two".to_string(),
                command_id: "cmd-build-shelter-contested".to_string(),
                request: TimedActionRequest::ConstructStructure {
                    recipe: RecipeId::WoodenShelter,
                    row: build_cell.0,
                    col: build_cell.1,
                    wood_kg: 50.0,
                },
            },
        )),
        Err(CommandError::TimedAction(
            TimedActionError::BuildSiteReserved { .. }
        ))
    ));
    assert!((life.materials.stock_kg(Material::Wood) - wood_while_reserved).abs() < 1e-9);

    // The reservation is derived from the persisted active action, so restore
    // must not reopen the site while the original build is still in progress.
    life = IslandLife::restore(canon(), life.snapshot()).expect("restore active construction");
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-builder-two".to_string(),
                command_id: "cmd-build-shelter-contested-after-restore".to_string(),
                request: TimedActionRequest::ConstructStructure {
                    recipe: RecipeId::WoodenShelter,
                    row: build_cell.0,
                    col: build_cell.1,
                    wood_kg: 50.0,
                },
            },
        )),
        Err(CommandError::TimedAction(
            TimedActionError::BuildSiteReserved { .. }
        ))
    ));
    assert!((life.materials.stock_kg(Material::Wood) - wood_while_reserved).abs() < 1e-9);
    advance_until_idle(&mut life, &builder_id, 12_000);
    assert_eq!(life.economy.structures.len(), 1);
    assert_eq!(life.economy.structures[0].recipe, RecipeId::WoodenShelter);

    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-builder".to_string(),
                command_id: "cmd-build-occupied".to_string(),
                request: TimedActionRequest::ConstructStructure {
                    recipe: RecipeId::WoodenShelter,
                    row: build_cell.0,
                    col: build_cell.1,
                    wood_kg: 50.0,
                },
            },
        )),
        Err(CommandError::TimedAction(
            TimedActionError::CellOccupied { .. }
        ))
    ));

    // 4. Provider guards: NativeTimedAction rejects external body; ExternalTimedAction
    //    rejects disconnected/revoked account and duplicate command_id.
    assert!(matches!(
        life.apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
            inhabitant_id: builder_id.clone(),
            request: TimedActionRequest::HarvestForest { kg_wanted: 10.0 },
        })),
        Err(CommandError::TimedAction(
            TimedActionError::NotNativeInhabitant(_)
        ))
    ));
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-builder".to_string(),
                command_id: "cmd-build-shelter".to_string(),
                request: TimedActionRequest::HarvestForest { kg_wanted: 10.0 },
            },
        )),
        Err(CommandError::TimedAction(TimedActionError::Embodiment(
            EmbodimentError::DuplicateCommandId { .. }
        )))
    ));

    life.apply_command(IslandCommand::ExternalAccountLifecycle(
        ExternalAccountLifecycleCommand::Disconnect {
            account_id: "acct-builder".to_string(),
        },
    ))
    .expect("disconnect");
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-builder".to_string(),
                command_id: "cmd-while-disconnected".to_string(),
                request: TimedActionRequest::HarvestForest { kg_wanted: 10.0 },
            },
        )),
        Err(CommandError::TimedAction(TimedActionError::Embodiment(
            EmbodimentError::AccountNotConnected { .. }
        )))
    ));
}

#[test]
fn mixed_provider_timed_actions_replay_snapshot_and_native_digest_invariance() {
    // 1. Native-only island without timed actions keeps an unchanged digest.
    let mut native_a = island();
    let mut native_b = island();
    native_a.advance(3 * STEP).expect("native a");
    native_b.advance(3 * STEP).expect("native b");
    assert_eq!(native_a.state_digest(), native_b.state_digest());
    // Nothing but the fish in the sea.
    assert!(native_a.actions.fishery.take().is_some());
    assert!(native_a.actions.is_empty());

    // 2. Mixed-provider timed actions: replay_island reproduces identical digest
    //    without live model calls, and mid-action snapshot/restore matches.
    let mut live = island();
    let gem_start = standing_cell(&live, "Gem-D");
    let gem_dest = find_adjacent_land_pair(&live, gem_start);
    let (coast_land, dock_sea, _) = find_coastal_pair_and_open_sea(&live);

    live.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
        external_request(
            "acct-replay",
            "Tui",
            BiologicalSex::Female,
            CreateLocation::IslandCell {
                row: coast_land.0,
                col: coast_land.1,
            },
        ),
    )))
    .expect("admit");
    live.apply_command(IslandCommand::EnableCoastalFishery {
        resilience: Resilience::Medium,
        carrying_capacity_t: 5.0,
    })
    .expect("fishery");

    live.advance(STEP).expect("step 1");
    live.apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
        inhabitant_id: "Gem-D".to_string(),
        request: TimedActionRequest::TravelLand {
            dest_row: gem_dest.0,
            dest_col: gem_dest.1,
        },
    }))
    .expect("native travel");
    live.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-replay".to_string(),
            command_id: "cmd-ext-harvest".to_string(),
            request: TimedActionRequest::HarvestForest { kg_wanted: 50.0 },
        },
    ))
    .expect("external harvest");

    // Snapshot mid-action, restore, and advance both to the same target tick.
    live.advance(2 * STEP).expect("mid-action steps");
    let snap = live.snapshot();
    let mut restored = IslandLife::restore(canon(), snap).expect("restore mid-action");
    let _ = dock_sea;

    let target_ticks = 60;
    for _ in 0..target_ticks {
        live.advance(STEP).expect("live advance");
        restored.advance(STEP).expect("restored advance");
    }
    assert_eq!(live.state_digest(), restored.state_digest());

    let (verified, audit) = mk_engine::regional::provenance::replay_with_provenance(
        canon(),
        scenario(),
        live.replay_log(),
        live.tick,
        &["acct-replay"],
    )
    .unwrap();
    assert_eq!(verified.state_digest(), live.state_digest());
    assert_eq!(audit.len(), live.replay_log().entries().len());
    let actor = &live
        .embodiments
        .binding_by_account("acct-replay")
        .unwrap()
        .inhabitant_id;
    let harvest = audit
        .iter()
        .find(|entry| entry.command_id.as_deref() == Some("cmd-ext-harvest"))
        .unwrap();
    assert_eq!(harvest.inhabitant_id.as_ref(), Some(actor));
    assert!(harvest.outcome.contains("duration"));
    let bytes = mk_engine::regional::provenance::serialize_provenance_bounded(&audit).unwrap();
    assert!(!String::from_utf8(bytes).unwrap().contains("acct-replay"));
    let replayed = replay_island(canon(), scenario(), live.replay_log(), live.tick)
        .expect("replay mixed timed actions");
    assert_eq!(replayed.state_digest(), live.state_digest());
}

#[test]
fn a_stone_house_takes_real_stone_and_somebody_who_can_build() {
    let mut life = island();
    let labour = LabourTable::load_default().unwrap();
    let rates = LearningRates::from_library(labour.library()).unwrap();
    let medium = DomainLevel::Medium;
    let (rows, cols) = (life.domain.rows(medium), life.domain.cols(medium));
    let geo = &life.physical.geophysics;
    let find = |good: &dyn Fn(Lithology) -> bool| {
        (0..rows)
            .flat_map(|r| (0..cols).map(move |c| (r, c)))
            .find(|&(r, c)| {
                *geo.land_mask.get(r, c)
                    && good(*geo.lithology.get(r, c))
                    // Somewhere they can eat while they work.
                    && life.ecology.edible_kgc_m2((r, c)) > 0.0
                    && is_buildable_cell(
                        &geo.elevation_m,
                        &geo.land_mask,
                        life.domain.cell_size_m(medium),
                        r,
                        c,
                    )
            })
    };
    let site = find(&|rock| matches!(rock, Lithology::Greywacke | Lithology::Schist))
        .expect("hard rock to build on");
    let soft = find(&|rock| matches!(rock, Lithology::Mudstone | Lithology::Limestone));
    let mut admit = |account: &str, cell: (usize, usize)| {
        let request = external_request(
            account,
            "Mason",
            BiologicalSex::Female,
            CreateLocation::IslandCell {
                row: cell.0,
                col: cell.1,
            },
        );
        match life
            .apply_command(IslandCommand::AdmitExternalAccount(Box::new(request)))
            .expect("admitted")
        {
            Applied::ExternalAdmitted(a) => a.created.agent_id,
            other => panic!("unexpected: {other:?}"),
        }
    };
    let mason = admit("acct-mason", site);
    let quarrier = admit("acct-quarry", site);
    let on_soft = soft.map(|cell| admit("acct-soft", cell));
    let act = |life: &mut IslandLife, account: &str, n: &str, request| {
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: account.to_string(),
                command_id: format!("{account}-{n}"),
                request,
            },
        ))
    };
    if on_soft.is_some() {
        assert!(matches!(
            act(
                &mut life,
                "acct-soft",
                "quarry",
                TimedActionRequest::QuarryStone { kg_wanted: 900.0 }
            ),
            Err(CommandError::TimedAction(
                TimedActionError::NoBuildingStoneHere
            ))
        ));
    }

    let house = TimedActionRequest::ConstructStructure {
        recipe: RecipeId::StoneHouse,
        row: site.0,
        col: site.1,
        wood_kg: 150.0,
    };
    // Shown how, but with nothing built yet, they are not ready; the same
    // lesson makes a few buildings enough where a beginner needs more.
    let now_s = life.sim_time_s as f64;
    let ready =
        |life: &IslandLife, who: &str| life.skills.is_practised(&rates, who, Task::Building, now_s);
    let practised = rates.practised_units().ceil();
    life.skills
        .practise(&rates, "teacher", Task::Building, practised, now_s);
    life.skills
        .show(&rates, "teacher", &mason, now_s, rates.lesson_s);
    let too_soon = act(&mut life, "acct-mason", "too-soon", house.clone()).map(drop);
    assert!(
        matches!(
            too_soon,
            Err(CommandError::TimedAction(TimedActionError::NotYetSkilled(
                RecipeId::StoneHouse
            )))
        ),
        "{too_soon:?}"
    );
    let mut built = 0;
    while !ready(&life, &mason) {
        for who in [mason.as_str(), "untaught"] {
            life.skills
                .practise(&rates, who, Task::Building, 1.0, now_s);
        }
        built += 1;
    }
    assert!((1..=4).contains(&built), "{built}");
    assert!(!ready(&life, "untaught"));

    // They can build it now, but not out of nothing.
    let (_, stone_kg) = labour.stone_house_walls(30.0).unwrap();
    assert!((60_000.0..64_000.0).contains(&stone_kg), "{stone_kg}");
    life.materials
        .inject(Material::Wood, 200.0, &mut Default::default())
        .unwrap();
    life.society.credit_holding(&mason, Material::Wood, 200.0);
    assert!(matches!(
        act(&mut life, "acct-mason", "no-stone", house.clone()),
        Err(CommandError::TimedAction(
            TimedActionError::InsufficientStock {
                material: Material::Stone,
                ..
            }
        ))
    ));
    life.materials
        .bank_mined(Material::Stone, stone_kg)
        .unwrap();
    life.society
        .credit_holding(&mason, Material::Stone, stone_kg);
    let started = act(&mut life, "acct-mason", "house", house).expect("starts the house");
    drop(started);
    assert_eq!(life.materials.stock_kg(Material::Stone), 0.0);
    let work_s = life.actions.active[&mason].duration_s;
    // Walls at 0.159 m3 an hour and a roof at 0.4 m2 an hour.
    assert!((290.0..315.0).contains(&(work_s / 3_600.0)), "{work_s}");
    let digest = life.state_digest();
    let restored = IslandLife::restore(canon(), life.snapshot()).expect("restores");
    assert_eq!(restored.state_digest(), digest);

    // Nothing to be had for nothing: an hour's stone takes a beginner more
    // than an hour, and is counted out of the ground.
    let began = life.sim_time_s;
    act(
        &mut life,
        "acct-quarry",
        "quarry",
        TimedActionRequest::QuarryStone { kg_wanted: 900.0 },
    )
    .expect("breaks out stone");
    assert_eq!(life.materials.stock_kg(Material::Stone), 0.0);
    advance_until_idle(&mut life, &quarrier, 12_000);
    assert!(life.sim_time_s - began > 3_600);
    assert_eq!(life.materials.stock_kg(Material::Stone), 900.0);
    assert_eq!(life.actions.quarried_kg, 900.0);
    assert!(life.skills.0[&quarrier].contains_key(&Task::Quarrying));
}
