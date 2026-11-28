use mk_civilisation::{AgentAction, Error, Position, Resource, Store, StoreError, World};

#[test]
fn escrow_reserves_materials_and_sale_is_atomic() {
    let mut w = World::new(10000, 1000);
    w.admit("a", "alice").unwrap();
    w.admit("b", "bob").unwrap();
    let forest = Position { x: 1, y: 0 };
    w.move_to("alice", forest).unwrap();
    w.harvest("alice", Resource::Timber, 10).unwrap();
    w.list_material("alice", "wood", Resource::Timber, 10, 1200)
        .unwrap();
    assert_eq!(w.physical_view("alice").unwrap().inventory.timber, 0);
    assert_eq!(w.open_offers().len(), 1);
    assert_eq!(w.buy_offer("bob", "wood"), Err(Error::Forbidden));
    w.move_to("bob", forest).unwrap();
    assert_eq!(w.buy_offer("bob", "wood"), Err(Error::Insufficient));
    assert_eq!(w.balance("alice"), Some(1000));
    assert_eq!(w.balance("bob"), Some(1000));
    assert_eq!(w.cancel_offer("bob", "wood"), Err(Error::Forbidden));
    w.cancel_offer("alice", "wood").unwrap();
    assert_eq!(w.physical_view("alice").unwrap().inventory.timber, 10);
    w.list_material("alice", "cheap", Resource::Timber, 10, 150)
        .unwrap();
    assert_eq!(w.buy_offer("alice", "cheap"), Err(Error::Forbidden));
    w.buy_offer("bob", "cheap").unwrap();
    assert_eq!(w.buy_offer("bob", "cheap"), Err(Error::State));
    assert_eq!(w.balance("alice"), Some(1150));
    assert_eq!(w.balance("bob"), Some(850));
    assert_eq!(w.physical_view("bob").unwrap().inventory.timber, 10);
    assert!(w.open_offers().is_empty());
    assert!(w.conserved() && w.materials_conserved());
}

#[test]
fn offers_and_sales_survive_restarts_and_retries() {
    let d = std::env::temp_dir().join(format!("maer-market-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&d);
    let (a, b);
    {
        let mut s = Store::open(&d, 10000, 1000).unwrap();
        a = s.provision("a", "alice").unwrap();
        b = s.provision("b", "bob").unwrap();
        let forest = Position { x: 1, y: 0 };
        s.agent_execute(&a, "1", AgentAction::Move { position: forest })
            .unwrap();
        s.agent_execute(&b, "1", AgentAction::Move { position: forest })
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
        s.agent_execute(
            &a,
            "3",
            AgentAction::ListMaterial {
                offer: "wood".into(),
                resource: Resource::Timber,
                amount: 10,
                price: 150,
            },
        )
        .unwrap();
    }
    let mut s = Store::open(&d, 10000, 1000).unwrap();
    assert_eq!(s.agent_view(&b).unwrap().open_offers.len(), 1);
    let buy = AgentAction::BuyOffer {
        offer: "wood".into(),
    };
    s.agent_execute(&b, "2", buy.clone()).unwrap();
    s.agent_execute(&b, "2", buy.clone()).unwrap();
    assert!(matches!(
        s.agent_execute(&b, "3", buy),
        Err(StoreError::Domain(Error::State))
    ));
    assert_eq!(s.agent_view(&b).unwrap().balance, 850);
    assert_eq!(s.agent_view(&a).unwrap().balance, 1150);
    assert!(s.world().materials_conserved());
    drop(s);
    std::fs::remove_file(d).unwrap();
}
