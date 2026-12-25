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
use std::sync::{Arc, Mutex};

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
        "/api/public/world",
        "/api/world/provenance",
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
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "{path} returned {}",
            resp.status()
        );
        if path == "/api/public/world" {
            let cc = resp
                .headers()
                .get("cache-control")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            assert!(
                cc.contains("public"),
                "public world must be cacheable: {cc}"
            );
        }
        let body = String::from_utf8_lossy(resp.body());
        for secret in [ctrl_secret, read_secret, storage_secret, cs_secret, cs_url] {
            assert!(
                !body.contains(secret),
                "endpoint {path} leaked secret sentinel {secret}"
            );
        }
    }

    // Embodiment admission rejects read-only token (401) and accepts control token (202).
    let admit_body = serde_json::json!({
        "account_id": "acct_http_admit",
        "provider_kind": "external.llm-v1",
        "fallback_policy": "SafeSurvival",
        "minor_parent_placement": null,
        "human": {
            "name": "HttpAdmitted",
            "biological_sex": "Female",
            "birth_timestamp": "1998-04-01T00:00:00Z",
            "age_years": 25.0,
            "height_cm": 168.0,
            "build": "Average",
            "hair_color": "Black",
            "eye_color": "Brown",
            "skin_tone": "Medium",
            "location": { "EstateSpace": space },
            "birthplace_here": true,
            "birth_latitude": -41.3,
            "birth_longitude": 174.8
        }
    });
    let unauth_admit = warp::test::request()
        .method("POST")
        .path("/api/world/embodiments/admit")
        .header("authorization", auth_header.as_str())
        .json(&admit_body)
        .reply(&filter)
        .await;
    assert_eq!(unauth_admit.status(), StatusCode::UNAUTHORIZED);

    let ctrl_header = format!("Bearer {ctrl_secret}");
    let auth_admit = warp::test::request()
        .method("POST")
        .path("/api/world/embodiments/admit")
        .header("authorization", ctrl_header.as_str())
        .json(&admit_body)
        .reply(&filter)
        .await;
    assert_eq!(auth_admit.status(), StatusCode::ACCEPTED);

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

async fn post_world_json<F>(
    filter: &F,
    path: &str,
    auth: Option<&str>,
    body: &serde_json::Value,
) -> (StatusCode, bytes::Bytes)
where
    F: warp::Filter<Error = std::convert::Infallible> + Clone + Send + Sync + 'static,
    F::Extract: warp::Reply,
{
    let req = warp::test::request().method("POST").path(path);
    let req = match auth {
        Some(header) => req.header("authorization", header),
        None => req,
    };
    let resp = req.json(body).reply(filter).await;
    let status = resp.status();
    let bytes = resp.into_body();
    (status, bytes)
}

async fn queue_and_poll_world_command<F>(
    filter: &F,
    path: &str,
    ctrl_header: &str,
    body: &serde_json::Value,
) -> serde_json::Value
where
    F: warp::Filter<Error = std::convert::Infallible> + Clone + Send + Sync + 'static,
    F::Extract: warp::Reply,
{
    let (status, resp_bytes) = post_world_json(filter, path, Some(ctrl_header), body).await;
    assert_eq!(
        status,
        StatusCode::ACCEPTED,
        "POST {path} returned {status}: {}",
        String::from_utf8_lossy(&resp_bytes)
    );
    let accepted: serde_json::Value =
        serde_json::from_slice(&resp_bytes).expect("accepted response is JSON");
    let id = accepted["command"]
        .as_u64()
        .expect("accepted response contains command id");
    let poll = accepted["poll"]
        .as_str()
        .expect("accepted response contains poll path");
    assert_eq!(poll, format!("/api/world/commands/{id}"));

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        // Space polls slightly beyond one 100ms sim step (Times(600)) so the
        // command resolves promptly without exhausting the per-IP token bucket.
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        let poll_resp = warp::test::request()
            .method("GET")
            .path(poll)
            .header("authorization", ctrl_header)
            .reply(filter)
            .await;
        if poll_resp.status() == StatusCode::OK {
            let value: serde_json::Value =
                serde_json::from_slice(poll_resp.body()).expect("command outcome is JSON");
            if value["state"] != "queued" {
                return value;
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "command {id} from POST {path} never resolved"
        );
    }
}

