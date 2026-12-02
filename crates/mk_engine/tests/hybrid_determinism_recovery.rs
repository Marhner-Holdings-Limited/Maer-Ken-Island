//! Phase 6 acceptance tests (`DETR-01`, `DETR-02`, `DETR-03`, `DETR-04`):
//! - Speed-independent bit-identical `blake3` world & replay digests across
//!   single-tick and multi-tick step chunks with mixed native + external
//!   inhabitants and scheduled disconnect/reconnect (`SafeSurvival`).
//! - Step-level conservation closure (`audits_closed`, `MoneyLedger::audit`,
//!   `SocietyState::audit_society`) under mixed native + external runs.
//! - Atomic `.mks` snapshot save/restore + tamper fail-closed rejection,
//!   `atomic_write_with_parent_fsync`, 64 MiB replay-cap enforcement, and
//!   secret-scrubbed causal provenance export.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
use mk_engine::io::{load_island_snapshot, save_island_snapshot, IslandSnapshotError};
use mk_engine::regional::commands::{Applied, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, CognitionProvider, DisconnectFallbackPolicy, EmbodimentState,
    ExternalAccountLifecycleCommand, ExternalActionIntent, ExternalIntentionCommand,
};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::provenance::{
    atomic_write_with_parent_fsync, enforce_replay_log_cap, export_causal_provenance_json_bounded,
    write_bounded_replay_bytes, ProvenanceError, MAX_REPLAY_LOG_BYTES,
};
use mk_engine::regional::replay::{replay_island, IslandReplayError, IslandReplayLog};
use mk_engine::regional::society::{ExternalSocietyCommand, NativeSocietyCommand, SocietyAction};
use mk_island::{IslandProfile, IslandScenario};

const STEP: u64 = 60;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon loads"))
}

fn scenario() -> IslandScenario {
    let mut scenario = IslandScenario::load(&repo("fixtures/island/default_scenario.json"))
        .expect("scenario loads");
    scenario.profile = IslandProfile::test_small();
    scenario.seed = [0u8; 32];
    scenario.seed[0] = 16;
    scenario.spin_up_years = 0;
    scenario.estate_patch.tree_cap = 50;
    scenario
}

fn island() -> IslandLife {
    static BOOTSTRAPPED: OnceLock<IslandLifeSnapshot> = OnceLock::new();
    let snapshot = BOOTSTRAPPED
        .get_or_init(|| {
            IslandLife::bootstrap(scenario(), canon())
                .expect("test island bootstraps")
                .snapshot()
        })
        .clone();
    IslandLife::restore(canon(), snapshot).expect("test island restores")
}

fn external_request(
    account_id: &str,
    name: &str,
    sex: BiologicalSex,
    location: CreateLocation,
) -> AdmitExternalAccountRequest {
    AdmitExternalAccountRequest {
        account_id: account_id.to_string(),
        provider_kind: "external.llm-v1".to_string(),
        fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
        minor_parent_placement: None,
        human: IslandCreateHuman {
            name: name.to_string(),
            biological_sex: sex,
            birth_timestamp: "1995-07-12T00:00:00Z".to_string(),
            age_years: 28.0,
            height_cm: 170.0,
            build: "Average".to_string(),
            hair_color: "Black".to_string(),
            eye_color: "Brown".to_string(),
            skin_tone: "Olive".to_string(),
            location,
            birthplace_here: true,
            birth_latitude: 0.0,
            birth_longitude: 0.0,
        },
    }
}

