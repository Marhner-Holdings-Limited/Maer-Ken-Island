//! Bounded SQLite snapshot and incremental replay tests (`DETR-03`).
use mk_civilisation::{Command, Store, StoreError};
use rusqlite::Connection;
use tempfile::tempdir;

#[test]
fn store_creates_bounded_snapshots_and_matches_full_replay() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("world.db");
    let mut store = Store::open(&db_path, 1_000_000, 1_000).expect("open store");

    store
        .execute(
            "admit-alice",
            Command::Admit {
                owner: "op".into(),
                agent: "alice".into(),
            },
        )
        .expect("admit alice");
    store
        .execute(
            "admit-bob",
            Command::Admit {
                owner: "op-2".into(),
                agent: "bob".into(),
            },
        )
        .expect("admit bob");

    for i in 1..=66u64 {
        store
            .execute(
                &format!("tx-{i}"),
                Command::Transfer {
                    from: "alice".into(),
                    to: "bob".into(),
                    amount: 1,
                },
            )
            .expect("transfer");
    }

    // Command #64 triggered an automatic bounded snapshot.
    assert_eq!(store.snapshot_seq().expect("snapshot_seq"), Some(64));

    let expected_alice = store.world().balance("alice");
    let expected_bob = store.world().balance("bob");
    assert_eq!(expected_alice, Some(1_000 - 66));
    assert_eq!(expected_bob, Some(1_000 + 66));

    // Reopening replays only commands > 64 on top of the snapshot.
    let reopened = Store::open(&db_path, 1_000_000, 1_000).expect("reopen");
    assert_eq!(reopened.world().balance("alice"), expected_alice);
    assert_eq!(reopened.world().balance("bob"), expected_bob);
    assert!(reopened.world().conserved());

    // Explicit checkpoint advances snapshot_seq to 68 and retains at most 2 snapshots.
    let mut reopened = reopened;
    let seq = reopened.checkpoint().expect("checkpoint");
    assert_eq!(seq, 68);
    assert_eq!(reopened.snapshot_seq().expect("snapshot_seq"), Some(68));

    let conn = Connection::open(&db_path).expect("raw sqlite");
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM world_snapshots", [], |r| r.get(0))
        .expect("count");
    assert!(count <= 2);

    // Corrupting the latest snapshot fails closed rather than silently falling back.
    conn.execute(
        "UPDATE world_snapshots SET world_json = '{bad json' WHERE seq = 68",
        [],
    )
    .expect("corrupt snapshot");
    drop(conn);
    let err = match Store::open(&db_path, 1_000_000, 1_000) {
        Ok(_) => panic!("expected Corrupt error"),
        Err(err) => err,
    };
    assert!(matches!(err, StoreError::Corrupt));
}

#[test]
fn terrain_bound_store_creates_bounded_snapshots_and_matches_full_replay() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("terrain-world.db");
    let terrain = mk_island_api::Terrain {
        rows: 5,
        cols: 5,
        cell_size_m: 2_000.0,
        elevation_m: vec![12.0; 25],
        land: vec![true; 25],
    };
    let terrain_bytes = terrain.encode();
    let mut store = Store::open_with_terrain(&db_path, 1_000_000, 1_000, &terrain_bytes, 0, 0)
        .expect("open_with_terrain");

    store
        .execute(
            "admit-alice",
            Command::Admit {
                owner: "op-1".into(),
                agent: "alice".into(),
            },
        )
        .expect("admit alice");
    store
        .execute(
            "admit-bob",
            Command::Admit {
                owner: "op-2".into(),
                agent: "bob".into(),
            },
        )
        .expect("admit bob");

    for i in 1..=64u64 {
        store
            .execute(
                &format!("tx-{i}"),
                Command::Transfer {
                    from: "alice".into(),
                    to: "bob".into(),
                    amount: 1,
                },
            )
            .expect("transfer");
    }

    assert_eq!(store.snapshot_seq().expect("snapshot_seq"), Some(64));
    let reopened = Store::open(&db_path, 1_000_000, 1_000).expect("reopen");
    assert!(reopened.world().has_authoritative_terrain());
    assert!(reopened.terrain_overlay().is_some());
    assert_eq!(reopened.world().balance("alice"), Some(1_000 - 64));
    assert_eq!(reopened.world().balance("bob"), Some(1_000 + 64));
    assert!(reopened.world().conserved());
}

#[test]
fn gateway_commands_checkpoint_and_replay_without_duplicate_transfers() {
    use mk_civilisation::AgentAction;
    let dir = tempdir().unwrap();
    let path = dir.path().join("gateway.db");
    let mut store = Store::open(&path, 1_000_000, 1_000).unwrap();
    let token = store.provision("owner-a", "alice").unwrap();
    store.provision("owner-b", "bob").unwrap();
    for i in 1..=66 {
        store
            .agent_execute(
                &token,
                &format!("transfer-{i}"),
                AgentAction::Transfer {
                    to: "bob".into(),
                    amount: 1,
                },
            )
            .unwrap();
    }
    assert_eq!(store.snapshot_seq().unwrap(), Some(64));
    drop(store);
    let mut reopened = Store::open(&path, 1_000_000, 1_000).unwrap();
    reopened
        .agent_execute(
            &token,
            "transfer-66",
            AgentAction::Transfer {
                to: "bob".into(),
                amount: 1,
            },
        )
        .unwrap();
    assert_eq!(reopened.world().balance("alice"), Some(934));
    assert_eq!(reopened.world().balance("bob"), Some(1066));
    assert!(reopened.world().conserved());
}

#[test]
fn provisioning_alone_checkpoints_at_the_replay_boundary() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("provision.db");
    let mut store = Store::open(&path, 1_000_000, 1_000).unwrap();
    for i in 0..65 {
        store
            .provision(&format!("owner-{i}"), &format!("agent-{i}"))
            .unwrap();
    }
    assert_eq!(store.snapshot_seq().unwrap(), Some(64));
    drop(store);
    let reopened = Store::open(&path, 1_000_000, 1_000).unwrap();
    for i in 0..65 {
        assert_eq!(reopened.world().balance(&format!("agent-{i}")), Some(1_000));
    }
    assert!(reopened.world().conserved());
}

#[test]
fn snapshot_cannot_skip_beyond_the_journal() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("boundary.db");
    let mut store = Store::open(&path, 1_000_000, 1_000).unwrap();
    store.provision("owner", "alice").unwrap();
    assert_eq!(store.checkpoint().unwrap(), 1);
    drop(store);
    let conn = Connection::open(&path).unwrap();
    conn.execute("UPDATE world_snapshots SET seq = 100 WHERE seq = 1", [])
        .unwrap();
    drop(conn);
    assert!(matches!(
        Store::open(&path, 1_000_000, 1_000),
        Err(StoreError::Corrupt)
    ));
}