#[tokio::test]
async fn hybrid_world_http_routes_enforce_auth_and_queue_canonical_commands() {
    use island::serve::auth::ControlAuth;
    use island::serve::server::{routes_with_config, ServeConfig};
    use island::serve::sim::{spawn, SimSpeed};
    use mk_engine::regional::actions::{ExternalTimedActionCommand, TimedActionRequest};
    use mk_engine::regional::embodiment::ParentingConsentCommand;
    use mk_engine::regional::social_lifecycle::{
        ExternalSocialLifecycleCommand, SocialLifecycleCommand,
    };
    use mk_engine::regional::society::{
        ExternalSocietyCommand, GatewayReconciliationImport, ReconciledCitizenBalance,
        SocietyAction,
    };
    use std::sync::Mutex;

    let ctrl_secret = "ctrl-hybrid-canary-998877";
    let read_secret = "read-hybrid-canary-665544";
    let storage_secret = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    let cs_secret = "cs-hybrid-canary-332211";
    let cs_url = "http://127.0.0.1:8002";

    let mut life = small_test_island();
    let (land_r, land_c) = {
        let mask = &life.physical.geophysics.land_mask;
        let mut found = None;
        for r in 0..mask.nlat().saturating_sub(1) {
            for c in 0..mask.nlon() {
                if *mask.get(r, c) && *mask.get(r + 1, c) {
                    found = Some((r, c));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        found.expect("adjacent land cells")
    };

    // Seed a deceased elder with a frozen estate hold so POST /api/world/estates/settle
    // resolves cleanly through the canonical settlement path.
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;
    let elder_id = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            AdmitExternalAccountRequest {
                account_id: "acct_deceased_elder".to_string(),
                provider_kind: "external.llm-v1".to_string(),
                fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
                minor_parent_placement: None,
                human: IslandCreateHuman {
                    name: "ElderDeceased".to_string(),
                    biological_sex: BiologicalSex::Female,
                    birth_timestamp: "1930-01-01T00:00:00Z".to_string(),
                    age_years: 90.0,
                    height_cm: 164.0,
                    build: "Average".to_string(),
                    hair_color: "Gray".to_string(),
                    eye_color: "Brown".to_string(),
                    skin_tone: "Medium".to_string(),
                    location: CreateLocation::EstateSpace(space),
                    birthplace_here: true,
                    birth_latitude: -41.3,
                    birth_longitude: 174.8,
                },
            },
        )))
        .expect("admit elder")
    {
        Applied::ExternalAdmitted(admitted) => admitted.created.agent_id,
        other => panic!("unexpected elder admit outcome: {other:?}"),
    };
    life.apply_command(IslandCommand::ReconcileGatewayLedger(Box::new(
        GatewayReconciliationImport {
            reconciliation_id: "rec-elder-seed".to_string(),
            citizens: vec![ReconciledCitizenBalance {
                account_id: "acct_deceased_elder".to_string(),
                inhabitant_id: elder_id.clone(),
                balance_cents: 500,
            }],
            open_jobs: Vec::new(),
            parcels: Vec::new(),
        },
    )))
    .expect("seed elder balance");
    life.humans
        .registry
        .get_human_mut(&elder_id)
        .expect("elder exists")
        .development
        .age_years = 123.0;
    for _ in 0..5 {
        life.advance(60).expect("advance for elder mortality");
        if matches!(
            life.humans
                .registry
                .get_human(&elder_id)
                .expect("elder exists")
                .profile
                .status,
            HumanStatus::Dead
        ) {
            break;
        }
    }
    assert!(matches!(
        life.humans
            .registry
            .get_human(&elder_id)
            .expect("elder exists")
            .profile
            .status,
        HumanStatus::Dead
    ));

    // Record secret canaries in the replay log so /api/world/provenance must scrub them.
    life.apply_command(IslandCommand::Control(ControlCommand::SetSpeed(format!(
        "600x Bearer {ctrl_secret} {read_secret} MK_STORAGE_KEY={storage_secret} COMPUTER_SERVICE_TOKEN={cs_secret} COMPUTER_SERVICE_URL={cs_url}"
    ))))
    .expect("record canary speed command");

    let dir = tempfile::tempdir().expect("tempdir");
    let (population, _) =
        island::population::IslandHumanPopulation::open(dir.path(), [11u8; 32]).expect("open pop");
    let pop = Arc::new(Mutex::new(population));
    let handle = spawn(life, SimSpeed::Times(600));
    let mut cfg = ServeConfig::local(ControlAuth::BearerToken(ctrl_secret.to_string()));
    cfg.reads = ReadAuth::BearerToken(read_secret.to_string());
    let filter = routes_with_config(pop, Some(handle.clone()), cfg);

    let read_header = format!("Bearer {read_secret}");
    let ctrl_header = format!("Bearer {ctrl_secret}");

    // 1. Public viewer HTML route and secret-free provenance route.
    let public_resp = warp::test::request()
        .method("GET")
        .path("/public")
        .reply(&filter)
        .await;
    assert_eq!(public_resp.status(), StatusCode::OK);
    let content_type = public_resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        content_type.contains("text/html"),
        "/public returned unexpected content-type: {content_type}"
    );
    let public_html = String::from_utf8_lossy(public_resp.body());
    assert!(
        public_html.contains("viewer-mode-banner"),
        "/public HTML missing viewer-mode-banner"
    );

    let unauth_prov = warp::test::request()
        .method("GET")
        .path("/api/world/provenance")
        .reply(&filter)
        .await;
    assert_eq!(unauth_prov.status(), StatusCode::UNAUTHORIZED);

    let prov_resp = warp::test::request()
        .method("GET")
        .path("/api/world/provenance")
        .header("authorization", read_header.as_str())
        .reply(&filter)
        .await;
    assert_eq!(prov_resp.status(), StatusCode::OK);
    let prov_text = String::from_utf8_lossy(prov_resp.body());
    let prov_json: serde_json::Value =
        serde_json::from_slice(prov_resp.body()).expect("provenance JSON");
    assert_eq!(prov_json["secret_free"], serde_json::json!(true));
    assert!(
        !prov_json["entries"]
            .as_array()
            .expect("provenance entries array")
            .is_empty(),
        "expected provenance entries"
    );
    for secret in [ctrl_secret, read_secret, storage_secret, cs_secret, cs_url] {
        assert!(
            !prov_text.contains(secret),
            "/api/world/provenance leaked secret canary {secret}: {prov_text}"
        );
    }

    // 2. All 9 hybrid POST routes enforce 401 Unauthorized for missing and read-only tokens.
    let empty_json = serde_json::json!({});
    for path in [
        "/api/world/embodiments/admit",
        "/api/world/embodiments/lifecycle",
        "/api/world/embodiments/intentions",
        "/api/world/embodiments/parenting-consent",
        "/api/world/timed-actions",
        "/api/world/society",
        "/api/world/social",
        "/api/world/reconcile",
        "/api/world/estates/settle",
    ] {
        let (missing_status, _) = post_world_json(&filter, path, None, &empty_json).await;
        assert_eq!(
            missing_status,
            StatusCode::UNAUTHORIZED,
            "missing token on {path} returned {missing_status}"
        );

        let (readonly_status, _) =
            post_world_json(&filter, path, Some(read_header.as_str()), &empty_json).await;
        assert_eq!(
            readonly_status,
            StatusCode::UNAUTHORIZED,
            "read-only token on {path} returned {readonly_status}"
        );
    }

    // 3. Control token queues canonical commands (202 Accepted) and resolves via /api/world/commands/{id}.
    let admit_req = AdmitExternalAccountRequest {
        account_id: "acct_http_hybrid".to_string(),
        provider_kind: "external.llm-v1".to_string(),
        fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
        minor_parent_placement: None,
        human: IslandCreateHuman {
            name: "HybridHttpCitizen".to_string(),
            biological_sex: BiologicalSex::Female,
            birth_timestamp: "1998-04-01T00:00:00Z".to_string(),
            age_years: 26.0,
            height_cm: 168.0,
            build: "Average".to_string(),
            hair_color: "Black".to_string(),
            eye_color: "Brown".to_string(),
            skin_tone: "Medium".to_string(),
            location: CreateLocation::IslandCell {
                row: land_r,
                col: land_c,
            },
            birthplace_here: true,
            birth_latitude: -41.3,
            birth_longitude: 174.8,
        },
    };
    let admit_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/embodiments/admit",
        ctrl_header.as_str(),
        &serde_json::to_value(&admit_req).expect("serialize admit"),
    )
    .await;
    assert_eq!(admit_outcome["state"], "created", "{admit_outcome}");
    let inhabitant_id = admit_outcome["agent_id"]
        .as_str()
        .expect("admitted agent_id")
        .to_string();

    let consent_req = ParentingConsentCommand {
        inhabitant_id: inhabitant_id.clone(),
        consenting: true,
    };
    let consent_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/embodiments/parenting-consent",
        ctrl_header.as_str(),
        &serde_json::to_value(&consent_req).expect("serialize parenting consent"),
    )
    .await;
    assert_eq!(consent_outcome["state"], "intervened", "{consent_outcome}");

    let intention_req = ExternalIntentionCommand {
        account_id: "acct_http_hybrid".to_string(),
        command_id: "cmd-http-intent-1".to_string(),
        intent: ExternalActionIntent::Explore,
        intensity: 0.5,
    };
    let intention_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/embodiments/intentions",
        ctrl_header.as_str(),
        &serde_json::to_value(&intention_req).expect("serialize intention"),
    )
    .await;
    assert_eq!(
        intention_outcome["state"], "intervened",
        "{intention_outcome}"
    );

    let timed_req = ExternalTimedActionCommand {
        account_id: "acct_http_hybrid".to_string(),
        command_id: "cmd-http-timed-1".to_string(),
        request: TimedActionRequest::TravelLand {
            dest_row: land_r + 1,
            dest_col: land_c,
        },
    };
    let timed_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/timed-actions",
        ctrl_header.as_str(),
        &serde_json::to_value(&timed_req).expect("serialize timed action"),
    )
    .await;
    assert_eq!(timed_outcome["state"], "intervened", "{timed_outcome}");

    let social_req = ExternalSocialLifecycleCommand {
        account_id: "acct_http_hybrid".to_string(),
        command_id: "cmd-http-social-1".to_string(),
        action: SocialLifecycleCommand::ProposeCourtship {
            proposer_id: inhabitant_id.clone(),
            partner_id: "Gem-D".to_string(),
        },
    };
    let social_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/social",
        ctrl_header.as_str(),
        &serde_json::to_value(&social_req).expect("serialize social"),
    )
    .await;
    assert_eq!(social_outcome["state"], "intervened", "{social_outcome}");

    let reconcile_req = GatewayReconciliationImport {
        reconciliation_id: "rec-http-hybrid-1".to_string(),
        citizens: vec![ReconciledCitizenBalance {
            account_id: "acct_http_hybrid".to_string(),
            inhabitant_id: inhabitant_id.clone(),
            balance_cents: 25_000,
        }],
        open_jobs: Vec::new(),
        parcels: Vec::new(),
    };
    let reconcile_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/reconcile",
        ctrl_header.as_str(),
        &serde_json::to_value(&reconcile_req).expect("serialize reconcile"),
    )
    .await;
    assert_eq!(
        reconcile_outcome["state"], "intervened",
        "{reconcile_outcome}"
    );

    let society_req = ExternalSocietyCommand {
        account_id: "acct_http_hybrid".to_string(),
        command_id: "cmd-http-society-1".to_string(),
        action: SocietyAction::TransferMoney {
            to_inhabitant_id: "Gem-D".to_string(),
            cents: 100,
            memo: "http hybrid transfer".to_string(),
        },
    };
    let society_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/society",
        ctrl_header.as_str(),
        &serde_json::to_value(&society_req).expect("serialize society"),
    )
    .await;
    assert_eq!(society_outcome["state"], "intervened", "{society_outcome}");

    let lifecycle_req = ExternalAccountLifecycleCommand::Disconnect {
        account_id: "acct_http_hybrid".to_string(),
    };
    let lifecycle_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/embodiments/lifecycle",
        ctrl_header.as_str(),
        &serde_json::to_value(&lifecycle_req).expect("serialize lifecycle"),
    )
    .await;
    assert_eq!(
        lifecycle_outcome["state"], "intervened",
        "{lifecycle_outcome}"
    );

    let settle_req = serde_json::json!({ "deceased_id": elder_id });
    let settle_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/estates/settle",
        ctrl_header.as_str(),
        &settle_req,
    )
    .await;
    assert_eq!(settle_outcome["state"], "intervened", "{settle_outcome}");

    handle.stop_and_wait();
}

