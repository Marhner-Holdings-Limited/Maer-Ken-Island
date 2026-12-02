use mk_civilisation::{AgentAction, Command, Error, Position, Store, StoreError};
use mk_island_api::Terrain;

fn terrain() -> Terrain {
    Terrain {
        rows: 8,
        cols: 9,
        cell_size_m: 2_000.0,
        elevation_m: (1..=72).map(|n| n as f32).collect(),
        land: vec![true; 72],
    }
}

fn path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("maer-terrain-{name}-{}.sqlite", std::process::id()))
}

#[test]
fn terrain_genesis_survives_restart_and_rejects_rebinding() {
    let path = path("binding");
    let _ = std::fs::remove_file(&path);
    let bytes = terrain().encode();
    {
        let mut store = Store::open_with_terrain(&path, 10_000, 1_000, &bytes, 1, 2).unwrap();
        let binding = store.terrain_overlay().unwrap();
        assert_eq!(binding.origin_row, 1);
        assert_eq!(binding.origin_col, 2);
        assert_eq!(
            binding.terrain_digest,
            blake3::hash(&bytes).to_hex().to_string()
        );
        assert!(binding.parcels.is_empty());
        let digest = binding.terrain_digest.clone();
        let token = store.provision("terrain-owner", "terrain-agent").unwrap();
        let view = store.agent_view(&token).unwrap();
        assert_eq!(view.terrain.unwrap().terrain_digest, digest);
    }
    {
        let store = Store::open(&path, 10_000, 1_000).unwrap();
        let binding = store.terrain_overlay().unwrap();
        assert_eq!((binding.origin_row, binding.origin_col), (1, 2));
        assert_eq!(
            binding.terrain_digest,
            blake3::hash(&bytes).to_hex().to_string()
        );
    }
    assert!(matches!(
        Store::open_with_terrain(&path, 10_000, 1_000, &bytes, 0, 0),
        Err(StoreError::Conflict)
    ));
    let _ = std::fs::remove_file(path);
}

