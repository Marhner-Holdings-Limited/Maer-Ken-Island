use mk_civilisation::{AgentAction, Store, StoreError};
use std::process::Command;

#[test]
fn operator_rotation_changes_authentication_without_reissuing_citizenship() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("world.sqlite");
    let mut reader = Store::open(&db, 10_000, 1_000).unwrap();
    let old = reader.provision("operator", "alice").unwrap();
    let unrelated = reader.provision("other-operator", "bob").unwrap();
    let transfer = AgentAction::Transfer {
        to: "bob".into(),
        amount: 25,
    };
    reader
        .agent_execute(&old, "transfer", transfer.clone())
        .unwrap();
    let operator = |operation, agent| {
        Command::new(env!("CARGO_BIN_EXE_maer-gateway"))
            .arg(&db)
            .args(["10000", "1000", operation, agent])
            .output()
            .unwrap()
    };

    let rotation = operator("rotate", "alice");
    assert!(
        rotation.status.success(),
        "{}",
        String::from_utf8_lossy(&rotation.stderr)
    );
    let stdout = String::from_utf8(rotation.stdout).unwrap();
    let new = stdout.trim();
    assert_ne!(old, new);
    assert_eq!(new.len(), 64);
    assert!(matches!(
        reader.agent_view(&old),
        Err(StoreError::Unauthorized)
    ));
    assert!(matches!(
        reader.agent_execute(&old, "old-action", transfer.clone()),
        Err(StoreError::Unauthorized)
    ));
    reader.agent_execute(new, "transfer", transfer).unwrap();
    assert_eq!(reader.agent_view(new).unwrap().balance, 975);
    assert_eq!(reader.agent_view(&unrelated).unwrap().balance, 1025);
    let mut reopened = Store::open(&db, 10_000, 1_000).unwrap();
    assert_eq!(reopened.agent_view(new).unwrap().agent, "alice");
    assert_eq!(reopened.world().treasury(), 8_000);
    assert_eq!(reopened.world().journal().len(), 3);

    assert!(operator("revoke", "alice").status.success());
    assert!(matches!(
        reader.agent_view(new),
        Err(StoreError::Unauthorized)
    ));
    for agent in ["alice", "unknown"] {
        let refused = operator("rotate", agent);
        assert!(!refused.status.success());
        assert!(refused.stdout.is_empty());
    }
}

#[test]
fn self_service_rotation_and_revocation_preserve_body_and_record_audit() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("world.sqlite");
    let mut store = Store::open(&db, 10_000, 1_000).unwrap();
    let token = store.provision("operator", "carol").unwrap();
    store
        .bind_embodiment(&mk_civilisation::PersistedEmbodimentBinding {
            account_id: "carol".into(),
            inhabitant_id: "human-carol".into(),
            scenario_digest: "0".repeat(64),
            provider_kind: "external".into(),
            lifecycle_state: "connected".into(),
            admitted_tick: 10,
            starter_grant_issued: true,
        })
        .unwrap();

    let rotated = store.rotate_self_credential(&token).unwrap();
    assert_ne!(rotated, token);
    assert!(matches!(
        store.agent_view(&token),
        Err(StoreError::Unauthorized)
    ));
    assert_eq!(store.agent_view(&rotated).unwrap().balance, 1_000);
    // Rotation preserves the living biological embodiment binding.
    let binding = store.embodiment_for_account("carol").unwrap().unwrap();
    assert_eq!(binding.inhabitant_id, "human-carol");
    assert_eq!(binding.lifecycle_state, "connected");

    store.revoke_self_credential(&rotated).unwrap();
    assert!(matches!(
        store.agent_view(&rotated),
        Err(StoreError::Unauthorized)
    ));
    let binding_after = store.embodiment_for_account("carol").unwrap().unwrap();
    assert_eq!(binding_after.lifecycle_state, "revoked");
    assert_eq!(
        store.credential_audit_events("carol").unwrap(),
        vec!["rotate".to_string(), "revoke".to_string()]
    );
}

