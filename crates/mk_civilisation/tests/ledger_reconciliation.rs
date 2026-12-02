use mk_civilisation::{
    export_reconciliation_payload, AgentAction, Command, GatewayReconciliationImport,
    PersistedEmbodimentBinding, Position, Resource, Store, StoreError, MK_TO_CENTS,
};
use mk_island_api::Terrain;
use rusqlite::Connection;
use serde_json::Value;
use std::collections::BTreeSet;
use std::process::Command as ProcessCommand;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_db(name: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("mk_civ_{name}_{nanos}.sqlite"))
}

fn terrain_bytes() -> Vec<u8> {
    Terrain {
        rows: 8,
        cols: 9,
        cell_size_m: 2_000.0,
        elevation_m: (1..=72).map(|n| n as f32).collect(),
        land: vec![true; 72],
    }
    .encode()
}

fn bind_citizen(store: &mut Store, account_id: &str, inhabitant_id: &str, digest: &str) {
    store
        .bind_embodiment(&PersistedEmbodimentBinding {
            account_id: account_id.to_string(),
            inhabitant_id: inhabitant_id.to_string(),
            scenario_digest: digest.to_string(),
            provider_kind: "external.llm-v1".to_string(),
            lifecycle_state: "connected".to_string(),
            admitted_tick: 1,
            starter_grant_issued: true,
        })
        .expect("embodiment binds");
}

#[test]
fn reconciliation_refuses_unbound_or_missing_embodiment_stores() {
    let digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    // Unbound store (no terrain_binding) refuses reconciliation.
    let unbound_path = temp_db("recon_unbound");
    let _ = std::fs::remove_file(&unbound_path);
    {
        let mut unbound = Store::open(&unbound_path, 10_000, 1_000).unwrap();
        let _tok = unbound.provision("owner-a", "acct-alpha").unwrap();
        bind_citizen(&mut unbound, "acct-alpha", "Aria", digest);
        assert!(matches!(
            unbound.export_reconciliation_snapshot("rec-unbound-1", digest),
            Err(StoreError::Domain(mk_civilisation::Error::State))
        ));
    }
    let _ = std::fs::remove_file(&unbound_path);

    // Terrain-bound store with an unembodied citizen refuses reconciliation.
    let missing_path = temp_db("recon_missing_embodiment");
    let _ = std::fs::remove_file(&missing_path);
    {
        let terrain = terrain_bytes();
        let mut bound = Store::open_with_terrain(&missing_path, 10_000, 1_000, &terrain, 0, 0)
            .expect("open_with_terrain");
        let _tok = bound.provision("owner-a", "acct-alpha").unwrap();
        assert!(matches!(
            bound.export_reconciliation_snapshot("rec-missing-1", digest),
            Err(StoreError::Domain(mk_civilisation::Error::State))
        ));
    }
    let _ = std::fs::remove_file(&missing_path);
}