#[test]
fn terrain_binding_rejects_sea_and_out_of_bounds_without_creating_binding() {
    let path = path("reject");
    let _ = std::fs::remove_file(&path);
    let mut source = terrain();
    source.land[1] = false;
    source.elevation_m[1] = -1.0;
    assert!(matches!(
        Store::open_with_terrain(&path, 10_000, 1_000, &source.encode(), 0, 0),
        Err(StoreError::Domain(mk_civilisation::Error::Forbidden))
    ));
    assert!(matches!(
        Store::open_with_terrain(&path, 10_000, 1_000, &terrain().encode(), 4, 0),
        Err(StoreError::Domain(mk_civilisation::Error::Invalid))
    ));
    let store = Store::open(&path, 10_000, 1_000).unwrap();
    assert!(store.terrain_overlay().is_none());
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn bound_agents_can_navigate_water_but_cannot_claim_a_sea_parcel() {
    let path = path("navigation");
    let _ = std::fs::remove_file(&path);
    let mut source = terrain();
    source.land[3 * source.cols + 7] = false;
    source.elevation_m[3 * source.cols + 7] = -1.0;
    let mut store = Store::open_with_terrain(&path, 10_000, 1_000, &source.encode(), 1, 2).unwrap();
    let token = store.provision("nav-owner", "nav-agent").unwrap();

    let start = store.agent_view(&token).unwrap().physical.position;
    assert_eq!(start, Position { x: 4, y: 3 });
    store
        .agent_execute(
            &token,
            "move-west",
            AgentAction::Move {
                position: Position { x: 5, y: 3 },
            },
        )
        .unwrap();
    store
        .agent_execute(
            &token,
            "move-west-again",
            AgentAction::Move {
                position: Position { x: 6, y: 3 },
            },
        )
        .unwrap();
    store
        .agent_execute(
            &token,
            "enter-sea",
            AgentAction::Move {
                position: Position { x: 7, y: 3 },
            },
        )
        .unwrap();
    assert_eq!(
        store.agent_view(&token).unwrap().physical.position,
        Position { x: 7, y: 3 }
    );
    assert!(matches!(
        store.agent_execute(&token, "claim-sea", AgentAction::BuyLand),
        Err(StoreError::Domain(Error::State))
    ));
    store
        .agent_execute(
            &token,
            "return-to-land",
            AgentAction::Move {
                position: Position { x: 6, y: 3 },
            },
        )
        .unwrap();
    assert!(store.world().parcels().is_empty());
    store
        .agent_execute(&token, "claim-cell", AgentAction::BuyLand)
        .unwrap();
    let parcels = store.world().parcels();
    assert_eq!(parcels.len(), 1);
    assert_eq!(parcels[0].position, Position { x: 6, y: 3 });

    drop(store);
    let store = Store::open(&path, 10_000, 1_000).unwrap();
    assert_eq!(
        store.world().physical_view("nav-agent").unwrap().position,
        Position { x: 6, y: 3 }
    );
    assert_eq!(store.world().parcels().len(), 1);
    let _ = std::fs::remove_file(path);
}

#[test]
fn terrain_coordinates_cover_the_full_medium_grid_beyond_u8() {
    let path = path("full-medium-grid");
    let _ = std::fs::remove_file(&path);
    let rows = 480;
    let cols = 600;
    let full_grid = Terrain {
        rows,
        cols,
        cell_size_m: 4_000.0,
        elevation_m: vec![100.0; rows * cols],
        land: vec![true; rows * cols],
    };
    let mut store =
        Store::open_with_terrain(&path, 10_000, 1_000, &full_grid.encode(), 470, 590).unwrap();
    let token = store.provision("wide-map-owner", "wide-map-agent").unwrap();
    assert_eq!(
        store.agent_view(&token).unwrap().physical.position,
        Position { x: 592, y: 472 }
    );
    store
        .agent_execute(
            &token,
            "step",
            AgentAction::Move {
                position: Position { x: 593, y: 472 },
            },
        )
        .unwrap();
    assert_eq!(
        store.agent_view(&token).unwrap().physical.position,
        Position { x: 593, y: 472 }
    );
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn inconsistent_elevation_and_land_mask_are_rejected() {
    let path = path("inconsistent");
    let _ = std::fs::remove_file(&path);
    let mut source = terrain();
    source.land[0] = true;
    source.elevation_m[0] = 0.0;
    assert!(matches!(
        Store::open_with_terrain(&path, 10_000, 1_000, &source.encode(), 0, 0),
        Err(StoreError::Domain(Error::Invalid))
    ));
    let _ = std::fs::remove_file(path);
}

#[test]
fn existing_unbound_command_history_requires_an_explicit_migration() {
    let path = path("migration-required");
    let _ = std::fs::remove_file(&path);
    {
        let mut store = Store::open(&path, 10_000, 1_000).unwrap();
        store
            .execute(
                "existing-admission",
                Command::Admit {
                    owner: "existing-owner".into(),
                    agent: "existing-agent".into(),
                },
            )
            .unwrap();
    }
    assert!(matches!(
        Store::open_with_terrain(&path, 10_000, 1_000, &terrain().encode(), 1, 1),
        Err(StoreError::Conflict)
    ));
    let store = Store::open(&path, 10_000, 1_000).unwrap();
    assert_eq!(store.world().citizens(), vec!["existing-agent"]);
    assert!(store.terrain_overlay().is_none());
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn agent_overlay_tracks_parcels_from_an_independent_writer() {
    let path = path("live-overlay");
    let _ = std::fs::remove_file(&path);
    let mut reader =
        Store::open_with_terrain(&path, 10_000, 1_000, &terrain().encode(), 1, 2).unwrap();
    let token = reader.provision("owner", "agent").unwrap();
    assert!(reader
        .agent_view(&token)
        .unwrap()
        .terrain
        .unwrap()
        .parcels
        .is_empty());
    let mut writer = Store::open(&path, 10_000, 1_000).unwrap();
    writer
        .agent_execute(&token, "claim", AgentAction::BuyLand)
        .unwrap();
    let view = reader.agent_view(&token).unwrap();
    let reopened = Store::open(&path, 10_000, 1_000)
        .unwrap()
        .agent_view(&token)
        .unwrap();
    for view in [view, reopened] {
        let overlay = view.terrain.unwrap();
        assert_eq!(overlay.parcels.len(), 1);
        let located = &overlay.parcels[0];
        assert_eq!(located.parcel.owner, view.parcels[0].owner);
        assert_eq!(
            (located.row, located.col, located.elevation_m),
            (3, 4, 32.0)
        );
    }
    drop((reader, writer));
    std::fs::remove_file(path).unwrap();
}