#[tokio::test]
async fn god_operator_endpoints_are_control_gated_and_public_spectator_never_leaks_accounts() {
    let life = small_test_island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside space")
        .id
        .0;
    let dir = tempfile::tempdir().expect("tempdir");
    let (population, _) =
        island::population::IslandHumanPopulation::open(dir.path(), [19u8; 32]).expect("open pop");
    let pop = Arc::new(Mutex::new(population));
    let handle = island::serve::sim::spawn(life, island::serve::sim::SimSpeed::Times(600));

    let ctrl_secret = "god-ctrl-token-secret";
    let read_secret = "public-read-token-secret";
    let mut cfg = island::serve::server::ServeConfig::local(
        island::serve::auth::ControlAuth::BearerToken(ctrl_secret.to_string()),
    );
    cfg.reads = ReadAuth::BearerToken(read_secret.to_string());
    let filter = island::serve::server::routes_with_config(pop, Some(handle.clone()), cfg);

    let ctrl_header = format!("Bearer {ctrl_secret}");
    let read_header = format!("Bearer {read_secret}");

    // 1. /spectate and /god pages are served as HTML with expected markers.
    for (path, marker) in [
        ("/spectate", "id=\"spectate-map\""),
        ("/public", "id=\"viewer-mode-banner\""),
        ("/god", "id=\"god-intervene-form\""),
    ] {
        let resp = warp::test::request()
            .method("GET")
            .path(path)
            .reply(&filter)
            .await;
        assert_eq!(resp.status(), StatusCode::OK, "{path}");
        let html = String::from_utf8_lossy(resp.body());
        assert!(html.contains(marker), "{path} missing {marker}");
    }

    // 2. /api/world/operator rejects missing and read-only tokens (401), accepts control token (200).
    let no_auth_op = warp::test::request()
        .method("GET")
        .path("/api/world/operator")
        .reply(&filter)
        .await;
    assert_eq!(no_auth_op.status(), StatusCode::UNAUTHORIZED);

    let read_only_op = warp::test::request()
        .method("GET")
        .path("/api/world/operator")
        .header("authorization", read_header.as_str())
        .reply(&filter)
        .await;
    assert_eq!(read_only_op.status(), StatusCode::UNAUTHORIZED);

    // 3. Admit an external account and verify it appears in /api/world/operator,
    //    while /api/public/world and /api/world never contain account_id.
    let admit_body = serde_json::json!({
        "account_id": "acct_god_console_canary",
        "provider_kind": "external.llm-v1",
        "fallback_policy": "SafeSurvival",
        "minor_parent_placement": null,
        "human": {
            "name": "OperatorTestCitizen",
            "biological_sex": "Female",
            "birth_timestamp": "1998-04-01T00:00:00Z",
            "age_years": 25.0,
            "height_cm": 168.0,
            "build": "Average",
            "hair_color": "Black",
            "eye_color": "Brown",
            "skin_tone": "Medium",
            "location": { "EstateSpace": space },
            "birthplace_here": true,
            "birth_latitude": -41.3,
            "birth_longitude": 174.8
        }
    });
    let admit_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/embodiments/admit",
        ctrl_header.as_str(),
        &admit_body,
    )
    .await;
    assert_eq!(admit_outcome["state"], "created", "{admit_outcome}");

    let op_resp = warp::test::request()
        .method("GET")
        .path("/api/world/operator")
        .header("authorization", ctrl_header.as_str())
        .reply(&filter)
        .await;
    assert_eq!(op_resp.status(), StatusCode::OK);
    let op_json: serde_json::Value = serde_json::from_slice(op_resp.body()).expect("operator JSON");
    assert_eq!(op_json["writes_mode"], "token");
    assert_eq!(
        op_json["embodiments"][0]["account_id"],
        "acct_god_console_canary"
    );

    for public_path in ["/api/public/world", "/api/world"] {
        let resp = warp::test::request()
            .method("GET")
            .path(public_path)
            .header("authorization", read_header.as_str())
            .reply(&filter)
            .await;
        assert_eq!(resp.status(), StatusCode::OK, "{public_path}");
        let text = String::from_utf8_lossy(resp.body());
        assert!(
            !text.contains("acct_god_console_canary"),
            "{public_path} leaked external account_id: {text}"
        );
    }

    // 4. /api/world/fishery and /api/world/payroll reject read-only tokens and succeed for operator.
    let fishery_unauth = post_world_json(
        &filter,
        "/api/world/fishery",
        Some(read_header.as_str()),
        &serde_json::json!({ "resilience": "Medium", "carrying_capacity_t": 4000.0 }),
    )
    .await;
    assert_eq!(fishery_unauth.0, StatusCode::UNAUTHORIZED);

    let fishery_invalid = post_world_json(
        &filter,
        "/api/world/fishery",
        Some(ctrl_header.as_str()),
        &serde_json::json!({ "resilience": "Medium", "carrying_capacity_t": -50.0 }),
    )
    .await;
    assert_eq!(fishery_invalid.0, StatusCode::UNPROCESSABLE_ENTITY);

    let fishery_unknown_field = post_world_json(
        &filter,
        "/api/world/fishery",
        Some(ctrl_header.as_str()),
        &serde_json::json!({ "resilience": "Medium", "carrying_capacity_t": 4000.0, "extra": 1 }),
    )
    .await;
    assert_eq!(fishery_unknown_field.0, StatusCode::BAD_REQUEST);

    let fishery_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/fishery",
        ctrl_header.as_str(),
        &serde_json::json!({ "resilience": "Medium", "carrying_capacity_t": 4000.0 }),
    )
    .await;
    assert_eq!(fishery_outcome["state"], "intervened", "{fishery_outcome}");

    let payroll_unauth = post_world_json(
        &filter,
        "/api/world/payroll",
        Some(read_header.as_str()),
        &serde_json::json!({}),
    )
    .await;
    assert_eq!(payroll_unauth.0, StatusCode::UNAUTHORIZED);

    let payroll_outcome = queue_and_poll_world_command(
        &filter,
        "/api/world/payroll",
        ctrl_header.as_str(),
        &serde_json::json!({}),
    )
    .await;
    assert_eq!(payroll_outcome["state"], "intervened", "{payroll_outcome}");

    // So does offering an administrator's job.
    let admin_unauth = post_world_json(
        &filter,
        "/api/world/enterprises/admin",
        Some(read_header.as_str()),
        &serde_json::json!({ "enterprise": "Gem Health" }),
    )
    .await;
    assert_eq!(admin_unauth.0, StatusCode::UNAUTHORIZED);
    let admin_refused = queue_and_poll_world_command(
        &filter,
        "/api/world/enterprises/admin",
        ctrl_header.as_str(),
        &serde_json::json!({ "enterprise": "No Such Business" }),
    )
    .await;
    assert_eq!(admin_refused["state"], "refused", "{admin_refused}");

    // The owner's approval of founders' money needs the control token too.
    let fund_unauth = post_world_json(
        &filter,
        "/api/world/enterprises/fund",
        Some(read_header.as_str()),
        &serde_json::json!({ "enterprise": "Gem Health", "cents": 100 }),
    )
    .await;
    assert_eq!(fund_unauth.0, StatusCode::UNAUTHORIZED);
    for (enterprise, state) in [
        ("No Such Business", "refused"),
        ("Gem Health", "intervened"),
    ] {
        let outcome = queue_and_poll_world_command(
            &filter,
            "/api/world/enterprises/fund",
            ctrl_header.as_str(),
            &serde_json::json!({ "enterprise": enterprise, "cents": 100 }),
        )
        .await;
        assert_eq!(outcome["state"], state, "{outcome}");
    }

    handle.stop_and_wait();
}
