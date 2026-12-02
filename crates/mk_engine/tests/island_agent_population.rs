use mk_core::canon::CanonLocked;
use mk_engine::regional::life::IslandLife;
use mk_island::{IslandProfile, IslandScenario};
use std::path::Path;
use std::sync::Arc;

#[test]
fn regional_island_advances_and_restores_without_human_bootstrap() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/island");
    let canon = Arc::new(CanonLocked::load(&fixtures.join("canon.json")).unwrap());
    let mut scenario = IslandScenario::load(&fixtures.join("default_scenario.json")).unwrap();
    scenario.profile = IslandProfile::test_small();
    scenario.seed = [0; 32];
    scenario.seed[0] = 16;
    scenario.spin_up_years = 0;
    scenario.estate_patch.tree_cap = 50;
    scenario.founders_enabled = false;

    let mut life = IslandLife::bootstrap(scenario.clone(), canon.clone()).unwrap();
    assert_eq!(life.humans.registry.count(), 0);
    assert!(life.positions.0.is_empty());
    assert!(life.town_cell.is_none());
    assert!(!life.resources.as_ref().unwrap().sites().is_empty());
    life.advance(60).unwrap();
    assert_eq!(life.sim_time_s, 60);

    let mut restored = IslandLife::restore(canon.clone(), life.snapshot()).unwrap();
    restored.advance(60).unwrap();
    assert_eq!(restored.sim_time_s, 120);
    assert_eq!(restored.humans.registry.count(), 0);
    assert!(restored.town_cell.is_none());

    scenario.founders_enabled = true;
    let legacy = IslandLife::bootstrap(scenario, canon).unwrap();
    assert!(legacy.humans.registry.get_human("Gem-D").is_some());
    assert_eq!(
        legacy.physical.geophysics.land_mask.data(),
        restored.physical.geophysics.land_mask.data()
    );
}
