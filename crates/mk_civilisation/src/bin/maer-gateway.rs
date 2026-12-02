//! Loopback-only closed-alpha HTTP gateway. Admission and revocation are local
//! operator commands, never public API operations.
use mk_civilisation::{AgentAction, Error, Position, Store, StoreError};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    env,
    sync::{Arc, Mutex},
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
    warp::reply::with_header(
        warp::reply::with_status(warp::reply::json(&value), status),
        "Cache-Control",
        "no-store",
    )
    .into_response()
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
        return Err("usage: maer-gateway DB TREASURY STARTER serve PORT | provision OWNER AGENT | rotate AGENT | revoke AGENT | reconcile RECONCILIATION_ID [SCENARIO_DIGEST] | reconciliation-status".into());
    }
    let treasury = args[2].parse().map_err(|_| "invalid treasury")?;
    let starter = args[3].parse().map_err(|_| "invalid starter")?;
    let mut store = Store::open(&args[1], treasury, starter).map_err(|e| format!("{e:?}"))?;
    if args[4] == "serve" && store.terrain_overlay().is_none() {
        return Err("world has no canonical terrain binding; run maer-terrain-overlay with the trusted island export before serving".into());
    }
    match (args[4].as_str(), args.len()) {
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
            let me = warp::path!("v1" / "me")
                .and(warp::get())
                .and(auth)
                .and(db.clone())
                .map(|header: Option<String>, db: Arc<Mutex<Store>>| {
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
            let actions = warp::path!("v1" / "actions")
                .and(warp::post())
                .and(auth)
                .and(warp::body::content_length_limit(8192))
                .and(warp::body::json::<Request>())
                .and(db.clone())
                .map(
                    |header: Option<String>, request: Request, db: Arc<Mutex<Store>>| {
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
            let viewer = warp::path::end().and(warp::get()).map(|| {
                warp::reply::with_header(
                    warp::reply::html(include_str!("../../static/world.html")),
                    "Content-Security-Policy",
                    "default-src 'self'; style-src 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
                )
            });
            let viewer_script = warp::path!("world.mjs").and(warp::get()).map(|| {
                warp::reply::with_header(
                    include_str!("../../static/world.mjs"),
                    "Content-Type",
                    "text/javascript; charset=utf-8",
                )
            });
            warp::serve(
                health
                    .or(map)
                    .or(map_cell)
                    .or(me)
                    .or(actions)
                    .or(operator_reconcile)
                    .or(operator_reconciliation_status)
                    .or(viewer)
                    .or(viewer_script),
            )
            .run(([127, 0, 0, 1], port))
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
}