#[test]
fn speed_independent_mixed_native_external_digests_and_replay_match_across_chunk_sizes() {
    let mut single_step = island();
    let mut batched = island();
    let space = single_step
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    let setup_commands = vec![
        IslandCommand::AdmitExternalAccount(Box::new(external_request(
            "acct-detr-1",
            "Rangi Tui",
            BiologicalSex::Male,
            CreateLocation::EstateSpace(space),
        ))),
        IslandCommand::AdmitExternalAccount(Box::new(external_request(
            "acct-detr-2",
            "Maia Whero",
            BiologicalSex::Female,
            CreateLocation::EstateSpace(space),
        ))),
        IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct-detr-1".to_string(),
            command_id: "cmd-detr-1".to_string(),
            intent: ExternalActionIntent::Gather,
            intensity: 0.7,
        }),
        IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct-detr-2".to_string(),
            command_id: "cmd-detr-2".to_string(),
            intent: ExternalActionIntent::Explore,
            intensity: 0.5,
        }),
    ];

    for cmd in setup_commands {
        single_step
            .apply_command(cmd.clone())
            .expect("apply setup on single_step");
        batched.apply_command(cmd).expect("apply setup on batched");
    }

    // Phase 1: 4 ticks (1 tick at a time vs one 4-tick batch).
    for _ in 0..4 {
        single_step.advance(STEP).expect("single_step phase 1");
    }
    batched.advance(4 * STEP).expect("batched phase 1");
    assert_eq!(single_step.tick, batched.tick);
    assert_eq!(single_step.state_digest(), batched.state_digest());

    // Phase 2: disconnect acct-detr-1 while acct-detr-2 + native founders keep advancing.
    let disconnect_cmd =
        IslandCommand::ExternalAccountLifecycle(ExternalAccountLifecycleCommand::Disconnect {
            account_id: "acct-detr-1".to_string(),
        });
    single_step
        .apply_command(disconnect_cmd.clone())
        .expect("disconnect on single_step");
    batched
        .apply_command(disconnect_cmd)
        .expect("disconnect on batched");

    for _ in 0..6 {
        single_step.advance(STEP).expect("single_step phase 2");
    }
    batched.advance(3 * STEP).expect("batched phase 2a");
    batched.advance(3 * STEP).expect("batched phase 2b");
    assert_eq!(single_step.tick, batched.tick);
    assert_eq!(single_step.state_digest(), batched.state_digest());

    // Phase 3: reconnect acct-detr-1, submit another intention, and advance 5 more ticks.
    let reconnect_cmd =
        IslandCommand::ExternalAccountLifecycle(ExternalAccountLifecycleCommand::Reconnect {
            account_id: "acct-detr-1".to_string(),
        });
    let follow_up_cmd = IslandCommand::ExternalIntention(ExternalIntentionCommand {
        account_id: "acct-detr-1".to_string(),
        command_id: "cmd-detr-3".to_string(),
        intent: ExternalActionIntent::SeekWater,
        intensity: 0.6,
    });
    for cmd in [reconnect_cmd, follow_up_cmd] {
        single_step
            .apply_command(cmd.clone())
            .expect("reconnect/follow-up on single_step");
        batched
            .apply_command(cmd)
            .expect("reconnect/follow-up on batched");
    }

    for _ in 0..5 {
        single_step.advance(STEP).expect("single_step phase 3");
    }
    batched.advance(5 * STEP).expect("batched phase 3");

    let expected_digest = single_step.state_digest();
    assert_eq!(single_step.tick, batched.tick);
    assert_eq!(batched.state_digest(), expected_digest);
    assert_eq!(single_step.audits_closed, batched.audits_closed);
    assert!(single_step.audits_closed > 0);

    // Deterministic offline replay with zero live model calls matches bit-for-bit.
    let replayed = replay_island(
        canon(),
        scenario(),
        single_step.replay_log(),
        single_step.tick,
    )
    .expect("replay succeeds");
    assert_eq!(replayed.tick, single_step.tick);
    assert_eq!(replayed.state_digest(), expected_digest);
    assert_eq!(
        replayed.cognition_provider("Gem-D"),
        CognitionProvider::Native
    );
    assert_eq!(
        replayed.cognition_provider("Gem-K"),
        CognitionProvider::Native
    );
}

#[test]
fn mixed_native_external_step_conservation_audits_close_every_step() {
    let mut life = island();
    let initial_audits = life.audits_closed;
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    let admitted = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-audit-1",
                "Tane Kura",
                BiologicalSex::Male,
                CreateLocation::EstateSpace(space),
            ),
        )))
        .expect("admit external account")
    {
        Applied::ExternalAdmitted(admitted) => admitted,
        other => panic!("unexpected outcome: {other:?}"),
    };
    let inhabitant_id = admitted.created.agent_id;

    // Exercise external intention + bidirectional native <-> external money transfers.
    life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
        account_id: "acct-audit-1".to_string(),
        command_id: "cmd-audit-1".to_string(),
        intent: ExternalActionIntent::Gather,
        intensity: 0.8,
    }))
    .expect("queue gather");
    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::TransferMoney {
            to_inhabitant_id: inhabitant_id.clone(),
            cents: 5_000,
            memo: "seed capital".to_string(),
        },
    }))
    .expect("native seed transfer to Tane Kura");
    life.apply_command(IslandCommand::ExternalSocietyAction(
        ExternalSocietyCommand {
            account_id: "acct-audit-1".to_string(),
            command_id: "cmd-audit-transfer".to_string(),
            action: SocietyAction::TransferMoney {
                to_inhabitant_id: "Gem-D".to_string(),
                cents: 1_500,
                memo: "supply contribution".to_string(),
            },
        },
    ))
    .expect("external transfer to Gem-D");

    life.advance(10 * STEP)
        .expect("10 ticks close conservation");
    life.apply_command(IslandCommand::ExternalAccountLifecycle(
        ExternalAccountLifecycleCommand::Disconnect {
            account_id: "acct-audit-1".to_string(),
        },
    ))
    .expect("disconnect");
    life.advance(10 * STEP)
        .expect("10 SafeSurvival ticks close conservation");

    assert!(
        life.audits_closed > initial_audits,
        "step conservation audits must advance"
    );
    assert!(matches!(
        life.cognition_provider(&inhabitant_id),
        CognitionProvider::External {
            state: EmbodimentState::ActiveDisconnected,
            fallback: DisconnectFallbackPolicy::SafeSurvival,
            ..
        }
    ));
    assert!(life
        .humans
        .registry
        .get_human(&inhabitant_id)
        .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive)));

    if let Some(econ) = &life.money {
        econ.ledger.audit().expect("money double-entry closes");
    }
    life.audit_society().expect("society invariants close");
}

