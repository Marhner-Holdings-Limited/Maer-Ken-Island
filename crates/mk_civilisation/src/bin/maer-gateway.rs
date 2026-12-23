//! Loopback-only closed-alpha HTTP gateway. Admission and revocation are local
//! operator commands, never public API operations.
#[path = "gateway/participant.rs"]
mod participant;
use mk_civilisation::{AgentAction, Error, Position, Store, StoreError};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    env,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Instant,
};
use warp::{http::StatusCode, hyper::body::Bytes, Filter, Reply};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    command_id: String,
    action: AgentAction,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReconcileRequest {
    reconciliation_id: String,
    #[serde(default)]
    scenario_digest: Option<String>,
}

fn respond(status: StatusCode, value: Value) -> warp::reply::Response {
    warp::http::Response::builder()
        .status(status)
        .header("Content-Type", "application/json")
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("X-Frame-Options", "DENY")
        .header("Referrer-Policy", "no-referrer")
        .body(Bytes::from(value.to_string()))
        .expect("validated JSON response headers")
        .into_response()
}

#[derive(Clone)]
struct GatewayRateLimiter {
    burst: f64,
    refill_per_sec: f64,
    origin: Instant,
    buckets: Arc<Mutex<BTreeMap<String, (f64, u64)>>>,
}

impl GatewayRateLimiter {
    fn from_env() -> Self {
        let burst = env::var("MAER_GATEWAY_RATE_LIMIT_BURST")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(120);
        let per_min = env::var("MAER_GATEWAY_RATE_LIMIT_PER_MIN")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(120);
        Self::new(burst, per_min)
    }

