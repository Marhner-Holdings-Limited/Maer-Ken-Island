//! Bounded SQLite snapshot and incremental replay tests (`DETR-03`).
use mk_civilisation::{Command, Position, Resource, Store, StoreError, World};
use rusqlite::Connection;
use std::path::Path;
use tempfile::tempdir;

fn copy_store_without_snapshots(src: &Path, dst: &Path) {
    let conn = Connection::open(src).expect("open source sqlite");
    let dst_str = dst.to_str().expect("utf8 dst path");
    conn.execute("VACUUM INTO ?1", [dst_str])
        .expect("vacuum into fresh copy");
    drop(conn);

    let fresh_conn = Connection::open(dst).expect("open copied sqlite");
    fresh_conn
        .execute("DELETE FROM world_snapshots", [])
        .expect("clear world_snapshots for full replay");
}

fn assert_worlds_equivalent(actual: &World, expected: &World, citizens: &[&str], job_ids: &[&str]) {
    assert_eq!(actual.citizens(), expected.citizens());
    for &citizen in citizens {
        assert_eq!(actual.balance(citizen), expected.balance(citizen));
        assert_eq!(
            actual.physical_view(citizen),
            expected.physical_view(citizen)
        );
        assert_eq!(
            actual.businesses_for(citizen),
            expected.businesses_for(citizen)
        );
        assert_eq!(
            actual.business_invitations_for(citizen),
            expected.business_invitations_for(citizen)
        );
        assert_eq!(
            actual.governance_for(citizen),
            expected.governance_for(citizen)
        );
    }
    assert_eq!(actual.treasury(), expected.treasury());
    assert_eq!(actual.open_jobs(), expected.open_jobs());
    for &job_id in job_ids {
        assert_eq!(actual.job(job_id), expected.job(job_id));
    }
    assert_eq!(actual.parcels(), expected.parcels());
    assert_eq!(actual.open_offers(), expected.open_offers());
    assert_eq!(actual.conserved(), expected.conserved());
    assert!(actual.conserved());
    assert_eq!(actual.materials_conserved(), expected.materials_conserved());
    assert!(actual.materials_conserved());
    assert_eq!(
        actual.has_authoritative_terrain(),
        expected.has_authoritative_terrain()
    );
    assert_eq!(
        serde_json::to_value(actual).expect("serialize actual world"),
        serde_json::to_value(expected).expect("serialize expected world")
    );
}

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
fn checkpoint_at_seq_zero_does_not_block_terrain_binding() {
    let dir = tempdir().expect("tempdir");
    let terrain = mk_island_api::Terrain {
        rows: 5,
        cols: 5,
        cell_size_m: 2_000.0,
        elevation_m: vec![12.0; 25],
        land: vec![true; 25],
    };
    let terrain_bytes = terrain.encode();

    // Calling checkpoint() on an empty store must not persist an unbound seq=0
    // snapshot or prevent subsequent terrain binding.
    let db_path = dir.path().join("empty-checkpoint.db");
    {
        let mut store = Store::open(&db_path, 10_000, 1_000).expect("open unbound");
        assert_eq!(store.checkpoint().expect("checkpoint at seq 0"), 0);
        assert_eq!(store.snapshot_seq().expect("snapshot_seq"), None);
    }
    {
        let mut bound = Store::open_with_terrain(&db_path, 10_000, 1_000, &terrain_bytes, 0, 0)
            .expect("open_with_terrain after empty checkpoint");
        assert!(bound.world().has_authoritative_terrain());
        assert!(bound.terrain_overlay().is_some());
        bound
            .execute(
                "admit-alice",
                Command::Admit {
                    owner: "op-1".into(),
                    agent: "alice".into(),
                },
            )
            .expect("admit alice");
        assert_eq!(bound.checkpoint().expect("checkpoint at seq 1"), 1);
        assert_eq!(bound.snapshot_seq().expect("snapshot_seq"), Some(1));
    }

    // Even if a pre-existing database contains an unbound seq=0 snapshot row
    // with zero commands, open_with_terrain clears it atomically when binding.
    let legacy_db = dir.path().join("legacy-seq0.db");
    {
        let _ = Store::open(&legacy_db, 10_000, 1_000).expect("init legacy db");
    }
    {
        let conn = Connection::open(&legacy_db).expect("raw sqlite");
        let empty_world = serde_json::to_string(&World::new(10_000, 1_000)).unwrap();
        conn.execute(
            "INSERT INTO world_snapshots(seq, world_json, terrain_bound) VALUES(0, ?1, 0)",
            [empty_world],
        )
        .expect("insert legacy seq=0 unbound snapshot");
    }
    let mut bound_legacy =
        Store::open_with_terrain(&legacy_db, 10_000, 1_000, &terrain_bytes, 0, 0)
            .expect("open_with_terrain clears seq=0 unbound snapshot");
    assert!(bound_legacy.world().has_authoritative_terrain());
    assert_eq!(bound_legacy.snapshot_seq().expect("snapshot_seq"), None);
    bound_legacy
        .execute(
            "admit-bob",
            Command::Admit {
                owner: "op-2".into(),
                agent: "bob".into(),
            },
        )
        .expect("execute after binding");
    let reopened = Store::open(&legacy_db, 10_000, 1_000).expect("reopen legacy");
    assert_eq!(reopened.world().balance("bob"), Some(1_000));
}

