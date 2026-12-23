//! The island goes back to an earlier save and the gateway does not. What
//! each side still knows has to be brought together without a revoked token
//! working again or a balance reaching the wrong person.
use mk_civilisation::{LiveEmbodiment, LiveIsland, PersistedEmbodimentBinding, Store, StoreError};
use mk_island_api::Terrain;
use rusqlite::Connection;

const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn binding(account: &str, body: &str, tick: u64) -> PersistedEmbodimentBinding {
    PersistedEmbodimentBinding {
        account_id: account.into(),
        inhabitant_id: body.into(),
        scenario_digest: DIGEST.into(),
        provider_kind: "external.llm-v1".into(),
        lifecycle_state: "connected".into(),
        admitted_tick: tick,
        starter_grant_issued: false,
    }
}

fn island(people: &[(&str, &str, u64)], ledgers: &[&str]) -> LiveIsland {
    LiveIsland {
        scenario_digest: DIGEST.into(),
        embodiments: people
            .iter()
            .map(|(account, body, tick)| {
                (
                    account.to_string(),
                    LiveEmbodiment {
                        inhabitant_id: body.to_string(),
                        provider_kind: "external.llm-v1".into(),
                        admitted_tick: *tick,
                    },
                )
            })
            .collect(),
        reconciliations: ledgers.iter().map(|id| id.to_string()).collect(),
    }
}

fn store(dir: &tempfile::TempDir) -> Store {
    let terrain = Terrain {
        rows: 8,
        cols: 9,
        cell_size_m: 2_000.0,
        elevation_m: (1..=72).map(|n| n as f32).collect(),
        land: vec![true; 72],
    }
    .encode();
    Store::open_with_terrain(dir.path().join("w.sqlite"), 10_000, 1_000, &terrain, 0, 0).unwrap()
}

#[test]
fn people_admitted_again_with_swapped_bodies_keep_their_own_accounts() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = store(&dir);
    let alice = store
        .issue_participant(&binding("alice", "p-1", 5))
        .unwrap();
    let bob = store.issue_participant(&binding("bob", "p-2", 6)).unwrap();
    let alice_now = store.rotate_credential("alice").unwrap();

    let gone = island(&[], &[]);
    let plan = store.rollback_plan(&gone).unwrap();
    assert_eq!(plan.missing, ["alice", "bob"]);
    assert!(!plan.in_step());
    assert!(matches!(
        store.repair_after_rollback(&gone),
        Err(StoreError::Conflict)
    ));
    assert_eq!(
        store.participant_binding(&bob).unwrap(),
        binding("bob", "p-2", 6)
    );

    let back = island(&[("alice", "p-2", 3), ("bob", "p-1", 2)], &[]);
    assert_eq!(store.rollback_plan(&back).unwrap().relink, ["alice", "bob"]);
    store.repair_after_rollback(&back).unwrap();
    assert!(store.rollback_plan(&back).unwrap().in_step());
    assert_eq!(
        store.participant_binding(&alice_now).unwrap(),
        binding("alice", "p-2", 3)
    );
    assert_eq!(
        store.participant_binding(&bob).unwrap(),
        binding("bob", "p-1", 2)
    );
    assert!(matches!(
        store.participant_binding(&alice),
        Err(StoreError::Unauthorized)
    ));
    assert_eq!(
        store.credential_audit_events("alice").unwrap(),
        ["rotate", "relink"]
    );
    // Running it again changes nothing.
    assert!(store
        .repair_after_rollback(&back)
        .unwrap()
        .relink
        .is_empty());
}

