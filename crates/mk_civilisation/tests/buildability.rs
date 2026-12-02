use mk_civilisation::{Error, Position, World};
use mk_island_api::Terrain;
use std::sync::Arc;

fn world(steep: bool) -> World {
    let mut terrain = Terrain {
        rows: 5,
        cols: 6,
        cell_size_m: 2_000.0,
        elevation_m: vec![50.0; 30],
        land: vec![true; 30],
    };
    for row in 0..5 {
        terrain.land[row * 6 + 5] = false;
        terrain.elevation_m[row * 6 + 5] = -2_000.0;
    }
    if steep {
        terrain.elevation_m[2 * 6 + 3] = 850.0;
    }
    let mut world = World::new_on_terrain(10_000, 1_000, Arc::new(terrain), 0, 0).unwrap();
    world.admit("operator", "citizen").unwrap();
    world
}

#[test]
fn steep_ground_is_refused_before_the_material_check() {
    let mut world = world(true);
    world.buy_land("citizen").unwrap();
    assert_eq!(world.build("citizen"), Err(Error::Forbidden));
    assert!(world.parcels()[0].building.is_none());
    assert!(world.materials_conserved());
}

#[test]
fn coastal_ground_can_pass_slope_validation() {
    let mut world = world(false);
    for x in 3..=4 {
        world.move_to("citizen", Position { x, y: 2 }).unwrap();
    }
    world.buy_land("citizen").unwrap();
    assert_eq!(world.build("citizen"), Err(Error::Insufficient));
}