#[test]
fn bounded_snapshot_payload_and_full_state_equivalence() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("full-state.db");
    let fresh_path = dir.path().join("full-state-fresh.db");

    let mut store = Store::open(&db_path, 1_000_000, 1_000).expect("open store");
    let setup_commands = vec![
        (
            "cmd-01",
            Command::Admit {
                owner: "op-a".into(),
                agent: "alice".into(),
            },
        ),
        (
            "cmd-02",
            Command::Admit {
                owner: "op-b".into(),
                agent: "bob".into(),
            },
        ),
        (
            "cmd-03",
            Command::Admit {
                owner: "op-c".into(),
                agent: "carol".into(),
            },
        ),
        (
            "cmd-04",
            Command::Move {
                actor: "alice".into(),
                position: Position { x: 1, y: 0 },
            },
        ),
        (
            "cmd-05",
            Command::Harvest {
                actor: "alice".into(),
                resource: Resource::Timber,
                amount: 10,
            },
        ),
        (
            "cmd-06",
            Command::Harvest {
                actor: "alice".into(),
                resource: Resource::Timber,
                amount: 10,
            },
        ),
        (
            "cmd-07",
            Command::Move {
                actor: "bob".into(),
                position: Position { x: 1, y: 0 },
            },
        ),
        (
            "cmd-08",
            Command::GiveMaterial {
                actor: "alice".into(),
                to: "bob".into(),
                resource: Resource::Timber,
                amount: 10,
            },
        ),
        (
            "cmd-09",
            Command::Move {
                actor: "bob".into(),
                position: Position { x: 2, y: 0 },
            },
        ),
        (
            "cmd-10",
            Command::Harvest {
                actor: "bob".into(),
                resource: Resource::Stone,
                amount: 5,
            },
        ),
        (
            "cmd-11",
            Command::Move {
                actor: "bob".into(),
                position: Position { x: 2, y: 1 },
            },
        ),
        (
            "cmd-12",
            Command::BuyLand {
                actor: "bob".into(),
            },
        ),
        (
            "cmd-13",
            Command::Build {
                actor: "bob".into(),
            },
        ),
        (
            "cmd-14",
            Command::Move {
                actor: "alice".into(),
                position: Position { x: 2, y: 0 },
            },
        ),
        (
            "cmd-15",
            Command::Move {
                actor: "alice".into(),
                position: Position { x: 2, y: 1 },
            },
        ),
        (
            "cmd-16",
            Command::ListMaterial {
                actor: "alice".into(),
                offer: "offer-sold".into(),
                resource: Resource::Timber,
                amount: 4,
                price: 50,
            },
        ),
        (
            "cmd-17",
            Command::BuyOffer {
                actor: "bob".into(),
                offer: "offer-sold".into(),
            },
        ),
        (
            "cmd-18",
            Command::ListMaterial {
                actor: "alice".into(),
                offer: "offer-cancel".into(),
                resource: Resource::Timber,
                amount: 2,
                price: 20,
            },
        ),
        (
            "cmd-19",
            Command::CancelOffer {
                actor: "alice".into(),
                offer: "offer-cancel".into(),
            },
        ),
        (
            "cmd-20",
            Command::ListMaterial {
                actor: "alice".into(),
                offer: "offer-open".into(),
                resource: Resource::Timber,
                amount: 3,
                price: 30,
            },
        ),
        (
            "cmd-21",
            Command::PostJob {
                employer: "alice".into(),
                job: "job-settled".into(),
                reward: 100,
            },
        ),
        (
            "cmd-22",
            Command::ClaimJob {
                worker: "bob".into(),
                job: "job-settled".into(),
            },
        ),
        (
            "cmd-23",
            Command::SettleJob {
                employer: "alice".into(),
                job: "job-settled".into(),
            },
        ),
        (
            "cmd-24",
            Command::PostJob {
                employer: "alice".into(),
                job: "job-claimed".into(),
                reward: 80,
            },
        ),
        (
            "cmd-25",
            Command::ClaimJob {
                worker: "carol".into(),
                job: "job-claimed".into(),
            },
        ),
        (
            "cmd-26",
            Command::PostJob {
                employer: "bob".into(),
                job: "job-open".into(),
                reward: 60,
            },
        ),
        (
            "cmd-27",
            Command::RegisterBusiness {
                actor: "alice".into(),
                business: "guild".into(),
            },
        ),
        (
            "cmd-28",
            Command::InviteBusinessMember {
                actor: "alice".into(),
                business: "guild".into(),
                member: "bob".into(),
            },
        ),
        (
            "cmd-29",
            Command::JoinBusiness {
                actor: "bob".into(),
                business: "guild".into(),
            },
        ),
        (
            "cmd-30",
            Command::InviteBusinessMember {
                actor: "alice".into(),
                business: "guild".into(),
                member: "carol".into(),
            },
        ),
        (
            "cmd-31",
            Command::FundBusiness {
                actor: "alice".into(),
                business: "guild".into(),
                amount: 300,
            },
        ),
        (
            "cmd-32",
            Command::PayBusinessMember {
                actor: "alice".into(),
                business: "guild".into(),
                to: "bob".into(),
                amount: 120,
            },
        ),
        (
            "cmd-33",
            Command::ProposeTransferTax {
                actor: "alice".into(),
                proposal: "tax-law".into(),
                basis_points: 250,
            },
        ),
        (
            "cmd-34",
            Command::VoteTransferTax {
                actor: "alice".into(),
                proposal: "tax-law".into(),
                approve: true,
            },
        ),
        (
            "cmd-35",
            Command::VoteTransferTax {
                actor: "bob".into(),
                proposal: "tax-law".into(),
                approve: true,
            },
        ),
        (
            "cmd-36",
            Command::ProposeTransferTax {
                actor: "carol".into(),
                proposal: "tax-next".into(),
                basis_points: 300,
            },
        ),
    ];

    for (id, cmd) in setup_commands {
        store.execute(id, cmd).expect("setup command");
    }

    // Advance to seq = 64 and capture the first snapshot payload before retention prunes it.
    for seq in 37..=64u64 {
        let (from, to) = if seq % 2 == 1 {
            ("alice", "bob")
        } else {
            ("bob", "alice")
        };
        store
            .execute(
                &format!("xfer-{seq}"),
                Command::Transfer {
                    from: from.into(),
                    to: to.into(),
                    amount: 40,
                },
            )
            .expect("transfer");
    }

    let conn = Connection::open(&db_path).expect("raw sqlite");
    let snap_64: String = conn
        .query_row(
            "SELECT world_json FROM world_snapshots WHERE seq = 64",
            [],
            |r| r.get(0),
        )
        .expect("snapshot 64");
    drop(conn);

    // Advance through seq = 128 and seq = 192 with repeated transfers.
    for seq in 65..=192u64 {
        let (from, to) = if seq % 2 == 1 {
            ("alice", "bob")
        } else {
            ("bob", "alice")
        };
        store
            .execute(
                &format!("xfer-{seq}"),
                Command::Transfer {
                    from: from.into(),
                    to: to.into(),
                    amount: 40,
                },
            )
            .expect("transfer");
    }

    let conn = Connection::open(&db_path).expect("raw sqlite");
    let snap_192: String = conn
        .query_row(
            "SELECT world_json FROM world_snapshots WHERE seq = 192",
            [],
            |r| r.get(0),
        )
        .expect("snapshot 192");
    let retained_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM world_snapshots", [], |r| r.get(0))
        .expect("retained snapshot count");
    drop(conn);
    assert_eq!(retained_count, 2);
    assert!(
        !snap_64.contains("\"journal\"") && !snap_192.contains("\"journal\""),
        "world_snapshots must not serialize O(N) journal entries"
    );
    assert_eq!(
        snap_192.len(),
        snap_64.len(),
        "repeated transfers must not grow snapshot payload size"
    );

    // Apply tail commands after snapshot 192.
    let tail_commands = vec![
        (
            "tail-193",
            Command::Transfer {
                from: "alice".into(),
                to: "carol".into(),
                amount: 40,
            },
        ),
        (
            "tail-194",
            Command::Transfer {
                from: "carol".into(),
                to: "bob".into(),
                amount: 40,
            },
        ),
        (
            "tail-195",
            Command::Move {
                actor: "carol".into(),
                position: Position { x: 0, y: 1 },
            },
        ),
        (
            "tail-196",
            Command::VoteTransferTax {
                actor: "bob".into(),
                proposal: "tax-next".into(),
                approve: false,
            },
        ),
        (
            "tail-197",
            Command::FundBusiness {
                actor: "bob".into(),
                business: "guild".into(),
                amount: 50,
            },
        ),
        (
            "tail-198",
            Command::ListMaterial {
                actor: "bob".into(),
                offer: "offer-bob".into(),
                resource: Resource::Timber,
                amount: 2,
                price: 25,
            },
        ),
    ];
    for (id, cmd) in tail_commands {
        store.execute(id, cmd).expect("tail command");
    }
    drop(store);

    copy_store_without_snapshots(&db_path, &fresh_path);

    let reopened = Store::open(&db_path, 1_000_000, 1_000).expect("reopen snapshot+tail");
    let fresh = Store::open(&fresh_path, 1_000_000, 1_000).expect("fresh full replay");
    assert_eq!(
        reopened.snapshot_seq().expect("reopened snapshot"),
        Some(192)
    );
    assert_eq!(fresh.snapshot_seq().expect("fresh snapshot"), None);
    assert_worlds_equivalent(
        reopened.world(),
        fresh.world(),
        &["alice", "bob", "carol"],
        &["job-settled", "job-claimed", "job-open"],
    );

    // Terrain-bound snapshot+tail vs fresh full replay equivalence.
    let terrain_db = dir.path().join("terrain-full-state.db");
    let terrain_fresh = dir.path().join("terrain-full-state-fresh.db");
    let terrain = mk_island_api::Terrain {
        rows: 5,
        cols: 5,
        cell_size_m: 2_000.0,
        elevation_m: vec![12.0; 25],
        land: vec![true; 25],
    };
    let terrain_bytes = terrain.encode();
    let mut terrain_store =
        Store::open_with_terrain(&terrain_db, 1_000_000, 1_000, &terrain_bytes, 0, 0)
            .expect("open_with_terrain");
    for (id, cmd) in [
        (
            "t-01",
            Command::Admit {
                owner: "op-1".into(),
                agent: "alice".into(),
            },
        ),
        (
            "t-02",
            Command::Admit {
                owner: "op-2".into(),
                agent: "bob".into(),
            },
        ),
        (
            "t-03",
            Command::Move {
                actor: "alice".into(),
                position: Position { x: 3, y: 2 },
            },
        ),
        (
            "t-04",
            Command::BuyLand {
                actor: "alice".into(),
            },
        ),
        (
            "t-05",
            Command::PostJob {
                employer: "alice".into(),
                job: "t-job".into(),
                reward: 50,
            },
        ),
        (
            "t-06",
            Command::ClaimJob {
                worker: "bob".into(),
                job: "t-job".into(),
            },
        ),
        (
            "t-07",
            Command::RegisterBusiness {
                actor: "alice".into(),
                business: "t-biz".into(),
            },
        ),
        (
            "t-08",
            Command::FundBusiness {
                actor: "alice".into(),
                business: "t-biz".into(),
                amount: 100,
            },
        ),
        (
            "t-09",
            Command::ProposeTransferTax {
                actor: "alice".into(),
                proposal: "t-tax".into(),
                basis_points: 200,
            },
        ),
        (
            "t-10",
            Command::VoteTransferTax {
                actor: "alice".into(),
                proposal: "t-tax".into(),
                approve: true,
            },
        ),
        (
            "t-11",
            Command::VoteTransferTax {
                actor: "bob".into(),
                proposal: "t-tax".into(),
                approve: true,
            },
        ),
    ] {
        terrain_store.execute(id, cmd).expect("terrain setup");
    }
    for seq in 12..=68u64 {
        let (from, to) = if seq % 2 == 0 {
            ("alice", "bob")
        } else {
            ("bob", "alice")
        };
        terrain_store
            .execute(
                &format!("t-xfer-{seq}"),
                Command::Transfer {
                    from: from.into(),
                    to: to.into(),
                    amount: 100,
                },
            )
            .expect("terrain transfer");
    }
    terrain_store
        .execute(
            "t-tail-move",
            Command::Move {
                actor: "bob".into(),
                position: Position { x: 2, y: 3 },
            },
        )
        .expect("tail move");
    terrain_store
        .execute(
            "t-tail-buy",
            Command::BuyLand {
                actor: "bob".into(),
            },
        )
        .expect("tail buy");
    drop(terrain_store);

    copy_store_without_snapshots(&terrain_db, &terrain_fresh);

    let reopened_t = Store::open(&terrain_db, 1_000_000, 1_000).expect("reopen terrain");
    let fresh_t = Store::open(&terrain_fresh, 1_000_000, 1_000).expect("fresh terrain");
    assert_eq!(reopened_t.snapshot_seq().expect("t snapshot"), Some(64));
    assert_eq!(fresh_t.snapshot_seq().expect("t fresh snapshot"), None);
    assert_worlds_equivalent(
        reopened_t.world(),
        fresh_t.world(),
        &["alice", "bob"],
        &["t-job"],
    );
    assert_eq!(
        serde_json::to_value(reopened_t.terrain_overlay()).unwrap(),
        serde_json::to_value(fresh_t.terrain_overlay()).unwrap()
    );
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
