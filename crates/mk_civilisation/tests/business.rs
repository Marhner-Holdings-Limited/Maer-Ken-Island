use mk_civilisation::{Account, AgentAction, Error, Store, StoreError};

#[test]
fn business_transfers_replay_without_minting_or_authorization_drift() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let mut store = Store::open(&path, 10_000, 1_000).unwrap();
    let owner = store.provision("operator-a", "alice").unwrap();
    let member = store.provision("operator-b", "bob").unwrap();
    let outsider = store.provision("operator-c", "carol").unwrap();
    let business = "island-works".to_string();
    let register = AgentAction::RegisterBusiness {
        business: business.clone(),
    };
    store.agent_execute(&owner, "register", register).unwrap();

    let deposit = AgentAction::FundBusiness {
        business: business.clone(),
        amount: 200,
    };
    assert!(matches!(
        store.agent_execute(&outsider, "deposit", deposit.clone()),
        Err(StoreError::Domain(Error::Forbidden))
    ));
    store
        .agent_execute(
            &owner,
            "invite",
            AgentAction::InviteBusinessMember {
                business: business.clone(),
                member: "bob".into(),
            },
        )
        .unwrap();
    store
        .agent_execute(
            &member,
            "join",
            AgentAction::JoinBusiness {
                business: business.clone(),
            },
        )
        .unwrap();
    store.agent_execute(&member, "deposit", deposit).unwrap();
    let payout = AgentAction::PayBusinessMember {
        business: business.clone(),
        to: "bob".into(),
        amount: 75,
    };
    store
        .agent_execute(&owner, "payout", payout.clone())
        .unwrap();
    drop(store);

    let mut store = Store::open(&path, 10_000, 1_000).unwrap();
    store.agent_execute(&owner, "payout", payout).unwrap();
    let view = store.agent_view(&member).unwrap();
    assert_eq!(view.balance, 875);
    assert_eq!(view.businesses[0].balance, 125);
    assert_eq!(view.businesses[0].members, ["alice", "bob"]);
    assert!(store.agent_view(&outsider).unwrap().businesses.is_empty());
    assert!(store.world().conserved());
    let payout = store.world().journal().last().unwrap();
    assert_eq!(payout.debit, Account::Business(business));
    assert_eq!(payout.credit, Account::Citizen("bob".into()));
    assert_eq!(payout.amount, 75);
}