#[test]
fn reconciliation_exports_exact_balances_jobs_parcels_and_locks_prototype_store() {
    let path = temp_db("recon_full");
    let _ = std::fs::remove_file(&path);
    let terrain = terrain_bytes();
    let digest = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";

    let expected_snapshot = {
        let mut store = Store::open_with_terrain(&path, 10_000, 1_000, &terrain, 0, 0)
            .expect("open_with_terrain");
        let tok_a = store.provision("owner-a", "acct-alpha").unwrap();
        let tok_b = store.provision("owner-b", "acct-beta").unwrap();
        bind_citizen(&mut store, "acct-alpha", "Aria", digest);
        bind_citizen(&mut store, "acct-beta", "Tane", digest);

        // Post an unsettled job, move one cell east from spawn, and buy a land parcel.
        let start_b = store.agent_view(&tok_b).unwrap().physical.position;
        let parcel_pos = Position {
            x: start_b.x + 1,
            y: start_b.y,
        };
        store
            .agent_execute(
                &tok_a,
                "post-job-1",
                AgentAction::PostJob {
                    job: "job-build-1".to_string(),
                    reward: 150,
                },
            )
            .unwrap();
        store
            .agent_execute(
                &tok_b,
                "claim-job-1",
                AgentAction::ClaimJob {
                    job: "job-build-1".to_string(),
                },
            )
            .unwrap();
        store
            .agent_execute(
                &tok_b,
                "move-b-1",
                AgentAction::Move {
                    position: parcel_pos,
                },
            )
            .unwrap();
        store
            .agent_execute(&tok_b, "buy-land-1", AgentAction::BuyLand)
            .unwrap();

        let snap = store
            .export_reconciliation_snapshot("rec-gate4-1", digest)
            .expect("export reconciliation");
        assert!(store.is_reconciled().unwrap());
        assert_eq!(snap.mk_to_cents, MK_TO_CENTS);
        assert_eq!(snap.treasury_mk, 8_200);
        assert_eq!(snap.discarded_synthetic_units, 0);
        assert_eq!(snap.citizen_balances.len(), 2);
        // acct-alpha: 1000 - 150 (job escrow) = 850 MK
        let alpha = snap
            .citizen_balances
            .iter()
            .find(|b| b.account_id == "acct-alpha")
            .unwrap();
        assert_eq!(alpha.inhabitant_id, "Aria");
        assert_eq!(alpha.balance_mk, 850);
        assert_eq!(alpha.balance_cents, 85_000);
        // acct-beta: 1000 - 200 (land price) = 800 MK
        let beta = snap
            .citizen_balances
            .iter()
            .find(|b| b.account_id == "acct-beta")
            .unwrap();
        assert_eq!(beta.inhabitant_id, "Tane");
        assert_eq!(beta.balance_mk, 800);
        assert_eq!(beta.balance_cents, 80_000);

        assert_eq!(snap.unsettled_jobs.len(), 1);
        assert_eq!(snap.unsettled_jobs[0].job_id, "job-build-1");
        assert_eq!(snap.unsettled_jobs[0].employer_inhabitant_id, "Aria");
        assert_eq!(
            snap.unsettled_jobs[0].worker_inhabitant_id.as_deref(),
            Some("Tane")
        );
        assert_eq!(snap.unsettled_jobs[0].reward_mk, 150);
        assert_eq!(snap.unsettled_jobs[0].reward_cents, 15_000);

        assert_eq!(snap.owned_parcels.len(), 1);
        assert_eq!(snap.owned_parcels[0].owner_inhabitant_id, "Tane");
        assert_eq!(snap.owned_parcels[0].x, parcel_pos.x);
        assert_eq!(snap.owned_parcels[0].y, parcel_pos.y);

        // Idempotent re-export with same reconciliation_id & digest succeeds.
        let same = store
            .export_reconciliation_snapshot("rec-gate4-1", digest)
            .expect("idempotent export");
        assert_eq!(same, snap);

        // Conflicting reconciliation_id is rejected.
        assert!(matches!(
            store.export_reconciliation_snapshot("rec-gate4-other", digest),
            Err(StoreError::Conflict)
        ));

        // Split-brain lock: local mutations are permanently rejected after reconciliation.
        assert!(matches!(
            store.execute(
                "post-recon-cmd",
                Command::Admit {
                    owner: "owner-c".to_string(),
                    agent: "acct-gamma".to_string(),
                }
            ),
            Err(StoreError::ReconciledToCanonical)
        ));
        assert!(matches!(
            store.provision("owner-c", "acct-gamma"),
            Err(StoreError::ReconciledToCanonical)
        ));
        assert!(matches!(
            store.agent_execute(
                &tok_a,
                "post-recon-agent-cmd",
                AgentAction::Transfer {
                    to: "acct-beta".to_string(),
                    amount: 10,
                }
            ),
            Err(StoreError::ReconciledToCanonical)
        ));

        snap
    };

    // Reopening from disk preserves reconciliation state, snapshot, and split-brain lock.
    let mut reopened = Store::open_with_terrain(&path, 10_000, 1_000, &terrain, 0, 0)
        .expect("reopen reconciled store");
    assert!(reopened.is_reconciled().unwrap());
    assert_eq!(
        reopened.reconciliation_snapshot().unwrap().as_ref(),
        Some(&expected_snapshot)
    );
    assert_eq!(
        reopened
            .export_reconciliation_snapshot("rec-gate4-1", digest)
            .unwrap(),
        expected_snapshot
    );
    assert!(matches!(
        reopened.provision("owner-d", "acct-delta"),
        Err(StoreError::ReconciledToCanonical)
    ));

    let _ = std::fs::remove_file(&path);
}

