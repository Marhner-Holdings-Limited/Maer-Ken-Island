use mk_civilisation::{Account, AgentAction, Error, Store, StoreError};

#[test]
fn votes_and_tax_replay_at_the_original_ledger_position() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("world.sqlite");
    let mut store = Store::open(&db, 10_000, 1_000).unwrap();
    let alice = store.provision("op-a", "alice").unwrap();
    let bob = store.provision("op-b", "bob").unwrap();
    let payment = AgentAction::Transfer {
        to: "bob".into(),
        amount: 200,
    };
    store
        .agent_execute(&alice, "before", payment.clone())
        .unwrap();
    for (id, basis_points) in [("levy", 500), ("rival", 200)] {
        store
            .agent_execute(
                &alice,
                id,
                AgentAction::ProposeTransferTax {
                    proposal: id.into(),
                    basis_points,
                },
            )
            .unwrap();
    }
    let carol = store.provision("op-c", "carol").unwrap();
    let vote = AgentAction::VoteTransferTax {
        proposal: "levy".into(),
        approve: true,
    };
    assert!(matches!(
        store.agent_execute(&carol, "late", vote.clone()),
        Err(StoreError::Domain(Error::Forbidden))
    ));
    store.agent_execute(&alice, "ballot", vote.clone()).unwrap();
    store.agent_execute(&bob, "ballot", vote).unwrap();
    assert!(matches!(
        store.agent_execute(
            &alice,
            "rival-ballot",
            AgentAction::VoteTransferTax {
                proposal: "rival".into(),
                approve: true,
            }
        ),
        Err(StoreError::Domain(Error::State))
    ));
    store
        .agent_execute(&alice, "after", payment.clone())
        .unwrap();
    drop(store);

    let mut store = Store::open(&db, 10_000, 1_000).unwrap();
    store.agent_execute(&alice, "after", payment).unwrap();
    let view = store.agent_view(&alice).unwrap();
    assert_eq!(view.balance, 590);
    assert_eq!(view.governance.transfer_tax_basis_points, 500);
    assert_eq!(view.governance.last_enacted.as_deref(), Some("levy"));
    assert!(view.governance.proposals.is_empty());
    assert_eq!(store.agent_view(&bob).unwrap().balance, 1_400);
    assert_eq!(store.world().treasury(), 7_010);
    assert!(store.world().conserved());
    let levy = store.world().journal().last().unwrap();
    assert_eq!(levy.debit, Account::Citizen("alice".into()));
    assert_eq!(levy.credit, Account::Treasury);
    assert_eq!(levy.amount, 10);
}

#[test]
fn a_rejected_vote_cannot_activate_policy() {
    let mut world = mk_civilisation::World::new(10_000, 1_000);
    world.admit("op-a", "alice").unwrap();
    world.admit("op-b", "bob").unwrap();
    assert_eq!(
        world.propose_transfer_tax("alice", "too-high", 1_001),
        Err(Error::Invalid)
    );
    world.propose_transfer_tax("alice", "levy", 500).unwrap();
    world.vote_transfer_tax("alice", "levy", false).unwrap();
    assert_eq!(
        world.vote_transfer_tax("bob", "levy", true),
        Err(Error::State)
    );
    let view = world.governance_for("bob");
    assert_eq!(view.transfer_tax_basis_points, 0);
    assert!(view.proposals.is_empty());
}