#[test]
fn concurrent_connections_cannot_rotate_or_revoke_same_token_twice() {
    use rusqlite::Connection;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("world.sqlite");
    let mut store_a = Store::open(&db, 10_000, 1_000).unwrap();
    let mut store_b = Store::open(&db, 10_000, 1_000).unwrap();

    let alice_token = store_a.provision("op-a", "alice").unwrap();
    let bob_token = store_a.provision("op-b", "bob").unwrap();

    // Hold a SQLite IMMEDIATE lock across a third connection so both Store
    // connections enter rotate_self_credential simultaneously and race on the
    // exact same token inside their write transactions.
    let blocker = Connection::open(&db).unwrap();
    blocker.busy_timeout(Duration::from_secs(5)).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE;").unwrap();

    let (res_a, res_b) = std::thread::scope(|s| {
        let a = s.spawn(|| store_a.rotate_self_credential(&alice_token));
        let b = s.spawn(|| store_b.rotate_self_credential(&alice_token));
        std::thread::sleep(Duration::from_millis(80));
        blocker.execute_batch("ROLLBACK;").unwrap();
        (a.join().unwrap(), b.join().unwrap())
    });

    let active_alice_token = match (res_a, res_b) {
        (Ok(new_tok), Err(StoreError::Unauthorized))
        | (Err(StoreError::Unauthorized), Ok(new_tok)) => new_tok,
        other => panic!("expected exactly one rotation to succeed, got {other:?}"),
    };
    assert_ne!(active_alice_token, alice_token);
    assert_eq!(
        store_a.credential_audit_events("alice").unwrap(),
        vec!["rotate".to_string()]
    );
    assert!(matches!(
        store_a.agent_view(&alice_token),
        Err(StoreError::Unauthorized)
    ));
    assert_eq!(
        store_b.agent_view(&active_alice_token).unwrap().agent,
        "alice"
    );

    // Race rotate_self_credential against revoke_self_credential on the same active token.
    blocker.execute_batch("BEGIN IMMEDIATE;").unwrap();
    let (rot_res, rev_res) = std::thread::scope(|s| {
        let a = s.spawn(|| store_a.rotate_self_credential(&active_alice_token));
        let b = s.spawn(|| store_b.revoke_self_credential(&active_alice_token));
        std::thread::sleep(Duration::from_millis(80));
        blocker.execute_batch("ROLLBACK;").unwrap();
        (a.join().unwrap(), b.join().unwrap())
    });

    match (rot_res, rev_res) {
        (Ok(rotated_again), Err(StoreError::Unauthorized)) => {
            assert_eq!(
                store_a.credential_audit_events("alice").unwrap(),
                vec!["rotate".to_string(), "rotate".to_string()]
            );
            assert!(matches!(
                store_b.agent_view(&active_alice_token),
                Err(StoreError::Unauthorized)
            ));
            assert_eq!(store_b.agent_view(&rotated_again).unwrap().agent, "alice");
        }
        (Err(StoreError::Unauthorized), Ok(())) => {
            assert_eq!(
                store_a.credential_audit_events("alice").unwrap(),
                vec!["rotate".to_string(), "revoke".to_string()]
            );
            assert!(matches!(
                store_a.agent_view(&active_alice_token),
                Err(StoreError::Unauthorized)
            ));
        }
        other => panic!("expected exactly one of rotate/revoke to win, got {other:?}"),
    }

    // Sequential interleaving across two open connections: once revoked on one
    // connection, the second connection cannot revoke or rotate with the stale token.
    assert_eq!(store_b.agent_view(&bob_token).unwrap().agent, "bob");
    store_a.revoke_self_credential(&bob_token).unwrap();
    assert!(matches!(
        store_b.revoke_self_credential(&bob_token),
        Err(StoreError::Unauthorized)
    ));
    assert!(matches!(
        store_b.rotate_self_credential(&bob_token),
        Err(StoreError::Unauthorized)
    ));
    assert_eq!(
        store_b.credential_audit_events("bob").unwrap(),
        vec!["revoke".to_string()]
    );
}

#[test]
fn regional_credentials_never_create_prototype_citizens_or_duplicate_grants() {
    use mk_civilisation::PersistedEmbodimentBinding;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("world.sqlite");
    let mut store = Store::open(&db, 10000, 1000).unwrap();
    let mut binding = PersistedEmbodimentBinding {
        account_id: "alice".into(),
        inhabitant_id: "body-a".into(),
        scenario_digest: "a".repeat(64),
        provider_kind: "external.llm-v1".into(),
        lifecycle_state: "connected".into(),
        admitted_tick: 15,
        starter_grant_issued: false,
    };
    let token = store.issue_participant(&binding).unwrap();
    assert!(store.issue_participant(&binding).is_err());
    binding.account_id = "bob".into();
    assert!(store.issue_participant(&binding).is_err());
    binding.inhabitant_id = "body-b".into();
    store.issue_participant(&binding).unwrap();
    drop(store);
    let mut restored = Store::open(&db, 10000, 1000).unwrap();
    assert_eq!(
        restored.participant_binding(&token).unwrap().inhabitant_id,
        "body-a"
    );
    assert!(restored
        .agent_execute(
            &token,
            "trade",
            AgentAction::Transfer {
                to: "bob".into(),
                amount: 1
            }
        )
        .is_err());
    let fresh = restored.rotate_self_credential(&token).unwrap();
    assert!(restored.participant_binding(&token).is_err());
    assert_eq!(
        restored.participant_binding(&fresh).unwrap().account_id,
        "alice"
    );
    assert!(restored
        .revoked_participants(&binding.scenario_digest)
        .unwrap()
        .is_empty());
    restored.revoke_self_credential(&fresh).unwrap();
    restored.revoke("bob").unwrap();
    assert!(restored
        .revoked_participants(&"b".repeat(64))
        .unwrap()
        .is_empty());
    let revoked = restored
        .revoked_participants(&binding.scenario_digest)
        .unwrap();
    assert_eq!(revoked.len(), 2);
    assert_eq!(revoked[0].inhabitant_id, "body-a");
    assert_eq!(revoked[1].inhabitant_id, "body-b");
    assert!(restored.participant_binding(&fresh).is_err());
}

#[test]
fn legacy_credentials_cannot_command_the_region_before_ledger_freeze() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path().join("world.sqlite"), 10_000, 1_000).unwrap();
    let token = store.provision("owner", "alice").unwrap();
    store
        .bind_embodiment(&mk_civilisation::PersistedEmbodimentBinding {
            account_id: "alice".into(),
            inhabitant_id: "body-a".into(),
            scenario_digest: "a".repeat(64),
            provider_kind: "external.llm-v1".into(),
            lifecycle_state: "connected".into(),
            admitted_tick: 15,
            starter_grant_issued: true,
        })
        .unwrap();
    assert!(matches!(
        store.participant_binding(&token),
        Err(StoreError::Conflict)
    ));
}
