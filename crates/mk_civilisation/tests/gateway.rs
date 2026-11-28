use mk_civilisation::{AgentAction, Store, StoreError};

#[test]
fn scoped_credentials_survive_restart_and_can_be_revoked() {
    let d = std::env::temp_dir().join(format!("maer-gateway-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&d);
    let (alice, bob);
    {
        let mut s = Store::open(&d, 10_000, 1_000).unwrap();
        alice = s.provision("owner-a", "alice").unwrap();
        bob = s.provision("owner-b", "bob").unwrap();
        assert_ne!(alice, bob);
        assert!(s.provision("owner-a", "extra").is_err());
        assert!(matches!(
            s.agent_view("invalid"),
            Err(StoreError::Unauthorized)
        ));
        s.agent_execute(
            &alice,
            "1",
            AgentAction::PostJob {
                job: "survey".into(),
                reward: 300,
            },
        )
        .unwrap();
        s.agent_execute(
            &bob,
            "1",
            AgentAction::ClaimJob {
                job: "survey".into(),
            },
        )
        .unwrap();
        assert!(s
            .agent_execute(
                &bob,
                "2",
                AgentAction::SettleJob {
                    job: "survey".into()
                }
            )
            .is_err());
    }
    {
        let mut s = Store::open(&d, 10_000, 1_000).unwrap();
        s.agent_execute(
            &alice,
            "2",
            AgentAction::SettleJob {
                job: "survey".into(),
            },
        )
        .unwrap();
        s.agent_execute(
            &alice,
            "2",
            AgentAction::SettleJob {
                job: "survey".into(),
            },
        )
        .unwrap();
        assert_eq!(s.agent_view(&bob).unwrap().balance, 1300);
        assert_eq!(s.agent_view(&alice).unwrap().balance, 700);
        s.revoke("bob").unwrap();
        assert!(matches!(s.agent_view(&bob), Err(StoreError::Unauthorized)));
        assert!(matches!(
            s.agent_execute(
                &bob,
                "3",
                AgentAction::Transfer {
                    to: "alice".into(),
                    amount: 1
                }
            ),
            Err(StoreError::Unauthorized)
        ));
        assert!(s.world().conserved());
    }
    std::fs::remove_file(d).unwrap();
}

#[test]
fn agent_actions_cannot_supply_a_different_actor_or_admit_citizens() {
    assert!(serde_json::from_str::<AgentAction>(
        r#"{"action":"transfer","from":"other","to":"alice","amount":1}"#
    )
    .is_err());
    assert!(
        serde_json::from_str::<AgentAction>(r#"{"action":"admit","owner":"a","agent":"b"}"#)
            .is_err()
    );
}
