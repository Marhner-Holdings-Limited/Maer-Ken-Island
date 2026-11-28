use mk_civilisation::{AgentAction, Error, Position, Resource, Store, StoreError, World};

#[test]
fn land_resources_and_buildings_obey_ownership_and_material_costs() {
    let mut w = World::new(10_000, 1_000);
    w.admit("a", "alice").unwrap();
    w.admit("b", "bob").unwrap();
    let forest = Position { x: 1, y: 0 };
    let quarry = Position { x: 2, y: 0 };
    let plot = Position { x: 2, y: 1 };
    assert_eq!(w.move_to("alice", plot), Err(Error::Invalid));
    assert_eq!(w.buy_land("alice"), Err(Error::Forbidden));
    w.move_to("alice", forest).unwrap();
    w.harvest("alice", Resource::Timber, 10).unwrap();
    w.move_to("bob", forest).unwrap();
    w.move_to("alice", quarry).unwrap();
    w.harvest("alice", Resource::Stone, 5).unwrap();
    w.move_to("alice", plot).unwrap();
    assert_eq!(w.build("alice"), Err(Error::Forbidden));
    w.buy_land("alice").unwrap();
    assert_eq!(w.balance("alice"), Some(800));
    w.move_to("bob", quarry).unwrap();
    w.move_to("bob", plot).unwrap();
    assert_eq!(w.buy_land("bob"), Err(Error::Duplicate));
    assert_eq!(w.build("bob"), Err(Error::Forbidden));
    w.build("alice").unwrap();
    assert_eq!(w.build("alice"), Err(Error::Duplicate));
    assert_eq!(w.physical_view("alice").unwrap().inventory.timber, 0);
    assert_eq!(w.physical_view("alice").unwrap().inventory.stone, 0);
    assert_eq!(
        w.parcels()
            .iter()
            .find(|p| p.position == plot)
            .unwrap()
            .building
            .as_deref(),
        Some("workshop")
    );
    assert!(w.conserved());
    assert!(w.materials_conserved());
}

#[test]
fn two_agents_share_materials_and_restart_with_persistent_construction() {
    let d = std::env::temp_dir().join(format!("maer-physical-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&d);
    let (a, b);
    {
        let mut s = Store::open(&d, 10_000, 1_000).unwrap();
        a = s.provision("owner-a", "alice").unwrap();
        b = s.provision("owner-b", "bob").unwrap();
        let forest = Position { x: 1, y: 0 };
        let quarry = Position { x: 2, y: 0 };
        let plot = Position { x: 2, y: 1 };
        s.agent_execute(&a, "1", AgentAction::Move { position: forest })
            .unwrap();
        s.agent_execute(
            &a,
            "2",
            AgentAction::Harvest {
                resource: Resource::Timber,
                amount: 10,
            },
        )
        .unwrap();
        assert!(matches!(
            s.agent_execute(
                &a,
                "3",
                AgentAction::GiveMaterial {
                    to: "bob".into(),
                    resource: Resource::Timber,
                    amount: 10
                }
            ),
            Err(StoreError::Domain(Error::Forbidden))
        ));
        s.agent_execute(&b, "1", AgentAction::Move { position: forest })
            .unwrap();
        s.agent_execute(
            &a,
            "3",
            AgentAction::GiveMaterial {
                to: "bob".into(),
                resource: Resource::Timber,
                amount: 10,
            },
        )
        .unwrap();
        s.agent_execute(&b, "2", AgentAction::Move { position: quarry })
            .unwrap();
        s.agent_execute(
            &b,
            "3",
            AgentAction::Harvest {
                resource: Resource::Stone,
                amount: 5,
            },
        )
        .unwrap();
        s.agent_execute(&b, "4", AgentAction::Move { position: plot })
            .unwrap();
        s.agent_execute(&b, "5", AgentAction::BuyLand).unwrap();
        s.agent_execute(&b, "6", AgentAction::Build).unwrap();
    }
    let mut s = Store::open(&d, 10_000, 1_000).unwrap();
    s.agent_execute(&b, "6", AgentAction::Build).unwrap();
    let view = s.agent_view(&b).unwrap();
    assert_eq!(view.physical.position, Position { x: 2, y: 1 });
    assert_eq!(view.balance, 800);
    assert_eq!(view.physical.inventory.timber, 0);
    assert!(s
        .world()
        .parcels()
        .iter()
        .any(|p| p.owner.as_deref() == Some("bob") && p.building.is_some()));
    assert!(s.world().materials_conserved());
    drop(s);
    std::fs::remove_file(d).unwrap();
}

#[test]
fn extraction_is_finite_and_cannot_create_materials() {
    let mut w = World::new(1000, 100);
    w.admit("a", "alice").unwrap();
    w.move_to("alice", Position { x: 1, y: 0 }).unwrap();
    for _ in 0..10 {
        w.harvest("alice", Resource::Timber, 10).unwrap();
    }
    assert_eq!(
        w.harvest("alice", Resource::Timber, 1),
        Err(Error::Insufficient)
    );
    assert_eq!(
        w.harvest("alice", Resource::Stone, 1),
        Err(Error::Forbidden)
    );
    assert_eq!(w.harvest("alice", Resource::Timber, 0), Err(Error::Invalid));
    assert!(w.materials_conserved());
}
