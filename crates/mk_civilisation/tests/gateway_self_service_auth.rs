//! Live HTTP integration test for self-service `/v1/me/rotate` and `/v1/me/revoke` (`PORT-02`).
use mk_civilisation::Store;
use mk_island_api::Terrain;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("bind ephemeral port")
        .local_addr()
        .expect("local_addr")
        .port()
}

fn http_request_with_headers(
    port: u16,
    method: &str,
    path: &str,
    token: Option<&str>,
) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect gateway");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set_read_timeout");
    let auth_header = token
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth_header}Content-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).expect("write request");
    let mut raw = String::new();
    stream.read_to_string(&mut raw).expect("read response");
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .expect("HTTP status code");
    (status, head.to_string(), body.to_string())
}

fn http_request(port: u16, method: &str, path: &str, token: Option<&str>) -> (u16, String) {
    let (status, _head, body) = http_request_with_headers(port, method, path, token);
    (status, body)
}

fn header_value<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (k, v) = line.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

fn spawn_gateway(rate_limit: Option<(u64, u64)>) -> (tempfile::TempDir, String, u16, ChildGuard) {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("world.sqlite");
    let terrain = Terrain {
        rows: 5,
        cols: 5,
        cell_size_m: 2000.0,
        elevation_m: vec![12.0; 25],
        land: vec![true; 25],
    };
    let terrain_bytes = terrain.encode();
    let mut store = Store::open_with_terrain(&db, 10_000, 1_000, &terrain_bytes, 0, 0)
        .expect("open_with_terrain");
    let token = store.provision("owner-1", "agent-1").expect("provision");
    drop(store);

    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_maer-gateway"));
    cmd.arg(&db)
        .args(["10000", "1000", "serve", &port.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some((burst, per_min)) = rate_limit {
        cmd.env("MAER_GATEWAY_RATE_LIMIT_BURST", burst.to_string())
            .env("MAER_GATEWAY_RATE_LIMIT_PER_MIN", per_min.to_string());
    }
    let child = cmd.spawn().expect("spawn maer-gateway");
    let guard = ChildGuard(child);

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(s) = TcpStream::connect(("127.0.0.1", port)) {
            let _ = s.shutdown(std::net::Shutdown::Both);
            break;
        }
        assert!(Instant::now() < deadline, "gateway did not listen in time");
        thread::sleep(Duration::from_millis(25));
    }

    (dir, token, port, guard)
}

#[test]
fn gateway_http_self_service_rotate_and_revoke() {
    let (_dir, token, port, _guard) = spawn_gateway(None);

    let (status, _) = http_request(port, "GET", "/v1/me", Some(&token));
    assert_eq!(status, 200);

    let (status, body) = http_request(port, "POST", "/v1/me/rotate", Some(&token));
    assert_eq!(status, 200);
    let rotated: serde_json::Value = serde_json::from_str(&body).expect("json");
    let new_token = rotated["token"].as_str().expect("new token");
    assert_ne!(new_token, token);

    let (status, _) = http_request(port, "GET", "/v1/me", Some(&token));
    assert_eq!(status, 401);
    let (status, _) = http_request(port, "GET", "/v1/me", Some(new_token));
    assert_eq!(status, 200);

    let (status, audit_body) = http_request(port, "GET", "/v1/me/audit", Some(new_token));
    assert_eq!(status, 200);
    let audit: serde_json::Value = serde_json::from_str(&audit_body).expect("audit json");
    assert_eq!(audit["agent"], serde_json::json!("agent-1"));
    assert_eq!(audit["events"], serde_json::json!(["rotate"]));

    let (status, body) = http_request(port, "POST", "/v1/me/revoke", Some(new_token));
    assert_eq!(status, 200);
    let revoked: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(revoked["revoked"], serde_json::json!(true));

    let (status, _) = http_request(port, "GET", "/v1/me", Some(new_token));
    assert_eq!(status, 401);
}

#[test]
fn gateway_http_enforces_token_bucket_rate_limits_with_429() {
    let (_dir, token, port, _guard) = spawn_gateway(Some((2, 1)));

    assert_eq!(http_request(port, "GET", "/v1/me", Some(&token)).0, 200);
    assert_eq!(http_request(port, "GET", "/v1/me", Some(&token)).0, 200);
    let (status, head, body) = http_request_with_headers(port, "GET", "/v1/me", Some(&token));
    assert_eq!(status, 429);
    let retry_after: u64 = header_value(&head, "retry-after")
        .expect("Retry-After header")
        .parse()
        .expect("numeric Retry-After");
    assert!(retry_after >= 1);
    let err: serde_json::Value = serde_json::from_str(&body).expect("429 json");
    assert_eq!(err["error"], serde_json::json!("rate_limited"));
}

#[test]
fn gateway_http_rate_limits_rotating_invalid_bearer_tokens_by_ip() {
    let (_dir, token, port, _guard) = spawn_gateway(Some((2, 1)));

    assert_eq!(
        http_request(port, "GET", "/v1/me", Some("invalid-random-token-1")).0,
        401
    );
    assert_eq!(
        http_request(port, "GET", "/v1/me", Some("invalid-random-token-2")).0,
        401
    );

    let (status, head, body) =
        http_request_with_headers(port, "GET", "/v1/me", Some("invalid-random-token-3"));
    assert_eq!(status, 429);
    let retry_after: u64 = header_value(&head, "retry-after")
        .expect("Retry-After header")
        .parse()
        .expect("numeric Retry-After");
    assert!(retry_after >= 1);
    let err: serde_json::Value = serde_json::from_str(&body).expect("429 json");
    assert_eq!(err["error"], serde_json::json!("rate_limited"));
    assert!(err["retry_after_seconds"].as_u64().unwrap_or(0) >= 1);

    // Same IP bucket is shared across credentials, while /health remains exempt.
    assert_eq!(http_request(port, "GET", "/v1/me", Some(&token)).0, 429);
    assert_eq!(http_request(port, "GET", "/health", None).0, 200);
}

#[test]
fn participant_routes_require_a_live_bound_credential() {
    let (_dir, token, port, _guard) = spawn_gateway(None);
    for path in [
        "/v1/society",
        "/v1/timed-actions",
        "/v1/social",
        "/v1/embodiment/lifecycle",
    ] {
        assert_eq!(http_request(port, "POST", path, None).0, 401, "{path}");
        assert_eq!(
            http_request(port, "POST", path, Some(&token)).0,
            403,
            "{path}"
        );
    }
}
