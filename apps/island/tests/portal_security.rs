//! Regression tests for Phase 6 (`DETR-03`, `DETR-04`) and Phase 8
//! (`PORT-01`, `PORT-03`, `PORT-04`, `PORT-06`) portal & provenance hardening:
//! - Secret-scrubbed causal provenance export
//! - 64 MiB replay-cap enforcement
//! - Atomic crash-safe write with exclusive temp file and parent-dir fsync
//! - Deterministic per-IP and per-account token-bucket rate limiting (`429` + `Retry-After`)
//! - Off-host bind auth fail-closed validation
//! - Non-destructive moderation detachment (`Disconnect` / `Revoke` to `SafeSurvival`)

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use island::serve::auth::{
    validate_public_bind_auth, ModerationAction, ModerationError, PublicBindAuthError, ReadAuth,
};
use island::serve::rate_limit::{
    rate_limit_filter, rate_limited_reply, ManualClock, RateLimitConfig, RateLimitDecision,
    RateLimited, RateLimiter, TokenBucketConfig,
};
use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
use mk_engine::regional::commands::{Applied, CommandError, ControlCommand, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, CognitionProvider, DisconnectFallbackPolicy, EmbodimentError,
    EmbodimentState, ExternalAccountLifecycleCommand, ExternalActionIntent,
    ExternalIntentionCommand,
};
use mk_engine::regional::life::IslandLife;
use mk_engine::regional::provenance::{
    atomic_write_with_parent_fsync, enforce_replay_log_cap, export_causal_provenance,
    export_causal_provenance_json_bounded, export_causal_provenance_with_secrets, scrub_secrets,
    write_bounded_replay_bytes, ProvenanceError, MAX_REPLAY_LOG_BYTES,
};
use mk_engine::regional::replay::{IslandReplayError, IslandReplayLog};
use mk_island::{IslandProfile, IslandScenario};
use warp::http::StatusCode;
use warp::Filter;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn small_test_island() -> IslandLife {
    let canon =
        Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon loads"));
    let mut scenario = IslandScenario::load(&repo("fixtures/island/default_scenario.json"))
        .expect("scenario loads");
    scenario.profile = IslandProfile::test_small();
    scenario.seed = [0u8; 32];
    scenario.seed[0] = 16;
    scenario.spin_up_years = 0;
    scenario.estate_patch.tree_cap = 50;
    IslandLife::bootstrap(scenario, canon).expect("small test island bootstraps")
}

