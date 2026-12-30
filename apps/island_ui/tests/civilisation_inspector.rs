use island_ui::civilisation_inspector::{
    build_lineage_tree, classify_provider_badge, sanitize_inspector_text,
    summarize_industry_and_town, ProviderBadgeKind,
};
use mk_island_api::{Economy, Estate, Land, Person, Stocks, World};

fn person(agent_id: &str, age_years: f64, provider: Option<&str>, parents: Vec<&str>) -> Person {
    Person {
        agent_id: agent_id.to_string(),
        alive: true,
        asleep: false,
        age_years,
        space: None,
        position_m: None,
        cell: Some((8, 9)),
        body_carbon_kg: Some(12.0),
        height_m: 1.72,
        physique: None,
        vocation: None,
        cognition_provider: provider.map(str::to_string),
        parent_ids: parents.into_iter().map(str::to_string).collect(),
    }
}

#[test]
fn civilisation_inspector_badges_lineage_and_industry_summaries_are_secret_free() {
    let gem_d = person("Gem-D", 30.0, None, vec![]);
    let gem_k = person("Gem-K", 29.0, None, vec![]);
    let child = person("Child-1", 4.0, Some("Native"), vec!["Gem-D", "Gem-K"]);
    let ext = person("Ext-1", 24.0, Some("External"), vec![]);

    assert_eq!(
        classify_provider_badge(&gem_d, None).kind,
        ProviderBadgeKind::Native
    );
    assert_eq!(
        classify_provider_badge(&ext, None).kind,
        ProviderBadgeKind::External
    );

    let scrubbed = sanitize_inspector_text("External Bearer topsecret-token-123");
    assert!(!scrubbed.contains("topsecret-token-123"));
    assert!(scrubbed.contains("[REDACTED]"));

    let tree = build_lineage_tree(
        &[gem_d.clone(), gem_k.clone(), child.clone(), ext],
        None,
        &[],
    );
    let child_node = tree
        .iter()
        .find(|n| n.agent_id == "Child-1")
        .expect("child node");
    assert!(child_node.parents.contains(&"Gem-D".to_string()));
    assert!(child_node.parents.contains(&"Gem-K".to_string()));

    let world = World {
        running: true,
        land: Land {
            trees: 100,
            patch_carbon_kgc: 1000.0,
            island_biomass_kgc: 50_000.0,
            ..Default::default()
        },
        estate: Estate {
            battery_charge_kwh: 12.0,
            battery_capacity_kwh: 24.0,
            fuel_litres: 50.0,
            ..Default::default()
        },
        stocks: Stocks {
            audits_closed: 120,
            food_shortfalls: 0,
            water_shortfalls: 0,
            material_water_kg: 500.0,
            ..Default::default()
        },
        people: vec![gem_d, gem_k, child],
        economy_at_tick: 120,
        ..Default::default()
    };
    let economy = Economy {
        resource_nodes: 0,
        events: vec![],
        structures: vec![],
    };
    let summaries = summarize_industry_and_town(&world, &economy, &[]);
    assert_eq!(summaries.len(), 7);
}
