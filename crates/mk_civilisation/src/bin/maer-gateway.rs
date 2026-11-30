//! Loopback-only closed-alpha HTTP gateway. Admission and revocation are local
//! operator commands, never public API operations.
use mk_civilisation::{AgentAction, Error, Store, StoreError};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    env,
    sync::{Arc, Mutex},
};
use warp::{http::StatusCode, Filter, Reply};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    command_id: String,
    action: AgentAction,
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
        StoreError::Conflict | StoreError::Domain(Error::Duplicate | Error::State) => {
            (StatusCode::CONFLICT, "conflict")
        }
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
        return Err("usage: maer-gateway DB TREASURY STARTER serve PORT | provision OWNER AGENT | revoke AGENT".into());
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
        ("revoke", 6) => {
            store.revoke(&args[5]).map_err(|e| format!("{e:?}"))?;
            println!("revoked");
        }
        ("serve", 6) => {
            let port: u16 = args[5].parse().map_err(|_| "invalid port")?;
            if port == 0 {
                return Err("port must be nonzero".into());
            }
            let state = Arc::new(Mutex::new(store));
            let db = warp::any().map(move || state.clone());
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
            let actions = warp::path!("v1" / "actions")
                .and(warp::post())
                .and(auth)
                .and(warp::body::content_length_limit(8192))
                .and(warp::body::json::<Request>())
                .and(db)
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
            warp::serve(health.or(me).or(actions))
                .run(([127, 0, 0, 1], port))
                .await;
        }
        _ => return Err("invalid operation".into()),
    }
    Ok(())
}