fn db_token_hashes(path: &std::path::Path) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let mut stmt = conn
        .prepare("SELECT token_hash FROM agent_credentials ORDER BY agent")
        .unwrap();
    stmt.query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

#[test]
fn reconciliation_import_contract_is_deterministic_idempotent_and_secret_free() {
    let path = temp_db("recon_import_contract");
    let _ = std::fs::remove_file(&path);
    let terrain = terrain_bytes();
    let digest = "1111111111111111111111111111111111111111111111111111111111111111";

    let mut store =
        Store::open_with_terrain(&path, 10_000, 1_000, &terrain, 0, 0).expect("open_with_terrain");
    let tok_a = store.provision("owner-a", "acct-alpha").unwrap();
    let tok_b = store.provision("owner-b", "acct-beta").unwrap();
    bind_citizen(&mut store, "acct-alpha", "Aria", digest);
    bind_citizen(&mut store, "acct-beta", "Tane", digest);

    let start_b = store.agent_view(&tok_b).unwrap().physical.position;
    let parcel_pos = Position {
        x: start_b.x + 1,
        y: start_b.y,
    };
    store
        .agent_execute(
            &tok_a,
            "post-job-1",
            AgentAction::PostJob {
                job: "job-build-1".to_string(),
                reward: 150,
            },
        )
        .unwrap();
    store
        .agent_execute(
            &tok_b,
            "claim-job-1",
            AgentAction::ClaimJob {
                job: "job-build-1".to_string(),
            },
        )
        .unwrap();
    store
        .agent_execute(
            &tok_b,
            "move-b-1",
            AgentAction::Move {
                position: parcel_pos,
            },
        )
        .unwrap();
    store
        .agent_execute(&tok_b, "buy-land-1", AgentAction::BuyLand)
        .unwrap();

    let import: GatewayReconciliationImport =
        export_reconciliation_payload(&mut store, "rec-import-1").expect("export import");
    let repeated = store
        .export_reconciliation_import("rec-import-1")
        .expect("idempotent import");
    assert_eq!(import, repeated);
    assert_eq!(
        serde_json::to_string(&import).unwrap(),
        serde_json::to_string(&repeated).unwrap()
    );

    // Exact JSON schema matching `mk_engine::regional::society::GatewayReconciliationImport`.
    let value = serde_json::to_value(&import).unwrap();
    let top_keys: BTreeSet<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        top_keys,
        BTreeSet::from(["reconciliation_id", "citizens", "open_jobs", "parcels"])
    );
    assert_eq!(value["reconciliation_id"], "rec-import-1");
    assert_eq!(value["citizens"].as_array().unwrap().len(), 2);
    assert_eq!(value["citizens"][0]["account_id"], "acct-alpha");
    assert_eq!(value["citizens"][0]["inhabitant_id"], "Aria");
    assert_eq!(value["citizens"][0]["balance_cents"], 85_000);
    assert_eq!(value["citizens"][1]["account_id"], "acct-beta");
    assert_eq!(value["citizens"][1]["inhabitant_id"], "Tane");
    assert_eq!(value["citizens"][1]["balance_cents"], 80_000);
    assert_eq!(value["open_jobs"].as_array().unwrap().len(), 1);
    assert_eq!(value["open_jobs"][0]["job_id"], "job-build-1");
    assert_eq!(value["open_jobs"][0]["employer_inhabitant_id"], "Aria");
    assert_eq!(value["open_jobs"][0]["worker_inhabitant_id"], "Tane");
    assert_eq!(value["open_jobs"][0]["reward_cents"], 15_000);
    assert_eq!(value["parcels"].as_array().unwrap().len(), 1);
    assert_eq!(value["parcels"][0]["row"], usize::from(parcel_pos.y));
    assert_eq!(value["parcels"][0]["col"], usize::from(parcel_pos.x));
    assert_eq!(value["parcels"][0]["owner_inhabitant_id"], "Tane");

    // No bearer tokens or SQLite token_hashes appear anywhere in exported payloads.
    let serialized_import = serde_json::to_string(&import).unwrap();
    let serialized_snap = serde_json::to_string(&store.reconciliation_snapshot().unwrap()).unwrap();
    for secret in [tok_a, tok_b].into_iter().chain(db_token_hashes(&path)) {
        assert!(!serialized_import.contains(&secret));
        assert!(!serialized_snap.contains(&secret));
    }

    // Persistent handoff marker includes reconciliation_id and non-empty reconciled_at.
    let marker = store
        .mark_reconciled("rec-import-1")
        .expect("mark_reconciled idempotent");
    assert_eq!(marker.reconciliation_id, "rec-import-1");
    assert_eq!(marker.scenario_digest, digest);
    assert!(!marker.reconciled_at.is_empty());
    assert_eq!(store.reconciliation_marker().unwrap(), Some(marker));
    assert_eq!(store.reconciliation_import().unwrap(), Some(import));

    // Conflicting reconciliation_id is rejected.
    assert!(matches!(
        store.export_reconciliation_import("rec-import-other"),
        Err(StoreError::Conflict)
    ));
    assert!(matches!(
        store.mark_reconciled("rec-import-other"),
        Err(StoreError::Conflict)
    ));

    let _ = std::fs::remove_file(&path);
}