#[test]
fn a_revoked_account_stays_revoked_and_the_revocation_follows_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = store(&dir);
    let gone = store.issue_participant(&binding("gone", "p-1", 5)).unwrap();
    let back = store.issue_participant(&binding("back", "p-2", 6)).unwrap();
    let bob = store.issue_participant(&binding("bob", "p-3", 7)).unwrap();
    store.revoke("gone").unwrap();
    store.revoke("back").unwrap();

    // `gone` was not admitted again and Bob has been given the ID it had.
    let live = island(&[("bob", "p-1", 2), ("back", "p-3", 3)], &[]);
    let plan = store.rollback_plan(&live).unwrap();
    assert!(
        plan.missing.is_empty(),
        "a revoked account is not waited for"
    );
    store.repair_after_rollback(&live).unwrap();

    assert_eq!(
        store.participant_binding(&bob).unwrap().inhabitant_id,
        "p-1"
    );
    for token in [&gone, &back] {
        assert!(matches!(
            store.participant_binding(token),
            Err(StoreError::Unauthorized)
        ));
    }
    let to_revoke = store.revoked_participants(DIGEST).unwrap();
    assert_eq!(to_revoke.len(), 1);
    assert_eq!(
        (
            to_revoke[0].account_id.as_str(),
            to_revoke[0].inhabitant_id.as_str()
        ),
        ("back", "p-3")
    );
    // Admitting it once more cannot be used to get a new token.
    assert!(store.issue_participant(&binding("gone", "p-9", 9)).is_err());
}

#[test]
fn a_lost_ledger_is_readdressed_by_account_with_its_amounts_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = store(&dir);
    for (account, body, tick) in [("alice", "p-1", 5), ("bob", "p-2", 6)] {
        store
            .provision(&format!("owner-{account}"), account)
            .unwrap();
        let mut bound = binding(account, body, tick);
        bound.starter_grant_issued = true;
        store.bind_embodiment(&bound).unwrap();
    }
    store
        .execute(
            "pay",
            mk_civilisation::Command::Transfer {
                from: "alice".into(),
                to: "bob".into(),
                amount: 250,
            },
        )
        .unwrap();
    let before = store
        .export_reconciliation_import_with_digest("cutover", DIGEST)
        .unwrap();

    // Applied on the island: nothing to send, and nothing is rewritten.
    let present = island(&[("alice", "p-1", 5), ("bob", "p-2", 6)], &["cutover"]);
    assert!(store.rollback_plan(&present).unwrap().in_step());

    // Even a revoked owner of a balance has to be there to receive it.
    store.revoke("bob").unwrap();
    let half = island(&[("alice", "p-2", 3)], &[]);
    let plan = store.rollback_plan(&half).unwrap();
    assert_eq!(plan.missing, ["bob"]);
    assert_eq!(plan.ledger_to_import.as_deref(), Some("cutover"));

    let back = island(&[("alice", "p-2", 3), ("bob", "p-1", 4)], &[]);
    store.repair_after_rollback(&back).unwrap();
    let after = store.reconciliation_import().unwrap().unwrap();
    let money = |import: &mk_civilisation::GatewayReconciliationImport| {
        import
            .citizens
            .iter()
            .map(|c| (c.account_id.clone(), c.balance_cents))
            .collect::<Vec<_>>()
    };
    assert_eq!(money(&after), money(&before));
    let bodies: Vec<_> = after
        .citizens
        .iter()
        .map(|c| (c.account_id.as_str(), c.inhabitant_id.as_str()))
        .collect();
    assert_eq!(bodies, [("alice", "p-2"), ("bob", "p-1")]);
}

#[test]
fn a_refused_repair_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = store(&dir);
    store
        .issue_participant(&binding("alice", "p-1", 5))
        .unwrap();
    // A link from another scenario still holds the ID Alice should get.
    let mut other = binding("other", "p-2", 1);
    other.scenario_digest = "f".repeat(64);
    store.issue_participant(&other).unwrap();
    let before = store.list_embodiments().unwrap();
    assert!(matches!(
        store.repair_after_rollback(&island(&[("alice", "p-2", 3)], &[])),
        Err(StoreError::Conflict)
    ));
    assert_eq!(store.list_embodiments().unwrap(), before);
    let audits: i64 = Connection::open(dir.path().join("w.sqlite"))
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM credential_audit WHERE event='relink'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(audits, 0);
}