#[test]
fn provenance_scrubs_bearer_tokens_hashes_storage_keys_and_private_urls() {
    let raw = concat!(
        "Authorization: Bearer topsecret-jwt-123 ",
        "bearer second-secret-456 ",
        "\"token_hash\": \"deadbeefcafebabe\" ",
        "MK_STORAGE_KEY=00112233445566778899aabbccddeeff ",
        "path=/var/lib/island/humans/.secret_storage_key ",
        "COMPUTER_SERVICE_TOKEN=cs-secret-99 ",
        "COMPUTER_SERVICE_URL=http://127.0.0.1:8002/private ",
        "ISLAND_CONTROL_TOKEN=ctrl-tok-77 ",
        "ISLAND_READ_TOKEN=read-tok-88 ",
        "explicit=custom-runtime-secret-xyz"
    );

    let scrubbed = scrub_secrets(raw, &["custom-runtime-secret-xyz", "custom"]);
    for forbidden in [
        "Bearer ",
        "bearer ",
        "topsecret-jwt-123",
        "second-secret-456",
        "token_hash",
        "deadbeefcafebabe",
        "MK_STORAGE_KEY",
        "00112233445566778899aabbccddeeff",
        ".secret_storage_key",
        "secret_storage_key",
        "COMPUTER_SERVICE_TOKEN",
        "cs-secret-99",
        "COMPUTER_SERVICE_URL",
        "127.0.0.1:8002",
        "ISLAND_CONTROL_TOKEN",
        "ctrl-tok-77",
        "ISLAND_READ_TOKEN",
        "read-tok-88",
        "custom-runtime-secret-xyz",
    ] {
        assert!(
            !scrubbed.contains(forbidden),
            "scrubbed output leaked '{forbidden}': {scrubbed}"
        );
    }

    let mut log = IslandReplayLog::new("a".repeat(64));
    log.record(
        1,
        IslandCommand::Control(ControlCommand::SetSpeed(
            "60x Bearer leaked-speed-token MK_STORAGE_KEY=secretval".to_string(),
        )),
    )
    .expect("record speed");
    log.record(
        2,
        IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct_alpha".to_string(),
            command_id: "cmd_001".to_string(),
            intent: ExternalActionIntent::Explore,
            intensity: 0.5,
        }),
    )
    .expect("record intention");
    log.record(
        2,
        IslandCommand::ExternalAccountLifecycle(ExternalAccountLifecycleCommand::Revoke {
            account_id: "acct_alpha".to_string(),
        }),
    )
    .expect("record revoke");

    let entries = export_causal_provenance(&log);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].tick, 1);
    assert_eq!(entries[0].sequence, 0);
    assert_eq!(entries[0].command_kind, "Control");
    assert_eq!(entries[1].tick, 2);
    assert_eq!(entries[1].sequence, 0);
    assert_eq!(entries[1].account_id.as_deref(), Some("acct_alpha"));
    assert_eq!(entries[1].command_id.as_deref(), Some("cmd_001"));
    assert_eq!(entries[2].tick, 2);
    assert_eq!(entries[2].sequence, 1);
    assert_eq!(entries[2].command_kind, "ExternalAccountLifecycle::Revoke");

    let extra_entries = export_causal_provenance_with_secrets(&log, &["60x"]);
    assert!(!extra_entries[0].outcome.contains("60x"));

    let json_bytes = export_causal_provenance_json_bounded(&log, &["leaked-speed-token"])
        .expect("bounded provenance JSON");
    let json_text = String::from_utf8(json_bytes).expect("utf-8 JSON");
    for forbidden in [
        "Bearer ",
        "leaked-speed-token",
        "MK_STORAGE_KEY",
        "secretval",
        "token_hash",
        ".secret_storage_key",
    ] {
        assert!(
            !json_text.contains(forbidden),
            "exported JSON leaked '{forbidden}': {json_text}"
        );
    }
}

#[test]
fn replay_cap_enforces_64_mib_limit_and_writes_nothing_when_exceeded() {
    assert_eq!(MAX_REPLAY_LOG_BYTES, 64 * 1024 * 1024);

    let at_cap = vec![b'a'; MAX_REPLAY_LOG_BYTES];
    assert!(enforce_replay_log_cap(&at_cap).is_ok());

    let over_cap = vec![b'a'; MAX_REPLAY_LOG_BYTES + 1];
    assert!(matches!(
        enforce_replay_log_cap(&over_cap),
        Err(ProvenanceError::ReplayCapExceeded {
            size_bytes,
            limit_bytes,
        }) if size_bytes == MAX_REPLAY_LOG_BYTES + 1 && limit_bytes == MAX_REPLAY_LOG_BYTES
    ));

    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("oversized-provenance.json");
    assert!(matches!(
        write_bounded_replay_bytes(&target, &over_cap),
        Err(ProvenanceError::ReplayCapExceeded { .. })
    ));
    assert!(!target.exists(), "oversized write must not create target");

    let oversized_replay = dir.path().join("oversized.replay.json");
    let file = std::fs::File::create(&oversized_replay).expect("create sparse file");
    file.set_len((MAX_REPLAY_LOG_BYTES as u64) + 1)
        .expect("set sparse length");
    drop(file);
    assert!(matches!(
        IslandReplayLog::load(&oversized_replay),
        Err(IslandReplayError::TooLarge { .. })
    ));
}