#[test]
fn post_reconciliation_freezes_parallel_ledger_while_keeping_identity_and_credentials_active() {
    let path = temp_db("recon_freeze_identity");
    let _ = std::fs::remove_file(&path);
    let terrain = terrain_bytes();
    let digest = "2222222222222222222222222222222222222222222222222222222222222222";

    let mut store =
        Store::open_with_terrain(&path, 10_000, 1_000, &terrain, 0, 0).expect("open_with_terrain");
    let tok_a = store.provision("owner-a", "acct-alpha").unwrap();
    let tok_b = store.provision("owner-b", "acct-beta").unwrap();
    bind_citizen(&mut store, "acct-alpha", "Aria", digest);
    bind_citizen(&mut store, "acct-beta", "Tane", digest);

    let marker = store.mark_reconciled("rec-freeze-1").unwrap();
    assert_eq!(marker.reconciliation_id, "rec-freeze-1");
    assert!(store.is_reconciled().unwrap());

    // All legacy parallel SQLite economy/job/parcel/listing/business mutations fail closed.
    let blocked_agent_actions = [
        AgentAction::Transfer {
            to: "acct-beta".to_string(),
            amount: 10,
        },
        AgentAction::PostJob {
            job: "post-recon-job".to_string(),
            reward: 50,
        },
        AgentAction::BuyLand,
        AgentAction::ListMaterial {
            offer: "post-recon-offer".to_string(),
            resource: Resource::Timber,
            amount: 1,
            price: 10,
        },
        AgentAction::RegisterBusiness {
            business: "post-recon-biz".to_string(),
        },
    ];
    for (idx, action) in blocked_agent_actions.into_iter().enumerate() {
        assert!(matches!(
            store.agent_execute(&tok_a, &format!("blocked-{idx}"), action),
            Err(StoreError::ReconciledToCanonical)
        ));
    }
    assert!(matches!(
        store.execute(
            "blocked-cmd-buy",
            Command::BuyLand {
                actor: "acct-beta".to_string(),
            }
        ),
        Err(StoreError::ReconciledToCanonical)
    ));
    assert!(matches!(
        store.provision("owner-c", "acct-gamma"),
        Err(StoreError::ReconciledToCanonical)
    ));

    // Identity, credential rotation, revocation, and embodiment lifecycle updates still work.
    let rotated = store.rotate_credential("acct-alpha").unwrap();
    assert_eq!(rotated.len(), 64);
    assert_ne!(rotated, tok_a);
    assert!(matches!(
        store.agent_view(&tok_a),
        Err(StoreError::Unauthorized)
    ));
    assert_eq!(store.agent_view(&rotated).unwrap().agent, "acct-alpha");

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
    assert_eq!(store.list_embodiments().unwrap().len(), 2);

    store.revoke("acct-beta").unwrap();
    assert!(matches!(
        store.agent_view(&tok_b),
        Err(StoreError::Unauthorized)
    ));
    assert_eq!(
        store
            .embodiment_for_account("acct-beta")
            .unwrap()
            .unwrap()
            .lifecycle_state,
        "revoked"
    );

    // Rotated credential still cannot mutate the frozen legacy economy.
    assert!(matches!(
        store.agent_execute(
            &rotated,
            "post-rotate-blocked",
            AgentAction::Transfer {
                to: "acct-beta".to_string(),
                amount: 1,
            }
        ),
        Err(StoreError::ReconciledToCanonical)
    ));

    let _ = std::fs::remove_file(&path);
}