#[test]
fn atomic_snapshot_recovery_replay_cap_and_secret_free_provenance() {
    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
        external_request(
            "acct-rec-1",
            "Aroha Nui",
            BiologicalSex::Female,
            CreateLocation::EstateSpace(space),
        ),
    )))
    .expect("admit");
    life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
        account_id: "acct-rec-1".to_string(),
        command_id: "cmd-rec-1".to_string(),
        intent: ExternalActionIntent::SeekFood,
        intensity: 0.5,
    }))
    .expect("queue intention");
    life.advance(3 * STEP).expect("advance");

    let expected_digest = life.state_digest();
    let dir = tempfile::tempdir().expect("tempdir");
    let snap_path = dir.path().join("recovery.mks");
    let log_path = dir.path().join("recovery.replay.json");
    let prov_path = dir.path().join("audit").join("provenance.json");

    save_island_snapshot(&mut life, &snap_path).expect("save atomic .mks snapshot");
    life.replay_log().save(&log_path).expect("save replay log");

    let restored = load_island_snapshot(canon(), &snap_path).expect("load .mks snapshot");
    assert_eq!(restored.state_digest(), expected_digest);

    // Tampered snapshot must fail closed.
    let mut tampered = std::fs::read(&snap_path).expect("read snapshot bytes");
    let last = tampered.len() - 1;
    tampered[last] ^= 0xff;
    atomic_write_with_parent_fsync(&snap_path, &tampered).expect("write tampered snapshot");
    assert!(matches!(
        load_island_snapshot(canon(), &snap_path),
        Err(IslandSnapshotError::Tampered)
    ));

    // Provenance export + atomic parent-fsync persistence stays secret-free and within 64 MiB.
    let prov_bytes =
        export_causal_provenance_json_bounded(life.replay_log(), &["super-secret-token-for-test"])
            .expect("export bounded provenance");
    enforce_replay_log_cap(&prov_bytes).expect("provenance stays well below 64 MiB");
    write_bounded_replay_bytes(&prov_path, &prov_bytes).expect("atomic bounded write");
    let persisted_prov = std::fs::read_to_string(&prov_path).expect("read provenance");
    for forbidden in [
        "Bearer ",
        "token_hash",
        "MK_STORAGE_KEY",
        ".secret_storage_key",
        "super-secret-token-for-test",
    ] {
        assert!(!persisted_prov.contains(forbidden));
    }

    // Over-cap provenance/replay buffers fail closed without touching disk.
    let oversized_buf = vec![b'x'; MAX_REPLAY_LOG_BYTES + 1];
    let blocked_path = dir.path().join("blocked-oversized.json");
    assert!(matches!(
        write_bounded_replay_bytes(&blocked_path, &oversized_buf),
        Err(ProvenanceError::ReplayCapExceeded { .. })
    ));
    assert!(!blocked_path.exists());

    // Over-cap replay file fails closed on load.
    let oversized_replay = dir.path().join("oversized.replay.json");
    let sparse = std::fs::File::create(&oversized_replay).expect("create sparse replay");
    sparse
        .set_len((MAX_REPLAY_LOG_BYTES as u64) + 1)
        .expect("set sparse length");
    drop(sparse);
    assert!(matches!(
        IslandReplayLog::load(&oversized_replay),
        Err(IslandReplayError::TooLarge { .. })
    ));
}