#[test]
fn atomic_write_with_parent_fsync_replaces_target_cleanly_without_leftover_temps() {
    let dir = tempfile::tempdir().expect("tempdir");
    let nested_dir = dir.path().join("nested").join("audit");
    let target = nested_dir.join("causal-provenance.json");

    atomic_write_with_parent_fsync(&target, b"{\"version\":1}\n").expect("initial atomic write");
    assert_eq!(
        std::fs::read(&target).expect("read initial"),
        b"{\"version\":1}\n"
    );

    atomic_write_with_parent_fsync(&target, b"{\"version\":2}\n").expect("overwrite atomic write");
    assert_eq!(
        std::fs::read(&target).expect("read overwritten"),
        b"{\"version\":2}\n"
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&target)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "atomic target should keep 0600 permissions");
    }

    let entries: Vec<_> = std::fs::read_dir(&nested_dir)
        .expect("read_dir")
        .map(|entry| {
            entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(entries, vec!["causal-provenance.json".to_string()]);

    let invalid = dir.path().join("");
    assert!(atomic_write_with_parent_fsync(&invalid, b"x").is_err());
}

#[test]
fn rate_limiter_enforces_per_ip_and_per_account_buckets_with_retry_after() {
    let clock = Arc::new(ManualClock::new(1_000));
    let limiter = RateLimiter::with_clock(
        RateLimitConfig {
            per_ip: TokenBucketConfig::new(3, 1.0),
            per_account: TokenBucketConfig::new(2, 0.5),
            max_tracked_keys: 16,
        },
        clock.clone(),
    );

    let ip_a = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10));
    let ip_b = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 11));

    assert_eq!(
        limiter.check_request(ip_a, Some("acct-1")),
        RateLimitDecision::Allowed
    );
    assert_eq!(
        limiter.check_request(ip_a, Some("acct-1")),
        RateLimitDecision::Allowed
    );
    // Account bucket is now empty (0.5 tokens/s => 2s retry-after), and rejecting
    // on acct-1 must not consume ip_a's remaining 3rd token.
    assert_eq!(
        limiter.check_request(ip_a, Some("acct-1")),
        RateLimitDecision::Limited {
            retry_after_secs: 2,
        }
    );
    assert_eq!(
        limiter.check_request(ip_a, Some("acct-2")),
        RateLimitDecision::Allowed
    );
    // ip_a has now consumed all 3 IP tokens (1.0 tokens/s => 1s retry-after).
    assert_eq!(
        limiter.check_request(ip_a, Some("acct-2")),
        RateLimitDecision::Limited {
            retry_after_secs: 1,
        }
    );
    // Distinct IP remains unaffected.
    assert_eq!(
        limiter.check_request(ip_b, Some("acct-2")),
        RateLimitDecision::Allowed
    );

    // Advance clock by 2 seconds: acct-1 refills 1 token and ip_a refills 2 tokens.
    clock.advance_ms(2_000);
    assert_eq!(
        limiter.check_request(ip_a, Some("acct-1")),
        RateLimitDecision::Allowed
    );
}

#[tokio::test]
async fn rate_limit_warp_filter_returns_429_and_retry_after_header() {
    let clock = Arc::new(ManualClock::new(0));
    let limiter = RateLimiter::with_clock(
        RateLimitConfig {
            per_ip: TokenBucketConfig::new(2, 0.5),
            per_account: TokenBucketConfig::new(2, 0.5),
            max_tracked_keys: 8,
        },
        clock.clone(),
    );

    let route = warp::path!("api" / "ping")
        .and(rate_limit_filter(limiter))
        .map(|| Box::new(warp::reply::with_status("ok", StatusCode::OK)) as Box<dyn warp::Reply>)
        .recover(|err: warp::Rejection| async move {
            if let Some(limited) = err.find::<RateLimited>() {
                return Ok::<_, std::convert::Infallible>(Box::new(rate_limited_reply(
                    limited.retry_after_secs,
                ))
                    as Box<dyn warp::Reply>);
            }
            Ok(Box::new(warp::reply::with_status(
                "unexpected",
                StatusCode::INTERNAL_SERVER_ERROR,
            )) as Box<dyn warp::Reply>)
        })
        .unify();

    for _ in 0..2 {
        let resp = warp::test::request().path("/api/ping").reply(&route).await;
        assert_eq!(resp.status(), StatusCode::OK);
    }

    let throttled = warp::test::request().path("/api/ping").reply(&route).await;
    assert_eq!(throttled.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        throttled
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok()),
        Some("2")
    );
    assert_eq!(
        throttled
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    let body: serde_json::Value =
        serde_json::from_slice(throttled.body()).expect("valid JSON 429 body");
    assert_eq!(body["retry_after_secs"], 2);

    clock.advance_ms(2_000);
    let recovered = warp::test::request().path("/api/ping").reply(&route).await;
    assert_eq!(recovered.status(), StatusCode::OK);
}

