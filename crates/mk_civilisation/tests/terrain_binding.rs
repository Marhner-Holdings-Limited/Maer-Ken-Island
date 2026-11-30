use mk_civilisation::{Store, StoreError};
use mk_island_api::Terrain;

fn terrain() -> Terrain {
    Terrain {
        rows: 8,
        cols: 9,
        cell_size_m: 2_000.0,
        elevation_m: (0..72).map(|n| n as f32).collect(),
        land: vec![true; 72],
    }
}

#[test]
fn terrain_genesis_survives_restart_and_rejects_rebinding() {
    let path = std::env::temp_dir().join(format!(
        "maer-terrain-binding-{}-{}.sqlite",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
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
        assert_eq!(binding.parcels.len(), 25);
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
    let path =
        std::env::temp_dir().join(format!("maer-terrain-reject-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut source = terrain();
    source.land[1] = false;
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
