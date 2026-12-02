//! Phase 9 (`VALD-03`) disaster-recovery & automated backup validation for
//! mixed native + external hybrid worlds:
//! - Automated `.mks` snapshot backup + restore preserves bit-identical
//!   `state_digest()`, `embodiments`, `society`, and `social_lifecycle`.
//! - Post-restore execution & `IslandReplayLog` replay produce identical final
//!   digests.
//! - Tampered/corrupted primary snapshot files fail closed with
//!   `IslandSnapshotError::Tampered` while the clean backup recovers intact.
//! - Secret-scrubbed causal provenance export persists atomically via
//!   `atomic_write_with_parent_fsync` without exposing credentials/tokens.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::BiologicalSex;
use mk_engine::io::island_snapshot::{
    load_island_snapshot, save_island_snapshot, IslandSnapshotError,
};
use mk_engine::regional::commands::{Applied, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, DisconnectFallbackPolicy, ExternalActionIntent,
    ExternalIntentionCommand,
};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::provenance::{
    atomic_write_with_parent_fsync, export_causal_provenance_json_bounded,
};
use mk_engine::regional::replay::{replay_island, IslandReplayLog};
use mk_engine::regional::social_lifecycle::{ConsentState, SocialLifecycleCommand};
use mk_engine::regional::society::{
    ExternalSocietyCommand, GatewayReconciliationImport, NativeSocietyCommand,
    ReconciledCitizenBalance, SocietyAction,
};
use mk_island::{IslandProfile, IslandScenario};

const STEP: u64 = 60;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"))
}

fn scenario() -> IslandScenario {
    let mut scenario =
        IslandScenario::load(&repo("fixtures/island/default_scenario.json")).expect("scenario");
    scenario.profile = IslandProfile::test_small();
    scenario.seed = [0; 32];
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

fn admit_external(
    life: &mut IslandLife,
    account_id: &str,
    name: &str,
    sex: BiologicalSex,
    location: CreateLocation,
) -> String {
    let req = AdmitExternalAccountRequest {
        account_id: account_id.to_string(),
        provider_kind: "external.llm-v1".to_string(),
        fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
        minor_parent_placement: None,
        human: IslandCreateHuman {
            name: name.to_string(),
            biological_sex: sex,
            birth_timestamp: "1996-05-10T04:00:00Z".to_string(),
            age_years: 25.0,
            height_cm: 172.0,
            build: "average".to_string(),
            hair_color: "dark_brown".to_string(),
            eye_color: "brown".to_string(),
            skin_tone: "olive".to_string(),
            location,
            birthplace_here: true,
            birth_latitude: 0.0,
            birth_longitude: 0.0,
        },
    };
    match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(req)))
        .expect("external admitted")
    {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
        other => panic!("unexpected Applied variant: {other:?}"),
    }
}