#[test]
fn validate_public_bind_auth_fails_closed_on_off_host_insecure_configs() {
    let loopback_v4 = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8080);
    let loopback_v6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 8080);
    let public_v4 = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 8080);
    let lan_v4 = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)), 8080);
    let public_v6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), 8080);

    // Loopback permits local development modes.
    assert!(validate_public_bind_auth(loopback_v4, &ReadAuth::Open, None, false).is_ok());
    assert!(validate_public_bind_auth(loopback_v6, &ReadAuth::LoopbackOnly, None, false).is_ok());

    // Off-host binds must reject ReadAuth::Open and ReadAuth::LoopbackOnly.
    for bind in [public_v4, lan_v4, public_v6] {
        assert!(matches!(
            validate_public_bind_auth(bind, &ReadAuth::Open, Some("ctrl"), true),
            Err(PublicBindAuthError::InsecureReadAuth(_))
        ));
        assert!(matches!(
            validate_public_bind_auth(bind, &ReadAuth::LoopbackOnly, Some("ctrl"), true),
            Err(PublicBindAuthError::InsecureReadAuth(_))
        ));
        assert!(matches!(
            validate_public_bind_auth(
                bind,
                &ReadAuth::BearerToken("   ".to_string()),
                Some("ctrl"),
                true
            ),
            Err(PublicBindAuthError::InsecureReadAuth(_))
        ));
        assert_eq!(
            validate_public_bind_auth(
                bind,
                &ReadAuth::BearerToken("read-secret".to_string()),
                None,
                true,
            ),
            Err(PublicBindAuthError::MissingControlToken)
        );
        assert_eq!(
            validate_public_bind_auth(
                bind,
                &ReadAuth::BearerToken("read-secret".to_string()),
                Some("  "),
                true,
            ),
            Err(PublicBindAuthError::MissingControlToken)
        );
        assert_eq!(
            validate_public_bind_auth(
                bind,
                &ReadAuth::BearerToken("read-secret".to_string()),
                Some("control-secret"),
                false,
            ),
            Err(PublicBindAuthError::TlsProxyRequired)
        );
        assert!(validate_public_bind_auth(
            bind,
            &ReadAuth::BearerToken("read-secret".to_string()),
            Some("control-secret"),
            true,
        )
        .is_ok());
    }
}

