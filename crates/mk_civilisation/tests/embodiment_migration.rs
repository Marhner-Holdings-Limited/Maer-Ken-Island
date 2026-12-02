use mk_civilisation::{Error, PersistedEmbodimentBinding, Store, StoreError};
use rusqlite::Connection;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_db(name: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("mk_civ_{name}_{nanos}.sqlite"))
}

#[test]
fn existing_database_migrates_and_binds_identities_safely() {
    let path = temp_db("embodiment_migration");
    let _ = std::fs::remove_file(&path);

    // Simulate a pre-Gate-2 SQLite database containing only the original 4 tables.
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE genesis (id INTEGER PRIMARY KEY CHECK (id=1), version INTEGER NOT NULL, treasury TEXT NOT NULL, starter TEXT NOT NULL);
             CREATE TABLE commands (seq INTEGER PRIMARY KEY, command_id TEXT NOT NULL UNIQUE, payload TEXT NOT NULL);
             CREATE TABLE agent_credentials (agent TEXT PRIMARY KEY, token_hash TEXT NOT NULL UNIQUE, revoked INTEGER NOT NULL DEFAULT 0 CHECK(revoked IN (0,1)));
             CREATE TABLE terrain_binding (id INTEGER PRIMARY KEY CHECK(id=1), terrain BLOB NOT NULL, origin_row INTEGER NOT NULL CHECK(origin_row>=0), origin_col INTEGER NOT NULL CHECK(origin_col>=0), digest TEXT NOT NULL);
             INSERT INTO genesis VALUES(1, 1, '10000', '1000');",
        )
        .unwrap();
    }

    let mut store = Store::open(&path, 10_000, 1_000).expect("migrated store opens cleanly");
    let _tok_a = store.provision("owner-a", "acct-alpha").unwrap();
    let _tok_b = store.provision("owner-b", "acct-beta").unwrap();

    let scenario_digest =
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string();
    let binding_a = PersistedEmbodimentBinding {
        account_id: "acct-alpha".to_string(),
        inhabitant_id: "Aria".to_string(),
        scenario_digest: scenario_digest.clone(),
        provider_kind: "external.llm-v1".to_string(),
        lifecycle_state: "connected".to_string(),
        admitted_tick: 12,
        starter_grant_issued: true,
    };
    let binding_b = PersistedEmbodimentBinding {
        account_id: "acct-beta".to_string(),
        inhabitant_id: "Tane".to_string(),
        scenario_digest: scenario_digest.clone(),
        provider_kind: "external.llm-v1".to_string(),
        lifecycle_state: "connected".to_string(),
        admitted_tick: 14,
        starter_grant_issued: true,
    };

    store.bind_embodiment(&binding_a).unwrap();
    store.bind_embodiment(&binding_b).unwrap();

    // Idempotent reconnect re-bind succeeds without duplicating anything.
    store.bind_embodiment(&binding_a).unwrap();
    assert_eq!(store.list_embodiments().unwrap().len(), 2);

    // Cannot rebind acct-alpha to a different inhabitant or bind another account to Aria.
    let mut conflicting_a = binding_a.clone();
    conflicting_a.inhabitant_id = "SomeoneElse".to_string();
    assert!(matches!(
        store.bind_embodiment(&conflicting_a),
        Err(StoreError::Conflict)
    ));

    // Lifecycle transitions persist, and credential revocation revokes the binding too.
    store
        .update_embodiment_state("acct-alpha", "disconnected")
        .unwrap();
    assert_eq!(
        store
            .embodiment_for_account("acct-alpha")
            .unwrap()
            .unwrap()
            .lifecycle_state,
        "disconnected"
    );
    store
        .update_embodiment_state("acct-alpha", "connected")
        .unwrap();

    store.revoke("acct-alpha").unwrap();
    assert_eq!(
        store
            .embodiment_for_account("acct-alpha")
            .unwrap()
            .unwrap()
            .lifecycle_state,
        "revoked"
    );
    assert!(matches!(
        store.update_embodiment_state("acct-alpha", "connected"),
        Err(StoreError::Conflict)
    ));

    // Credential rotation on an active embodiment leaves the binding intact without duplication.
    let before_rotate = store.embodiment_for_account("acct-beta").unwrap().unwrap();
    let rotated_token = store.rotate_credential("acct-beta").unwrap();
    assert_eq!(rotated_token.len(), 64);
    let after_rotate = store.embodiment_for_account("acct-beta").unwrap().unwrap();
    assert_eq!(before_rotate, after_rotate);
    assert_eq!(store.list_embodiments().unwrap().len(), 2);

    // Protected founder IDs cannot be bound in embodiment_bindings (case-insensitive).
    for founder in ["Gem-D", "gem-k"] {
        let founder_binding = PersistedEmbodimentBinding {
            account_id: "acct-beta".to_string(),
            inhabitant_id: founder.to_string(),
            scenario_digest: scenario_digest.clone(),
            provider_kind: "external.llm-v1".to_string(),
            lifecycle_state: "connected".to_string(),
            admitted_tick: 15,
            starter_grant_issued: true,
        };
        assert!(matches!(
            store.bind_embodiment(&founder_binding),
            Err(StoreError::Domain(Error::Forbidden))
        ));
    }

    let _ = std::fs::remove_file(&path);
}