#[test]
fn pre_reconciled_at_sqlite_schema_migrates_cleanly_on_open() {
    let path = temp_db("recon_schema_migration");
    let _ = std::fs::remove_file(&path);
    let terrain = terrain_bytes();
    let digest = "3333333333333333333333333333333333333333333333333333333333333333";

    // Create a legacy 4-column `ledger_reconciliations` table (no `reconciled_at` column).
    {
        let mut store = Store::open_with_terrain(&path, 10_000, 1_000, &terrain, 0, 0).unwrap();
        let _tok = store.provision("owner-a", "acct-alpha").unwrap();
        bind_citizen(&mut store, "acct-alpha", "Aria", digest);
        let snap = store
            .export_reconciliation_snapshot("rec-legacy-1", digest)
            .unwrap();
        let snap_json = serde_json::to_string(&snap).unwrap();
        drop(store);

        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP TABLE ledger_reconciliations;
             CREATE TABLE ledger_reconciliations (id INTEGER PRIMARY KEY CHECK(id=1), reconciliation_id TEXT NOT NULL, scenario_digest TEXT NOT NULL, snapshot_json TEXT NOT NULL);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO ledger_reconciliations(id, reconciliation_id, scenario_digest, snapshot_json) VALUES(1, ?1, ?2, ?3)",
            rusqlite::params!["rec-legacy-1", digest, snap_json],
        )
        .unwrap();
    }

    let mut migrated = Store::open_with_terrain(&path, 10_000, 1_000, &terrain, 0, 0)
        .expect("migrated store opens cleanly");
    assert!(migrated.is_reconciled().unwrap());
    let before = migrated.reconciliation_marker().unwrap().unwrap();
    assert_eq!(before.reconciliation_id, "rec-legacy-1");
    assert_eq!(before.reconciled_at, "");

    let backfilled = migrated.mark_reconciled("rec-legacy-1").unwrap();
    assert!(!backfilled.reconciled_at.is_empty());

    let reopened = Store::open(&path, 10_000, 1_000).unwrap();
    assert_eq!(reopened.reconciliation_marker().unwrap(), Some(backfilled));

    let _ = std::fs::remove_file(&path);
}

#[test]
fn gateway_cli_reconcile_exports_import_json_without_secrets() {
    let path = temp_db("recon_cli");
    let _ = std::fs::remove_file(&path);
    let terrain = terrain_bytes();
    let digest = "4444444444444444444444444444444444444444444444444444444444444444";

    let tok_a = {
        let mut store = Store::open_with_terrain(&path, 10_000, 1_000, &terrain, 0, 0).unwrap();
        let tok_a = store.provision("owner-a", "acct-alpha").unwrap();
        bind_citizen(&mut store, "acct-alpha", "Aria", digest);
        tok_a
    };

    let output = ProcessCommand::new(env!("CARGO_BIN_EXE_maer-gateway"))
        .arg(&path)
        .args(["10000", "1000", "reconcile", "rec-cli-1"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    for secret in [tok_a].into_iter().chain(db_token_hashes(&path)) {
        assert!(!stdout.contains(&secret));
    }
    let parsed: GatewayReconciliationImport = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(parsed.reconciliation_id, "rec-cli-1");
    assert_eq!(parsed.citizens.len(), 1);
    assert_eq!(parsed.citizens[0].balance_cents, 100_000);

    let status_out = ProcessCommand::new(env!("CARGO_BIN_EXE_maer-gateway"))
        .arg(&path)
        .args(["10000", "1000", "reconciliation-status"])
        .output()
        .unwrap();
    assert!(status_out.status.success());
    let status_json: Value = serde_json::from_slice(&status_out.stdout).unwrap();
    assert_eq!(status_json["reconciled"], true);
    assert_eq!(status_json["marker"]["reconciliation_id"], "rec-cli-1");
    assert!(!status_json["marker"]["reconciled_at"]
        .as_str()
        .unwrap()
        .is_empty());

    let _ = std::fs::remove_file(&path);
}