#[test]
fn moderation_suspends_and_revokes_external_account_without_harming_living_body() {
    let bad = ModerationAction::SuspendExternalAccount {
        account_id: "invalid id!".to_string(),
        reason: "spam".to_string(),
        revoke: true,
    };
    assert_eq!(
        bad.execute("audit-1", 10, "op-1"),
        Err(ModerationError::InvalidAccountId)
    );
    let empty_reason = ModerationAction::SuspendExternalAccount {
        account_id: "acct_mod".to_string(),
        reason: "   ".to_string(),
        revoke: false,
    };
    assert_eq!(
        empty_reason.execute("audit-2", 10, "op-1"),
        Err(ModerationError::EmptyReason)
    );

    let mut life = small_test_island();
    let outside_space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    let admitted = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            AdmitExternalAccountRequest {
                account_id: "acct_abusive".to_string(),
                provider_kind: "external.llm-v1".to_string(),
                fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
                minor_parent_placement: None,
                human: IslandCreateHuman {
                    name: "Kahu Rangi".to_string(),
                    biological_sex: BiologicalSex::Male,
                    birth_timestamp: "1995-03-14T00:00:00Z".to_string(),
                    age_years: 31.0,
                    height_cm: 176.0,
                    build: "Average".to_string(),
                    hair_color: "Black".to_string(),
                    eye_color: "Brown".to_string(),
                    skin_tone: "Olive".to_string(),
                    location: CreateLocation::EstateSpace(outside_space),
                    birthplace_here: true,
                    birth_latitude: 0.0,
                    birth_longitude: 0.0,
                },
            },
        )))
        .expect("admit external account")
    {
        Applied::ExternalAdmitted(admitted) => admitted,
        other => panic!("unexpected outcome: {other:?}"),
    };
    let inhabitant_id = admitted.created.agent_id;

    // 1. Temporary moderation suspension -> Disconnect to SafeSurvival without killing the body.
    let disconnect_action = ModerationAction::SuspendExternalAccount {
        account_id: "acct_abusive".to_string(),
        reason: "Rate abuse with leaked Bearer super-secret-tok and .secret_storage_key"
            .to_string(),
        revoke: false,
    };
    let (disconnect_cmd, disconnect_audit) = disconnect_action
        .execute("audit-disc-1", life.tick, "mod-operator")
        .expect("disconnect moderation executes");
    assert_eq!(
        disconnect_cmd,
        ExternalAccountLifecycleCommand::Disconnect {
            account_id: "acct_abusive".to_string(),
        }
    );
    assert_eq!(
        disconnect_audit.fallback_policy,
        DisconnectFallbackPolicy::SafeSurvival
    );
    assert!(disconnect_audit.preserves_biological_body);
    let audit_json = serde_json::to_string(&disconnect_audit).expect("serialize audit");
    assert!(!audit_json.contains("super-secret-tok"));
    assert!(!audit_json.contains("secret_storage_key"));

    life.apply_command(IslandCommand::ExternalAccountLifecycle(disconnect_cmd))
        .expect("apply disconnect");
    life.advance(60).expect("advance after disconnect");
    assert!(matches!(
        life.cognition_provider(&inhabitant_id),
        CognitionProvider::External {
            state: EmbodimentState::ActiveDisconnected,
            fallback: DisconnectFallbackPolicy::SafeSurvival,
            ..
        }
    ));
    assert!(
        life.humans
            .registry
            .get_human(&inhabitant_id)
            .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive)),
        "inhabitant must stay alive after moderation disconnect"
    );

    // 2. Permanent moderation revocation -> Revoke without killing/removing the living inhabitant.
    let revoke_action = ModerationAction::SuspendExternalAccount {
        account_id: "acct_abusive".to_string(),
        reason: "Repeated policy violation token_hash=deadbeef".to_string(),
        revoke: true,
    };
    let (revoke_cmd, revoke_audit) = revoke_action
        .execute("audit-rev-2", life.tick, "mod-operator")
        .expect("revoke moderation executes");
    assert_eq!(
        revoke_cmd,
        ExternalAccountLifecycleCommand::Revoke {
            account_id: "acct_abusive".to_string(),
        }
    );
    assert!(revoke_audit.preserves_biological_body);
    let revoke_audit_json = serde_json::to_string(&revoke_audit).expect("serialize revoke audit");
    assert!(!revoke_audit_json.contains("token_hash"));
    assert!(!revoke_audit_json.contains("deadbeef"));

    life.apply_command(IslandCommand::ExternalAccountLifecycle(revoke_cmd))
        .expect("apply revoke");
    life.advance(60).expect("advance after revoke");
    assert!(matches!(
        life.cognition_provider(&inhabitant_id),
        CognitionProvider::External {
            state: EmbodimentState::Revoked { .. },
            fallback: DisconnectFallbackPolicy::SafeSurvival,
            ..
        }
    ));
    assert!(
        life.humans
            .registry
            .get_human(&inhabitant_id)
            .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive)),
        "inhabitant must remain alive under SafeSurvival after account revocation"
    );
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct_abusive".to_string(),
            command_id: "post-revoke-cmd".to_string(),
            intent: ExternalActionIntent::Explore,
            intensity: 0.5,
        })),
        Err(CommandError::Embodiment(EmbodimentError::AccountRevoked(_)))
    ));
    assert_eq!(life.cognition_provider("Gem-D"), CognitionProvider::Native);
    assert_eq!(life.cognition_provider("Gem-K"), CognitionProvider::Native);
}

