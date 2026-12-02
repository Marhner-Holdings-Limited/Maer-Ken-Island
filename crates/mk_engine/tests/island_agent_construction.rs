use mk_core::canon::CanonLocked;
use mk_engine::regional::agent_construction::{CarryingState, ItemKind};
use mk_engine::regional::life::IslandLife;
use mk_engine::resource_economy::RecipeId;
use mk_island::{IslandProfile, IslandScenario};
use std::{path::Path, sync::Arc};

#[test]
fn agent_construction_consumes_native_materials_and_survives_restore() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/island");
    let canon = Arc::new(CanonLocked::load(&fixtures.join("canon.json")).unwrap());
    let mut scenario = IslandScenario::load(&fixtures.join("default_scenario.json")).unwrap();
    scenario.profile = IslandProfile::test_small();
    scenario.seed = [0; 32];
    scenario.seed[0] = 16;
    scenario.spin_up_years = 0;
    scenario.estate_patch.tree_cap = 50;
    scenario.founders_enabled = false;
    let mut life = IslandLife::bootstrap(scenario, canon.clone()).unwrap();
    let cell = life.placed.location;
    let mut supplies = CarryingState::new();
    supplies.add_container("materials", 64);
    let recipe = RecipeId::Workshop;
    assert!(life
        .build_agent_structure("agent-a", cell, recipe, &mut supplies)
        .is_err());
    let stock = [
        (ItemKind::Planks, 12),
        (ItemKind::Masonry, 8),
        (ItemKind::IronIngot, 4),
    ];
    for (kind, count) in stock {
        assert_eq!(supplies.add(kind, count), count);
    }
    let mask = &life.physical.geophysics.land_mask;
    let sea = (0..mask.nlat())
        .flat_map(|row| (0..mask.nlon()).map(move |col| (row, col)))
        .find(|&(row, col)| !*mask.get(row, col))
        .unwrap();
    assert!(life
        .build_agent_structure("agent-a", sea, recipe, &mut supplies)
        .is_err());
    assert!(life
        .build_agent_structure("agent-a", cell, RecipeId::Planks, &mut supplies)
        .is_err());
    assert!(life
        .build_agent_structure("agent-a", cell, RecipeId::StoneHouse, &mut supplies)
        .is_err());
    assert!(life.economy.structures.is_empty());
    assert!(life.economy.events.is_empty());
    for (kind, count) in stock {
        assert_eq!(supplies.count(kind), count);
    }

    let id = life
        .build_agent_structure("agent-a", cell, recipe, &mut supplies)
        .unwrap();
    for (kind, count) in stock {
        assert_eq!(supplies.count(kind), 0);
        assert_eq!(supplies.add(kind, count), count);
    }
    assert!(life
        .build_agent_structure("agent-b", cell, recipe, &mut supplies)
        .is_err());
    for (kind, count) in stock {
        assert_eq!(supplies.count(kind), count);
    }

    let restored = IslandLife::restore(canon, life.snapshot()).unwrap();
    assert_eq!(restored.economy.structures.len(), 1);
    let built = &restored.economy.structures[0];
    assert_eq!(
        (built.id, built.recipe, built.material_cost),
        (id, recipe, 24)
    );
    assert_eq!(
        (built.position.row as usize, built.position.col as usize),
        cell
    );
    assert_eq!(restored.economy.events.len(), 1);
    assert_eq!(restored.economy.events[0].agent_id, "agent-a");
}