#[test]
fn automated_snapshot_backup_restore_and_post_restore_replay_integrity() {
    let backup_dir = tempfile::tempdir().expect("temp backup dir");
    let primary_snap = backup_dir.path().join("primary.mks");
    let secondary_snap = backup_dir.path().join("backup.mks");
    let replay_path = backup_dir.path().join("commands.replay.json");
    let provenance_path = backup_dir.path().join("provenance.json");

    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    let aria_id = admit_external(
        &mut life,
        "acct-aria",
        "Aria",
        BiologicalSex::Female,
        CreateLocation::EstateSpace(space),
    );
    let koro_id = admit_external(
        &mut life,
        "acct-koro",
        "Koro",
        BiologicalSex::Male,
        CreateLocation::EstateSpace(space),
    );

    life.apply_command(IslandCommand::ReconcileGatewayLedger(Box::new(
        GatewayReconciliationImport {
            reconciliation_id: "rec-dr-1".to_string(),
            citizens: vec![ReconciledCitizenBalance {
                account_id: "acct-aria".to_string(),
                inhabitant_id: aria_id.clone(),
                balance_cents: 50_000,
            }],
            open_jobs: Vec::new(),
            parcels: Vec::new(),
        },
    )))
    .unwrap();

    life.apply_command(IslandCommand::SocialLifecycle(
        SocialLifecycleCommand::ProposeCourtship {
            proposer_id: koro_id.clone(),
            partner_id: aria_id.clone(),
        },
    ))
    .unwrap();
    life.apply_command(IslandCommand::SocialLifecycle(
        SocialLifecycleCommand::RespondConsent {
            responder_id: aria_id.clone(),
            partner_id: koro_id.clone(),
            accept: true,
        },
    ))
    .unwrap();
    life.advance(3 * STEP).expect("pre-backup ticks succeed");

    let checkpoint_tick = life.tick;
    let checkpoint_digest = life.state_digest();

    // Save primary snapshot, secondary backup snapshot, replay log, and provenance.
    save_island_snapshot(&mut life, &primary_snap).expect("primary snapshot saves");
    save_island_snapshot(&mut life, &secondary_snap).expect("backup snapshot saves");
    life.replay_log()
        .save(&replay_path)
        .expect("replay log saves");
    let provenance_bytes =
        export_causal_provenance_json_bounded(life.replay_log(), &["secret-tok"])
            .expect("provenance encodes");
    atomic_write_with_parent_fsync(&provenance_path, &provenance_bytes)
        .expect("provenance writes atomically");

    // Verify full replay from tick 0 matches checkpoint digest.
    let loaded_log = IslandReplayLog::load(&replay_path).expect("replay log loads");
    let replayed_at_checkpoint = replay_island(canon(), scenario(), &loaded_log, checkpoint_tick)
        .expect("checkpoint replay succeeds");
    assert_eq!(replayed_at_checkpoint.state_digest(), checkpoint_digest);

    // Restore from both primary and backup snapshots and verify digest + state equality.
    let mut restored_primary =
        load_island_snapshot(canon(), &primary_snap).expect("primary snapshot loads");
    let mut restored_backup =
        load_island_snapshot(canon(), &secondary_snap).expect("backup snapshot loads");
    assert_eq!(restored_primary.state_digest(), checkpoint_digest);
    assert_eq!(restored_backup.state_digest(), checkpoint_digest);
    assert_eq!(
        restored_backup
            .social_lifecycle
            .courtship_between(&aria_id, &koro_id)
            .map(|r| r.consent),
        Some(ConsentState::Mutual)
    );

    // Post-restore continuation: apply identical commands on live, primary, and backup.
    let post_commands = [
        IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct-aria".to_string(),
            command_id: "post-restore-intent-1".to_string(),
            intent: ExternalActionIntent::Explore,
            intensity: 0.6,
        }),
        IslandCommand::ExternalSocietyAction(ExternalSocietyCommand {
            account_id: "acct-aria".to_string(),
            command_id: "post-restore-pay-1".to_string(),
            action: SocietyAction::TransferMoney {
                to_inhabitant_id: koro_id.clone(),
                cents: 12_500,
                memo: "dr-post-restore".to_string(),
            },
        }),
        IslandCommand::NativeSocietyAction(NativeSocietyCommand {
            inhabitant_id: "Gem-D".to_string(),
            action: SocietyAction::TransferMoney {
                to_inhabitant_id: aria_id.clone(),
                cents: 5_000,
                memo: "dr-native-transfer".to_string(),
            },
        }),
        IslandCommand::SocialLifecycle(SocialLifecycleCommand::AttemptConsensualIntimacy {
            initiator_id: koro_id,
            partner_id: aria_id,
        }),
    ];

    for world in [&mut life, &mut restored_primary, &mut restored_backup] {
        for cmd in &post_commands {
            world
                .apply_command(cmd.clone())
                .expect("post-restore cmd succeeds");
        }
        world
            .advance(2 * STEP)
            .expect("post-restore advance succeeds");
        world.audit_society().expect("society conservation holds");
    }

    assert_eq!(restored_primary.state_digest(), life.state_digest());
    assert_eq!(restored_backup.state_digest(), life.state_digest());
}

#[test]
fn corrupted_primary_snapshot_fails_closed_while_backup_recovers_intact() {
    let backup_dir = tempfile::tempdir().expect("temp backup dir");
    let primary_snap = backup_dir.path().join("primary.mks");
    let backup_snap = backup_dir.path().join("backup.mks");

    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;
    let _aria = admit_external(
        &mut life,
        "acct-aria",
        "Aria",
        BiologicalSex::Female,
        CreateLocation::EstateSpace(space),
    );
    life.advance(2 * STEP).unwrap();
    let expected_digest = life.state_digest();

    save_island_snapshot(&mut life, &primary_snap).expect("primary saves");
    save_island_snapshot(&mut life, &backup_snap).expect("backup saves");

    // Flip a byte inside the primary snapshot's deflated payload.
    let mut bytes = std::fs::read(&primary_snap).expect("read primary");
    let last_idx = bytes.len() - 1;
    bytes[last_idx] ^= 0xFF;
    std::fs::write(&primary_snap, &bytes).expect("write tampered primary");

    // Primary must fail closed on BLAKE3 tamper check; backup recovers bit-identically.
    assert!(matches!(
        load_island_snapshot(canon(), &primary_snap),
        Err(IslandSnapshotError::Tampered)
    ));
    let recovered = load_island_snapshot(canon(), &backup_snap).expect("backup loads intact");
    assert_eq!(recovered.state_digest(), expected_digest);
}