#[tokio::test]
async fn end_to_end_server_routes_snapshots_and_replay_never_expose_secrets() {
    use island::serve::auth::ControlAuth;
    use island::serve::server::{routes_with_config, ServeConfig};
    use island::serve::sim::{spawn, SimSpeed};
    use mk_engine::io::island_snapshot::save_island_snapshot;
    use std::sync::Mutex;

    let ctrl_secret = "ctrl-sentinel-secret-998877";
    let read_secret = "read-sentinel-secret-665544";
    let storage_secret = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    let cs_secret = "cs-sentinel-token-332211";
    let cs_url = "http://127.0.0.1:8002";

    let mut life = small_test_island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;
    life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
        AdmitExternalAccountRequest {
            account_id: "acct_secret_audit".to_string(),
            provider_kind: "external.llm-v1".to_string(),
            fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
            minor_parent_placement: None,
            human: IslandCreateHuman {
                name: "AuditCitizen".to_string(),
                biological_sex: BiologicalSex::Female,
                birth_timestamp: "1996-05-10T04:00:00Z".to_string(),
                age_years: 26.0,
                height_cm: 168.0,
                build: "Average".to_string(),
                hair_color: "Black".to_string(),
                eye_color: "Brown".to_string(),
                skin_tone: "Medium".to_string(),
                location: CreateLocation::EstateSpace(space),
                birthplace_here: true,
                birth_latitude: -41.3,
                birth_longitude: 174.8,
            },
        },
    )))
    .expect("admit external");
    life.advance(60).expect("advance 1 step");

    let dir = tempfile::tempdir().expect("tempdir");
    let snap_path = dir.path().join("world.mks");
    save_island_snapshot(&mut life, &snap_path).expect("save snapshot");
    let snap_bytes = std::fs::read(&snap_path).expect("read snapshot");

    let mut log = IslandReplayLog::new("a".repeat(64));
    log.record(
        life.tick,
        IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct_secret_audit".to_string(),
            command_id: format!("cmd-with-{}", cs_secret),
            intent: ExternalActionIntent::Explore,
            intensity: 0.5,
        }),
    )
    .expect("record log");
    let provenance_bytes = export_causal_provenance_json_bounded(
        &log,
        &[ctrl_secret, read_secret, storage_secret, cs_secret, cs_url],
    )
    .expect("export bounded provenance");
    let provenance_json = String::from_utf8_lossy(&provenance_bytes);

    let (population, _) =
        island::population::IslandHumanPopulation::open(dir.path(), [9u8; 32]).expect("open pop");
    let pop = Arc::new(Mutex::new(population));
    let handle = spawn(life, SimSpeed::RealTime);
    let mut cfg = ServeConfig::local(ControlAuth::BearerToken(ctrl_secret.to_string()));
    cfg.reads = ReadAuth::BearerToken(read_secret.to_string());
    let filter = routes_with_config(pop, Some(handle.clone()), cfg);

    let auth_header = format!("Bearer {read_secret}");
    for path in [
        "/api/world",
        "/api/status",
        "/api/health",
        "/api/version",
        "/api/properties",
        "/api/economy",
        "/api/timeline",
    ] {
        let resp = warp::test::request()
            .method("GET")
            .path(path)
            .header("authorization", auth_header.as_str())
            .reply(&filter)
            .await;
        let body = String::from_utf8_lossy(resp.body());
        for secret in [ctrl_secret, read_secret, storage_secret, cs_secret, cs_url] {
            assert!(
                !body.contains(secret),
                "endpoint {path} leaked secret sentinel {secret}"
            );
        }
    }

    for secret in [ctrl_secret, read_secret, storage_secret, cs_secret, cs_url] {
        assert!(
            !snap_bytes
                .windows(secret.len())
                .any(|w| w == secret.as_bytes()),
            "snapshot leaked raw secret {secret}"
        );
        assert!(
            !provenance_json.contains(secret),
            "provenance export leaked secret {secret}"
        );
    }
    drop(handle);
}
