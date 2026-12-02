use mk_civilisation::{Position, Store, StoreError};
use mk_island_api::Terrain;

#[test]
fn connection_opened_before_binding_must_reopen_before_provisioning() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let mut stale = Store::open(&path, 10_000, 1_000).unwrap();
    let bytes = Terrain {
        rows: 6,
        cols: 6,
        cell_size_m: 2_000.0,
        elevation_m: vec![50.0; 36],
        land: vec![true; 36],
    }
    .encode();
    let mut bound = Store::open_with_terrain(&path, 10_000, 1_000, &bytes, 1, 1).unwrap();

    assert!(matches!(stale.refresh(), Err(StoreError::Conflict)));
    assert!(matches!(
        stale.provision("operator", "agent"),
        Err(StoreError::Conflict)
    ));
    bound.refresh().unwrap();
    assert!(bound.world().citizens().is_empty());
    assert_eq!(bound.world().treasury(), 10_000);

    let mut reopened = Store::open(&path, 10_000, 1_000).unwrap();
    let token = reopened.provision("operator", "agent").unwrap();
    let view = bound.agent_view(&token).unwrap();
    assert_eq!(view.physical.position, Position { x: 3, y: 3 });
    assert_eq!(view.balance, 1_000);
}