    fn new(burst: u64, per_min: u64) -> Self {
        Self {
            burst: burst as f64,
            refill_per_sec: (per_min as f64) / 60.0,
            origin: Instant::now(),
            buckets: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    fn key_for(remote: Option<SocketAddr>) -> String {
        remote
            .map(|addr| addr.ip().to_string())
            .unwrap_or_else(|| "unknown-peer".to_string())
    }

    fn check(&self, remote: Option<SocketAddr>) -> Result<(), u64> {
        let now_ms = self.origin.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
        self.check_at(&Self::key_for(remote), now_ms)
    }

    fn check_at(&self, key: &str, now_ms: u64) -> Result<(), u64> {
        let mut map = self.buckets.lock().unwrap_or_else(|p| p.into_inner());
        if !map.contains_key(key) && map.len() >= 4096 {
            if let Some(oldest) = map
                .iter()
                .min_by_key(|(_, (_, last_ms))| *last_ms)
                .map(|(k, _)| k.clone())
            {
                map.remove(&oldest);
            }
        }
        let entry = map.entry(key.to_string()).or_insert((self.burst, now_ms));
        let elapsed_s = now_ms.saturating_sub(entry.1) as f64 / 1000.0;
        let tokens = (entry.0 + elapsed_s * self.refill_per_sec).min(self.burst);
        entry.1 = now_ms;
        if tokens >= 1.0 {
            entry.0 = tokens - 1.0;
            Ok(())
        } else {
            entry.0 = tokens;
            let needed = (1.0 - tokens) / self.refill_per_sec;
            Err((needed.ceil() as u64).max(1))
        }
    }
}

fn rate_limited_response(retry_after_s: u64) -> warp::reply::Response {
    let mut resp = respond(
        StatusCode::TOO_MANY_REQUESTS,
        json!({"error": "rate_limited", "retry_after_seconds": retry_after_s}),
    );
    if let Ok(val) = warp::http::HeaderValue::from_str(&retry_after_s.to_string()) {
        resp.headers_mut().insert("Retry-After", val);
    }
    resp
}

fn error(e: StoreError) -> warp::reply::Response {
    let (status, code) = match e {
        StoreError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
        StoreError::Domain(Error::Forbidden) => (StatusCode::FORBIDDEN, "forbidden"),
        StoreError::Domain(Error::Unknown) => (StatusCode::NOT_FOUND, "not_found"),
        StoreError::Domain(Error::Invalid) => (StatusCode::BAD_REQUEST, "invalid"),
        StoreError::Domain(Error::Insufficient) => (StatusCode::CONFLICT, "insufficient_funds"),
        StoreError::Conflict
        | StoreError::ReconciledToCanonical
        | StoreError::Domain(Error::Duplicate | Error::State) => (StatusCode::CONFLICT, "conflict"),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
    };
    respond(status, json!({"error":code}))
}

fn bearer(header: &Option<String>) -> Result<&str, StoreError> {
    header
        .as_deref()
        .and_then(|s| s.strip_prefix("Bearer "))
        .ok_or(StoreError::Unauthorized)
}

fn constant_time_token_eq(provided: &str, expected: &str) -> bool {
    let provided_hash = blake3::hash(provided.as_bytes());
    let expected_hash = blake3::hash(expected.as_bytes());
    let mut diff = 0u8;
    for (&a, &b) in provided_hash
        .as_bytes()
        .iter()
        .zip(expected_hash.as_bytes())
    {
        diff |= a ^ b;
    }
    diff == 0
}

fn authorize_operator(header: &Option<String>, expected: Option<&str>) -> Result<(), StoreError> {
    let Some(expected) = expected.filter(|t| !t.trim().is_empty()) else {
        return Err(StoreError::Domain(Error::Forbidden));
    };
    let provided = bearer(header)?;
    if !constant_time_token_eq(provided, expected) {
        return Err(StoreError::Unauthorized);
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 5 {
        return Err("usage: maer-gateway DB TREASURY STARTER serve PORT | issue-participant ACCOUNT INHABITANT | bind-existing ACCOUNT INHABITANT | provision OWNER AGENT | rotate AGENT | revoke AGENT | reconcile RECONCILIATION_ID [SCENARIO_DIGEST] | reconciliation-status | rollback-status | rollback-repair".into());
    }
    let treasury = args[2].parse().map_err(|_| "invalid treasury")?;
    let starter = args[3].parse().map_err(|_| "invalid starter")?;
    let mut store = Store::open(&args[1], treasury, starter).map_err(|e| format!("{e:?}"))?;
    if args[4] == "serve" && store.terrain_overlay().is_none() {
        return Err("world has no canonical terrain binding; run maer-terrain-overlay with the trusted island export before serving".into());
    }
    match (args[4].as_str(), args.len()) {
        ("bind-existing", 7) => {
            let mut binding = participant::live_binding(&args[5], &args[6])
                .map_err(|_| "cannot verify live regional binding")?;
            binding.starter_grant_issued = true;
            store
                .bind_embodiment(&binding)
                .map_err(|e| format!("{e:?}"))?;
        }
        ("issue-participant", 7) => {
            let binding = participant::live_binding(&args[5], &args[6])
                .map_err(|_| "cannot verify live regional binding")?;
            let token = store
                .issue_participant(&binding)
                .map_err(|e| format!("{e:?}"))?;
            println!("{token}");
        }
        ("provision", 7) => {
            let token = store
                .provision(&args[5], &args[6])
                .map_err(|e| format!("{e:?}"))?;
            println!("{token}");
        }
        ("rotate", 6) => {
            let token = store
                .rotate_credential(&args[5])
                .map_err(|e| format!("{e:?}"))?;
            println!("{token}");
        }
        ("revoke", 6) => {
            store.revoke(&args[5]).map_err(|e| format!("{e:?}"))?;
            println!("revoked");
        }
        ("reconcile", 6) => {
            let import = store
                .export_reconciliation_import(&args[5])
                .map_err(|e| format!("{e:?}"))?;
            let encoded = serde_json::to_string(&import).map_err(|e| e.to_string())?;
            println!("{encoded}");
        }
        ("reconcile", 7) => {
            let import = store
                .export_reconciliation_import_with_digest(&args[5], &args[6])
                .map_err(|e| format!("{e:?}"))?;
            let encoded = serde_json::to_string(&import).map_err(|e| e.to_string())?;
            println!("{encoded}");
        }
        ("reconciliation-status", 5) => {
            let reconciled = store.is_reconciled().map_err(|e| format!("{e:?}"))?;
            let marker = store
                .reconciliation_marker()
                .map_err(|e| format!("{e:?}"))?;
            println!("{}", json!({"reconciled": reconciled, "marker": marker}));
        }
        ("rollback-status", 5) => {
            let plan = participant::rollback_status(&store)?;
            println!("{}", json!({"in_step": plan.in_step(), "plan": plan}));
        }
        ("rollback-repair", 5) => {
            let repaired = participant::rollback_repair(&mut store)?;
            println!("{}", json!({"repaired": repaired}));
        }
        ("serve", 6) => {
            let port: u16 = args[5].parse().map_err(|_| "invalid port")?;
            if port == 0 {
                return Err("port must be nonzero".into());
            }
            let overlay = store
                .terrain_overlay()
                .expect("terrain binding was checked");
            let terrain = Bytes::from(
                store
                    .terrain_bytes()
                    .map_err(|e| format!("{e:?}"))?
                    .ok_or("world terrain bytes are missing")?,
            );
            if blake3::hash(&terrain).to_hex().as_str() != overlay.terrain_digest {
                return Err("world terrain bytes do not match the verified terrain digest".into());
            }
            let etag = format!("\"{}\"", overlay.terrain_digest);
            let map = warp::path!("v1" / "map" / "terrain")
                .and(warp::get())
                .and(warp::header::optional::<String>("if-none-match"))
                .map(move |requested: Option<String>| {
                    let unchanged = requested.as_deref().is_some_and(|value| {
                        value
                            .split(',')
                            .map(str::trim)
                            .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
                    });
                    let (status, bytes) = if unchanged {
                        (StatusCode::NOT_MODIFIED, Bytes::new())
                    } else {
                        (StatusCode::OK, terrain.clone())
                    };
                    warp::http::Response::builder()
                        .status(status)
                        .header("Content-Type", "application/octet-stream")
                        .header("Cache-Control", "public, no-cache")
                        .header("ETag", &etag)
                        .body(bytes)
                        .expect("validated terrain response headers")
                });
            let state = Arc::new(Mutex::new(store));
            let revocations = state.clone();
            let participant = participant::routes(state.clone());
            let db = warp::any().map(move || state.clone());
            let map_cell = warp::path!("v1" / "map" / "cell")
                .and(warp::get())
                .and(warp::query::<Position>())
                .and(db.clone())
                .map(|position, db: Arc<Mutex<Store>>| {
                    let result = db
                        .lock()
                        .map_err(|_| StoreError::Corrupt)
                        .and_then(|mut store| store.public_cell(position));
                    match result {
                        Ok(cell) => respond(StatusCode::OK, json!(cell)),
                        Err(e) => error(e),
                    }
                });
            let auth = warp::header::optional::<String>("authorization");
            let health = warp::path("health")
                .and(warp::path::end())
                .and(warp::get())
                .map(|| respond(StatusCode::OK, json!({"status":"ok","mode":"closed-alpha"})));
            let regional = env::var_os("MAER_ISLAND_PORT").is_some();
            let me = warp::path!("v1" / "me")
                .and(warp::get())
                .and(auth)
                .and(db.clone())
                .map(move |header: Option<String>, db: Arc<Mutex<Store>>| {
                    if regional {
                        return match bearer(&header).and_then(|token| db.lock().map_err(|_| StoreError::Corrupt)?.participant_binding(token)) {
                            Ok(binding) => respond(StatusCode::OK, json!({"agent":binding.account_id,"inhabitant_id":binding.inhabitant_id})),
                            Err(e) => error(e),
                        };
                    }
                    let result = (|| {
                        let token = bearer(&header)?;
                        let mut store = db.lock().map_err(|_| StoreError::Corrupt)?;
                        store.agent_view(token)
                    })();
                    match result {
                        Ok(view) => respond(StatusCode::OK, json!(view)),
                        Err(e) => error(e),
                    }
                });
            let operator_token = Arc::new(
                env::var("MAER_OPERATOR_TOKEN")
                    .ok()
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty()),
            );
            let op_token_reconcile = operator_token.clone();
            let op_token_status = operator_token;
            let me_rotate = warp::path!("v1" / "me" / "rotate")
                .and(warp::post())
                .and(auth)
                .and(db.clone())
                .map(|header: Option<String>, db: Arc<Mutex<Store>>| {
                    let result = (|| {
                        let token = bearer(&header)?;
                        let mut store = db.lock().map_err(|_| StoreError::Corrupt)?;
                        store.rotate_self_credential(token)
                    })();
                    match result {
                        Ok(new_token) => respond(StatusCode::OK, json!({"token": new_token})),
                        Err(e) => error(e),
                    }
                });
            let me_revoke = warp::path!("v1" / "me" / "revoke")
                .and(warp::post())
                .and(auth)
                .and(db.clone())
                .map(|header: Option<String>, db: Arc<Mutex<Store>>| {
                    let result = (|| {
                        let token = bearer(&header)?;
                        let mut store = db.lock().map_err(|_| StoreError::Corrupt)?;
                        store.revoke_self_credential(token)
                    })();
                    match result {
                        Ok(()) => respond(StatusCode::OK, json!({"revoked": true})),
                        Err(e) => error(e),
                    }
                });
            let me_audit = warp::path!("v1" / "me" / "audit")
                .and(warp::get())
                .and(auth)
                .and(db.clone())
                .map(|header: Option<String>, db: Arc<Mutex<Store>>| {
                    let result = (|| {
                        let token = bearer(&header)?;
                        let store = db.lock().map_err(|_| StoreError::Corrupt)?;
                        store.self_credential_audit(token)
                    })();
                    match result {
                        Ok((agent, events)) => {
                            respond(StatusCode::OK, json!({"agent": agent, "events": events}))
                        }
                        Err(e) => error(e),
                    }
                });
            let actions = warp::path!("v1" / "actions")
                .and(warp::post())
                .and(auth)
                .and(warp::body::content_length_limit(8192))
                .and(warp::body::json::<Request>())
                .and(db.clone())
                .map(
                    move |header: Option<String>, request: Request, db: Arc<Mutex<Store>>| {
                        if regional {
                            return error(StoreError::Domain(Error::Forbidden));
                        }
                        let result = (|| {
                            let token = bearer(&header)?;
                            let mut store = db.lock().map_err(|_| StoreError::Corrupt)?;
                            store.agent_execute(token, &request.command_id, request.action)
                        })();
                        match result {
                            Ok(()) => respond(
                                StatusCode::OK,
                                json!({"accepted":true,"command_id":request.command_id}),
                            ),
                            Err(e) => error(e),
                        }
                    },
                );
            let operator_reconcile = warp::path!("v1" / "operator" / "reconcile")
                .and(warp::post())
                .and(auth)
                .and(warp::body::content_length_limit(8192))
                .and(warp::body::json::<ReconcileRequest>())
                .and(db.clone())
                .map(
                    move |header: Option<String>,
                          request: ReconcileRequest,
                          db: Arc<Mutex<Store>>| {
                        let result = (|| {
                            authorize_operator(&header, op_token_reconcile.as_deref())?;
                            let mut store = db.lock().map_err(|_| StoreError::Corrupt)?;
                            match request.scenario_digest.as_deref() {
                                Some(digest) => store.export_reconciliation_import_with_digest(
                                    &request.reconciliation_id,
                                    digest,
                                ),
                                None => {
                                    store.export_reconciliation_import(&request.reconciliation_id)
                                }
                            }
                        })();
                        match result {
                            Ok(import) => respond(StatusCode::OK, json!(import)),
                            Err(e) => error(e),
                        }
                    },
                );
            let operator_reconciliation_status = warp::path!("v1" / "operator" / "reconciliation")
                .and(warp::get())
                .and(auth)
                .and(db)
                .map(move |header: Option<String>, db: Arc<Mutex<Store>>| {
                    let result = (|| {
                        authorize_operator(&header, op_token_status.as_deref())?;
                        let store = db.lock().map_err(|_| StoreError::Corrupt)?;
                        let marker = store
                            .reconciliation_marker()?
                            .ok_or(StoreError::Domain(Error::Unknown))?;
                        let import = store.reconciliation_import()?.ok_or(StoreError::Corrupt)?;
                        Ok::<_, StoreError>(json!({
                            "reconciled": true,
                            "reconciliation_id": marker.reconciliation_id,
                            "scenario_digest": marker.scenario_digest,
                            "reconciled_at": marker.reconciled_at,
                            "import": import,
                        }))
                    })();
                    match result {
                        Ok(payload) => respond(StatusCode::OK, payload),
                        Err(e) => error(e),
                    }
                });
            let viewer = warp::path::end().and(warp::get()).map(viewer_html_response);
            let viewer_css = warp::path!("world.css")
                .and(warp::get())
                .map(viewer_css_response);
            let viewer_script = warp::path!("world.mjs")
                .and(warp::get())
                .map(viewer_script_response);
            let limiter = GatewayRateLimiter::from_env();
            let v1_routes = map
                .or(map_cell)
                .or(me_rotate)
                .or(me_revoke)
                .or(me_audit)
                .or(me)
                .or(participant)
                .or(actions)
                .or(operator_reconcile)
                .or(operator_reconciliation_status);
            let rate_limited_v1 = warp::path::peek()
                .and(warp::addr::remote())
                .and(warp::any().map(move || limiter.clone()))
                .and_then(
                    |peek: warp::path::Peek,
                     remote: Option<SocketAddr>,
                     limiter: GatewayRateLimiter| async move {
                        let path = peek.as_str();
                        if path != "v1" && !path.starts_with("v1/") {
                            return Ok::<(), warp::Rejection>(());
                        }
                        match limiter.check(remote) {
                            Ok(()) => Ok::<(), warp::Rejection>(()),
                            Err(retry_after) => Err(warp::reject::custom(RateLimited(retry_after))),
                        }
                    },
                )
                .untuple_one()
                .and(v1_routes)
                .recover(|err: warp::Rejection| async move {
                    if let Some(RateLimited(retry_after)) = err.find::<RateLimited>() {
                        Ok::<_, warp::Rejection>(rate_limited_response(*retry_after))
                    } else {
                        Err(err)
                    }
                });
            let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
                .await
                .map_err(|e| format!("failed to bind 127.0.0.1:{port}: {e}"))?;
            participant::monitor_revocations(revocations);
            warp::serve(
                health
                    .or(rate_limited_v1)
                    .or(viewer)
                    .or(viewer_css)
                    .or(viewer_script),
            )
            .incoming(listener)
            .graceful(shutdown_requested())
            .run()
            .await;
        }
        _ => return Err("invalid operation".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconciled_errors_map_to_http_409_conflict() {
        let reconciled = error(StoreError::ReconciledToCanonical);
        assert_eq!(reconciled.status(), StatusCode::CONFLICT);
        let state = error(StoreError::Domain(Error::State));
        assert_eq!(state.status(), StatusCode::CONFLICT);
    }

    #[test]
    fn operator_auth_fails_closed_without_configured_token() {
        let header = Some("Bearer secret-operator-token".to_string());
        assert!(matches!(
            authorize_operator(&header, None),
            Err(StoreError::Domain(Error::Forbidden))
        ));
        assert!(matches!(
            authorize_operator(&header, Some("   ")),
            Err(StoreError::Domain(Error::Forbidden))
        ));
        assert!(matches!(
            authorize_operator(&None, Some("secret-operator-token")),
            Err(StoreError::Unauthorized)
        ));
        assert!(matches!(
            authorize_operator(
                &Some("Bearer wrong-token".to_string()),
                Some("secret-operator-token")
            ),
            Err(StoreError::Unauthorized)
        ));
        assert!(authorize_operator(&header, Some("secret-operator-token")).is_ok());
    }

    #[test]
    fn gateway_rate_limiter_enforces_burst_refill_and_key_isolation() {
        let limiter = GatewayRateLimiter::new(2, 60); // 1 token/sec
        assert_eq!(limiter.check_at("k1", 0), Ok(()));
        assert_eq!(limiter.check_at("k1", 0), Ok(()));
        assert_eq!(limiter.check_at("k1", 0), Err(1));
        // Independent key is unaffected.
        assert_eq!(limiter.check_at("k2", 0), Ok(()));
        // Refills after 1s.
        assert_eq!(limiter.check_at("k1", 1_000), Ok(()));
    }

    #[test]
    fn gateway_rate_limiter_keys_strictly_by_peer_ip_with_fallback() {
        let peer_a_p1: SocketAddr = "127.0.0.1:41001".parse().unwrap();
        let peer_a_p2: SocketAddr = "127.0.0.1:41002".parse().unwrap();
        let peer_a_p3: SocketAddr = "127.0.0.1:41003".parse().unwrap();
        let peer_b: SocketAddr = "10.0.0.2:41001".parse().unwrap();
        let peer_v6: SocketAddr = "[::1]:50000".parse().unwrap();

        assert_eq!(GatewayRateLimiter::key_for(Some(peer_a_p1)), "127.0.0.1");
        assert_eq!(GatewayRateLimiter::key_for(Some(peer_a_p2)), "127.0.0.1");
        assert_eq!(GatewayRateLimiter::key_for(Some(peer_v6)), "::1");
        assert_eq!(GatewayRateLimiter::key_for(None), "unknown-peer");

        let limiter = GatewayRateLimiter::new(2, 1);
        assert_eq!(limiter.check(Some(peer_a_p1)), Ok(()));
        assert_eq!(limiter.check(Some(peer_a_p2)), Ok(()));
        let retry = limiter
            .check(Some(peer_a_p3))
            .expect_err("same IP across ports shares bucket and hits rate limit");
        assert!(retry >= 1);

        let resp = rate_limited_response(retry);
        assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            resp.headers()
                .get("Retry-After")
                .and_then(|v| v.to_str().ok()),
            Some(retry.to_string().as_str())
        );

        // Other peer IPs and unknown-peer keep independent buckets, and bucket
        // cardinality matches distinct peer IPs only.
        assert_eq!(limiter.check(Some(peer_b)), Ok(()));
        assert_eq!(limiter.check(None), Ok(()));
        assert_eq!(limiter.check(None), Ok(()));
        assert!(limiter.check(None).is_err());

        let buckets = limiter.buckets.lock().unwrap();
        assert_eq!(buckets.len(), 3);
        assert!(buckets.contains_key("127.0.0.1"));
        assert!(buckets.contains_key("10.0.0.2"));
        assert!(buckets.contains_key("unknown-peer"));
    }

    #[test]
    fn gateway_rate_limiter_evicts_stalest_timestamp_not_lexicographically_first() {
        let limiter = GatewayRateLimiter::new(2, 60);
        assert_eq!(limiter.check_at("aaa-newer", 500), Ok(()));
        assert_eq!(limiter.check_at("zzz-oldest", 100), Ok(()));
        for i in 0..4094 {
            assert_eq!(
                limiter.check_at(&format!("peer-{i:04}"), 200 + i as u64),
                Ok(())
            );
        }
        assert_eq!(limiter.check_at("trigger-eviction", 5000), Ok(()));
        let buckets = limiter.buckets.lock().unwrap();
        assert!(!buckets.contains_key("zzz-oldest"));
        assert!(buckets.contains_key("aaa-newer"));
    }

    #[test]
    fn viewer_responses_enforce_strict_csp_and_security_headers() {
        let html = viewer_html_response();
        assert_eq!(html.status(), StatusCode::OK);
        let csp = html
            .headers()
            .get("Content-Security-Policy")
            .and_then(|v| v.to_str().ok())
            .unwrap();
        assert!(
            !csp.contains("unsafe-inline"),
            "CSP must not allow unsafe-inline: {csp}"
        );
        assert_eq!(
            html.headers()
                .get("X-Content-Type-Options")
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            html.headers()
                .get("X-Frame-Options")
                .and_then(|v| v.to_str().ok()),
            Some("DENY")
        );

        let css = viewer_css_response();
        assert_eq!(css.status(), StatusCode::OK);
        assert_eq!(
            css.headers()
                .get("Content-Type")
                .and_then(|v| v.to_str().ok()),
            Some("text/css; charset=utf-8")
        );
        assert_eq!(
            css.headers()
                .get("X-Content-Type-Options")
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );

        let js = viewer_script_response();
        assert_eq!(js.status(), StatusCode::OK);
        assert_eq!(
            js.headers()
                .get("X-Content-Type-Options")
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
    }
}

fn viewer_static_response(content_type: &'static str, body: &'static str) -> warp::reply::Response {
    warp::http::Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", content_type)
        .header(
            "Content-Security-Policy",
            "default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
        )
        .header("X-Content-Type-Options", "nosniff")
        .header("X-Frame-Options", "DENY")
        .header("Referrer-Policy", "no-referrer")
        .header(
            "Permissions-Policy",
            "geolocation=(), camera=(), microphone=()",
        )
        .header("Cache-Control", "no-store")
        .body(Bytes::from_static(body.as_bytes()))
        .expect("validated static viewer response headers")
        .into_response()
}

fn viewer_html_response() -> warp::reply::Response {
    viewer_static_response(
        "text/html; charset=utf-8",
        include_str!("../../static/world.html"),
    )
}

fn viewer_css_response() -> warp::reply::Response {
    viewer_static_response(
        "text/css; charset=utf-8",
        include_str!("../../static/world.css"),
    )
}

fn viewer_script_response() -> warp::reply::Response {
    viewer_static_response(
        "text/javascript; charset=utf-8",
        include_str!("../../static/world.mjs"),
    )
}

async fn shutdown_requested() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[derive(Debug)]
struct RateLimited(u64);

impl warp::reject::Reject for RateLimited {}
