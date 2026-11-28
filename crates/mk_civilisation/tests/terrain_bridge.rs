use mk_civilisation::{Error, Position, TerrainOverlay, World};
use mk_island_api::Terrain;

fn terrain() -> Terrain {
    Terrain {
        rows: 8,
        cols: 9,
        cell_size_m: 100.0,
        elevation_m: (0..72).map(|v| v as f32).collect(),
        land: vec![true; 72],
    }
}

#[test]
fn maps_parcels_to_canonical_terrain_coordinates() {
    let t = terrain();
    let w = World::new(10000, 1000);
    let overlay = TerrainOverlay::from_bytes(&t.encode(), 1, 2, &w).unwrap();
    assert_eq!(overlay.parcels.len(), 25);
    let p = overlay
        .parcels
        .iter()
        .find(|p| p.parcel.position == Position { x: 2, y: 1 })
        .unwrap();
    assert_eq!((p.row, p.col), (2, 4));
    assert_eq!((p.east_m, p.north_m), (450.0, 250.0));
    assert_eq!(p.elevation_m, 22.0);
}

#[test]
fn rejects_sea_out_of_bounds_and_bad_geometry() {
    let w = World::new(10000, 1000);
    let mut t = terrain();
    assert!(TerrainOverlay::from_bytes(&t.encode(), 4, 2, &w).is_err());
    t.land[11] = false;
    assert!(matches!(
        TerrainOverlay::from_bytes(&t.encode(), 1, 2, &w),
        Err(Error::Forbidden)
    ));
    t.land[11] = true;
    t.cell_size_m = 0.0;
    assert!(TerrainOverlay::from_bytes(&t.encode(), 1, 2, &w).is_err());
    assert!(TerrainOverlay::from_bytes(b"bad", 0, 0, &w).is_err());
}
