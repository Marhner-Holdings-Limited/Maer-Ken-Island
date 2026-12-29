//! Talk to a Maer-Ken Island backend over HTTP.
//!
//! The island runs in one process and is looked at from others — a web
//! page on one machine, a desktop application on another. This is the
//! second half of that split: [`mk_island_api`] says what the shapes are
//! and this knows how to ask for them.
//!
//! Blocking on purpose. Every caller so far reads the island from a thread
//! of its own — the desktop app polls on a background thread and hands the
//! result to its renderer — and an async client would make each of them
//! bring a runtime along to do it.
//!
//! ```no_run
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use mk_island_client::IslandClient;
//!
//! // `connect` asks `/api/version` first and refuses a server this
//! // client cannot read, rather than failing later on a missing field.
//! let (island, server) = IslandClient::connect("http://island.local:8080", None)?;
//! if server.capabilities.world {
//!     let world = island.world()?;
//!     println!("tick {} with {} people", world.clock.tick, world.people.len());
//! }
//! # Ok(()) }
//! ```

#![forbid(unsafe_code)]

pub mod error;

pub use error::ClientError;
pub use mk_island_api as api;

use mk_island_api::{
    Accepted, Capabilities, Cell, ControlRequest, Conversation, Cover, CreateHumanRequest,
    CreatorOptions, Economy, InterventionRequest, Outcome, Property, Refusal, ServerVersion,
    Terrain, TimelineEntry, Trees, World,
};
use std::io::Read;
use std::time::Duration;

/// How long to wait for the backend before calling it unreachable.
///
/// Generous for a read, because the one request that is genuinely large is
/// the terrain: 5.8 MB on the real island, which is a second or two on a
/// slow link and should not be mistaken for a dead server.
const TIMEOUT: Duration = Duration::from_secs(30);

// The backend is a network peer, not an unbounded allocation source.
// Terrain is ~5.8 MiB today; keep ample headroom for larger maps.
const MAX_JSON_BYTES: u64 = 16 * 1024 * 1024;
const MAX_BINARY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ERROR_BYTES: u64 = 16 * 1024;

/// Read at most max + 1 bytes to detect an oversized response without
/// trusting Content-Length (which can be absent or false).
fn read_limited(reader: impl Read, max: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "response exceeds client size limit",
        ));
    }
    Ok(bytes)
}

fn read_text_limited(reader: impl Read, max: u64) -> Result<String, String> {
    let bytes = read_limited(reader, max).map_err(|err| err.to_string())?;
    String::from_utf8(bytes).map_err(|err| err.to_string())
}

/// A backend, and how to reach it.
#[derive(Clone)]
pub struct IslandClient {
    base: String,
    token: Option<String>,
    agent: ureq::Agent,
}

impl std::fmt::Debug for IslandClient {
    /// Written by hand so a token never reaches a log through a `{:?}`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Invalid origins can contain user-supplied passwords. Never print
        // them, even in a Debug log produced before the first request.
        let safe_base = if self.validate_base().is_ok() {
            self.base.as_str()
        } else {
            "<invalid origin>"
        };
        f.debug_struct("IslandClient")
            .field("base", &safe_base)
            .field("token", &self.token.as_ref().map(|_| "<set>"))
            .finish()
    }
}

impl IslandClient {
    /// A client for a backend at `base`, without asking it anything.
    ///
    /// `base` is scheme, host and port: `http://island.local:8080`. A
    /// trailing slash is harmless and is trimmed.
    /// A bearer token requires HTTPS, except when using a literal loopback IP
    /// over HTTP. Use `127.0.0.1` or `[::1]` rather than `localhost`.
    pub fn new(base: &str, token: Option<String>) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
            token: token.filter(|t| !t.trim().is_empty()),
            agent: ureq::AgentBuilder::new()
                .timeout(TIMEOUT)
                // A backend must not redirect requests carrying an owner token
                // to another origin (or silently move reads/writes elsewhere).
                .redirects(0)
                .user_agent(concat!("mk_island_client/", env!("CARGO_PKG_VERSION")))
                .build(),
        }
    }

    /// A client, and the version negotiation that says it can be used.
    ///
    /// Asks `/api/version` and refuses a server outside this client's
    /// schema range. Doing it here rather than letting the first real
    /// request fail is the difference between "update the desktop app"
    /// and "the island sent a person with no name".
    pub fn connect(
        base: &str,
        token: Option<String>,
    ) -> Result<(Self, ServerVersion), ClientError> {
        let client = Self::new(base, token);
        let version = client.version()?;
        version
            .compatibility(mk_island_api::API_VERSION)
            .map_err(ClientError::Incompatible)?;
        Ok((client, version))
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    /// The same backend, with a different token. Used when somebody types
    /// one into a frontend that started without one.
    pub fn with_token(&self, token: Option<String>) -> Self {
        Self {
            base: self.base.clone(),
            token: token.filter(|t| !t.trim().is_empty()),
            agent: self.agent.clone(),
        }
    }

    // ---- reads ----

    /// What this server speaks and what it can do. Answered without a
    /// token, so it works before anybody has one.
    pub fn version(&self) -> Result<ServerVersion, ClientError> {
        self.json("/api/version")
    }

    /// What this server can do, for a caller that already negotiated.
    pub fn capabilities(&self) -> Result<Capabilities, ClientError> {
        Ok(self.version()?.capabilities)
    }

    /// The island at this moment.
    pub fn world(&self) -> Result<World, ClientError> {
        let value: serde_json::Value = self.json("/api/world")?;
        // A backend with no island answers 200 and `{"running": false,
        // "reason": ...}` rather than a world, which is kinder to a page
        // than a 404 and has to be turned back into a refusal here.
        if value.get("reason").is_some() && value.get("clock").is_none() {
            return Err(ClientError::NoIsland {
                what: "world to describe".to_string(),
            });
        }
        serde_json::from_value(value).map_err(|err| ClientError::Malformed {
            url: self.url("/api/world"),
            reason: err.to_string(),
        })
    }

    /// Everyone on the island, as the roster shows them.
    ///
    /// The same [`mk_island_api::Person`] summaries `world()` carries, on
    /// their own, for a frontend that wants the roster without the rest.
    pub fn roster(&self) -> Result<Vec<mk_island_api::Person>, ClientError> {
        self.field("/api/world/humans", "people")
    }

    /// One islander's full canonical record, as JSON.
    ///
    /// Deliberately untyped. This is the whole of upstream's `HumanBeing`
    /// -- identity, genetics, neurochemistry, memory, every system the
    /// engine steps -- and re-declaring that in the wire schema would be
    /// copying the engine into a crate that is not allowed to depend on
    /// it, and would be wrong the first time upstream changed a field. A
    /// frontend reads the parts it shows.
    pub fn human(&self, agent_id: &str) -> Result<serde_json::Value, ClientError> {
        // IDs are URL path segments, not caller-supplied paths or queries.
        // Reject reserved delimiters instead of accidentally requesting another endpoint.
        let path = human_path(agent_id).ok_or_else(|| ClientError::InvalidRequest {
            reason: "invalid human identifier: expected ASCII letters, digits, '-' or '_'".into(),
        })?;
        self.json(&path)
    }

    /// What a creation form may offer: the lists and limits the creator
    /// accepts.
    pub fn creator_options(&self) -> Result<CreatorOptions, ClientError> {
        self.json("/api/creator/options")
    }

    /// The estate as geometry: what stands where, in metres.
    ///
    /// Fetched once. It does not change: the buildings are placed when
    /// the island bootstraps and nothing on this island moves one.
    pub fn estate_layout(&self) -> Result<mk_island_api::EstateLayout, ClientError> {
        self.field("/api/world/estate/layout", "layout")
    }

    /// The estate's properties: buildings, items, who owns them.
    pub fn properties(&self) -> Result<Vec<Property>, ClientError> {
        self.field("/api/properties", "properties")
    }

    /// What has been built, and what the economy recorded doing it.
    ///
    /// `/api/economy` puts the economy's own fields at the top level
    /// beside a note and a tick, so this reads the body rather than a
    /// field of it; serde ignores the rest.
    pub fn economy(&self) -> Result<Economy, ClientError> {
        self.json("/api/economy")
    }

    /// Where the town is and who lives in its homes.
    pub fn town(&self) -> Result<mk_island_api::Town, ClientError> {
        self.field("/api/town", "town")
    }

    /// The island's oil and gas fields.
    pub fn oil_fields(&self) -> Result<Vec<mk_island_api::OilField>, ClientError> {
        #[derive(serde::Deserialize)]
        struct Industry {
            fields: Vec<mk_island_api::OilField>,
        }
        self.field::<Industry>("/api/industry", "industry")
            .map(|industry| industry.fields)
    }

    /// The latest of what has reached the island from outside, in order. A
    /// long history is cut to its newest entries; the reply's `total` counts all.
    pub fn timeline(&self) -> Result<Vec<TimelineEntry>, ClientError> {
        self.field("/api/timeline", "entries")
    }

    /// The island's recent conversations, newest first.
    pub fn conversations(&self) -> Result<Vec<Conversation>, ClientError> {
        self.field("/api/conversations", "conversations")
    }

    /// Individual stems inside a box of domain metres, thinned to `cap`.
    ///
    /// `Trees::in_box` says how many really stood there, so a thinned view
    /// can never be read as a thin wood.
    pub fn trees_in(
        &self,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        cap: usize,
    ) -> Result<Trees, ClientError> {
        // A non-finite coordinate is not a geographic box and must never
        // become a network request (or a confusing server-side parse error).
        // Reversed bounds and cap=0 are valid server requests.
        if ![x0, y0, x1, y1].iter().all(|value| value.is_finite()) {
            return Err(ClientError::InvalidRequest {
                reason: "tree box coordinates must be finite".into(),
            });
        }
        self.field(
            &format!("/api/trees?x0={x0}&y0={y0}&x1={x1}&y1={y1}&cap={cap}"),
            "trees",
        )
    }

    /// What is at one medium-grid cell.
    pub fn cell(&self, row: usize, col: usize) -> Result<Cell, ClientError> {
        self.field(&format!("/api/cell/{row}/{col}"), "cell")
    }

    /// The island's ground, as numbers rather than as a picture.
    ///
    /// The one large request this client makes. Fetched once: the island
    /// refuses every terrain edit, so the backend serves it immutable and
    /// it cannot change while that process lives.
    pub fn terrain(&self) -> Result<Terrain, ClientError> {
        let bytes = self.bytes("/api/elevation.bin")?;
        Terrain::parse(&bytes).map_err(|err| ClientError::Malformed {
            url: self.url("/api/elevation.bin"),
            reason: err.to_string(),
        })
    }

    /// The island's standing biomass per medium cell, as numbers.
    ///
    /// Unlike the terrain this moves -- biomass grows and is cut -- so
    /// the backend serves it uncached and a caller asks again when it
    /// wants the forest as it is now.
    pub fn cover(&self) -> Result<Cover, ClientError> {
        let bytes = self.bytes("/api/cover.bin")?;
        Cover::parse(&bytes).map_err(|err| ClientError::Malformed {
            url: self.url("/api/cover.bin"),
            reason: err.to_string(),
        })
    }

    /// The island drawn: elevation, standing vegetation, or the estate's
    /// patch. PNG bytes, for a client that would rather show the picture
    /// than build a mesh.
    pub fn map_png(&self) -> Result<Vec<u8>, ClientError> {
        self.bytes("/api/map.png")
    }

    pub fn vegetation_png(&self) -> Result<Vec<u8>, ClientError> {
        self.bytes("/api/vegetation.png")
    }

    pub fn patch_png(&self) -> Result<Vec<u8>, ClientError> {
        self.bytes("/api/patch.png")
    }

    // ---- writes ----
    //
    // Every one of these answers with a command id rather than a result.
    // The simulation owns its state on one thread and applies a command
    // between steps, so there is no way to answer synchronously; poll
    // `outcome` for what happened.

    /// Create somebody in the world.
    pub fn create_human(&self, request: &CreateHumanRequest) -> Result<Accepted, ClientError> {
        self.post_serialized("/api/world/humans", request)
    }

    /// Pause, resume, step, snapshot or change the speed.
    pub fn control(&self, request: &ControlRequest) -> Result<Accepted, ClientError> {
        self.post_serialized("/api/control", request)
    }

    /// Intervene in the island. Many interventions are refused by name and
    /// reason, which arrives as an [`Outcome::Refused`] rather than as an
    /// error: the island said no, and said why.
    pub fn intervene(&self, request: &InterventionRequest) -> Result<Accepted, ClientError> {
        self.post("/api/world/interventions", &request.0)
    }

    /// What became of a command. Outcomes are kept only briefly.
    pub fn outcome(&self, command: u64) -> Result<Outcome, ClientError> {
        self.json(&format!("/api/world/commands/{command}"))
    }

    // ---- the plumbing ----

    /// Reject malformed or ambiguous backend addresses before any request.
    /// An origin must not smuggle credentials, a path, query or fragment into
    /// the URL to which an owner bearer token is attached.
    fn validate_base(&self) -> Result<(), ClientError> {
        let invalid = || {
            ClientError::InvalidRequest {
            reason: "backend address must be an HTTP(S) origin without credentials, path, query or fragment".into(),
        }
        };
        if self.base.trim() != self.base || self.base.contains('\\') {
            return Err(invalid());
        }
        let parsed = url::Url::parse(&self.base).map_err(|_| invalid())?;
        if !matches!(parsed.scheme(), "http" | "https")
            || parsed.host().is_none()
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.path() != "/"
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(invalid());
        }
        if self.token.is_some()
            && parsed.scheme() == "http"
            && !matches!(parsed.host(), Some(url::Host::Ipv4(ip)) if ip.is_loopback())
            && !matches!(parsed.host(), Some(url::Host::Ipv6(ip)) if ip.is_loopback())
        {
            return Err(ClientError::InvalidRequest {
                reason: "bearer tokens require HTTPS or literal loopback HTTP".into(),
            });
        }
        Ok(())
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn request(&self, method: &str, path: &str) -> ureq::Request {
        let request = self.agent.request(method, &self.url(path));
        match &self.token {
            Some(token) => request.set("authorization", &format!("Bearer {token}")),
            None => request,
        }
    }

    /// A JSON body, or the island's own refusal.
    fn json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, ClientError> {
        let text = self.text(path)?;
        serde_json::from_str(&text).map_err(|err| ClientError::Malformed {
            url: self.url(path),
            reason: err.to_string(),
        })
    }

    /// One named field out of a JSON object.
    ///
    /// Several endpoints wrap their answer — `{"cell": ...}`,
    /// `{"properties": [...], "note": "..."}` — because the note beside it
    /// is part of what they are saying, and a reader deserves it. A client
    /// wanting the payload should not have to know which ones.
    fn field<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        field: &str,
    ) -> Result<T, ClientError> {
        let value: serde_json::Value = self.json(path)?;
        let inner = value
            .get(field)
            .cloned()
            .ok_or_else(|| ClientError::Malformed {
                url: self.url(path),
                reason: format!("there is no `{field}` in the answer"),
            })?;
        serde_json::from_value(inner).map_err(|err| ClientError::Malformed {
            url: self.url(path),
            reason: err.to_string(),
        })
    }

    fn text(&self, path: &str) -> Result<String, ClientError> {
        self.validate_base()?;
        match self.request("GET", path).call() {
            Ok(response) => {
                read_text_limited(response.into_reader(), MAX_JSON_BYTES).map_err(|reason| {
                    ClientError::Malformed {
                        url: self.url(path),
                        reason,
                    }
                })
            }
            Err(err) => Err(self.failure(path, err)),
        }
    }

    fn bytes(&self, path: &str) -> Result<Vec<u8>, ClientError> {
        self.validate_base()?;
        match self.request("GET", path).call() {
            Ok(response) => read_limited(response.into_reader(), MAX_BINARY_BYTES).map_err(|err| {
                ClientError::Malformed {
                    url: self.url(path),
                    reason: err.to_string(),
                }
            }),
            Err(err) => Err(self.failure(path, err)),
        }
    }

    /// Serialize a command before touching the network. Sending JSON null on a
    /// serialization failure would enqueue a different command from the one requested.
    fn post_serialized<T: serde::Serialize>(
        &self,
        path: &str,
        request: &T,
    ) -> Result<Accepted, ClientError> {
        let body = serde_json::to_value(request).map_err(|err| ClientError::InvalidRequest {
            reason: format!("could not serialize {path}: {err}"),
        })?;
        self.post(path, &body)
    }

    fn post(&self, path: &str, body: &serde_json::Value) -> Result<Accepted, ClientError> {
        self.validate_base()?;
        match self.request("POST", path).send_json(body.clone()) {
            Ok(response) => {
                let url = self.url(path);
                let text = read_text_limited(response.into_reader(), MAX_JSON_BYTES).map_err(
                    |reason| ClientError::Malformed {
                        url: url.clone(),
                        reason,
                    },
                )?;
                serde_json::from_str(&text).map_err(|err| ClientError::Malformed {
                    url,
                    reason: err.to_string(),
                })
            }
            Err(err) => Err(self.failure(path, err)),
        }
    }

    /// Turn ureq's failure into one of the four things a frontend can act
    /// on.
    fn failure(&self, path: &str, err: ureq::Error) -> ClientError {
        match err {
            ureq::Error::Status(status, response) => {
                // The body is read separately from being parsed, because
                // the two fail for different reasons and a reader needs to
                // be told which. `unwrap_or_default` here would turn "the
                // connection died halfway through the error page" into an
                // empty string and then report it as "not the island's
                // JSON: ", with nothing after the colon -- a message that
                // blames the wrong thing and shows no evidence for it.
                let body = match read_text_limited(response.into_reader(), MAX_ERROR_BYTES) {
                    Ok(body) => body,
                    Err(e) => {
                        return ClientError::Refused {
                            status,
                            refusal: Refusal {
                                errors: vec![format!(
                                    "{} answered {status}, and the body could not be read: {e}",
                                    self.url(path)
                                )],
                                ..Refusal::default()
                            },
                        }
                    }
                };
                let refusal: Refusal = serde_json::from_str(&body).unwrap_or_else(|_| Refusal {
                    // Not JSON at all: something between here and the
                    // island answered instead of it. Say so with what it
                    // actually sent, trimmed, rather than an empty
                    // refusal that reads like the island being silent.
                    errors: vec![format!(
                        "{} answered {status} with something that is not the island's JSON: {}",
                        self.url(path),
                        body.chars().take(200).collect::<String>()
                    )],
                    ..Refusal::default()
                });
                // A 404 or 409 from a world endpoint on a backend with no
                // island is not an error to show in red: it is a backend
                // doing exactly what it was started to do.
                let no_island = matches!(status, 404 | 409)
                    && path.starts_with("/api/")
                    && refusal
                        .errors
                        .iter()
                        .any(|e| e.contains("No island is running") || e.contains("--scenario"));
                if no_island {
                    ClientError::NoIsland {
                        what: path.trim_start_matches("/api/").to_string(),
                    }
                } else {
                    ClientError::Refused { status, refusal }
                }
            }
            ureq::Error::Transport(transport) => ClientError::Unreachable {
                url: self.url(path),
                reason: transport.to_string(),
            },
        }
    }
}

/// Construct exactly one human resource path, without query or path traversal.
fn human_path(agent_id: &str) -> Option<String> {
    if agent_id.is_empty()
        || !agent_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return None;
    }
    Some(format!("/api/world/humans/{agent_id}"))
}

#[cfg(test)]
mod response_limits_tests {
    use super::{read_limited, read_text_limited};
    use std::io::Cursor;

    #[test]
    fn accepts_exact_boundary_and_rejects_one_extra_byte() {
        assert_eq!(read_limited(Cursor::new(b"abcd"), 4).unwrap(), b"abcd");
        let error = read_limited(Cursor::new(b"abcde"), 4).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("size limit"));
    }

    #[test]
    fn detects_invalid_utf8_without_lossy_replacement() {
        assert!(read_text_limited(Cursor::new(b"ok"), 2).is_ok());
        assert!(read_text_limited(Cursor::new([0xff]), 2).is_err());
        assert!(read_text_limited(Cursor::new(b"oversized"), 4).is_err());
    }
}

#[cfg(test)]
mod human_id_tests {
    use super::{human_path, ClientError, IslandClient};

    #[test]
    fn canonical_human_ids_remain_addressable() {
        assert_eq!(
            human_path("HUM-000001").as_deref(),
            Some("/api/world/humans/HUM-000001")
        );
        assert_eq!(
            human_path("Gem_K2").as_deref(),
            Some("/api/world/humans/Gem_K2")
        );
    }

    #[test]
    fn path_and_query_injection_is_rejected_before_network_access() {
        let client = IslandClient::new("http://127.0.0.1:1", None);
        for id in [
            "",
            ".",
            "..",
            "../control",
            "HUM/000001",
            "HUM%2F000001",
            "HUM-000001?token=x",
            "HUM-000001#fragment",
            "HUM 000001",
            "HUM-ø",
        ] {
            assert!(human_path(id).is_none(), "{id}");
            assert!(
                matches!(client.human(id), Err(ClientError::InvalidRequest { .. })),
                "{id}"
            );
        }
    }

    #[test]
    fn non_finite_tree_box_is_rejected_locally_without_retry() {
        let client = IslandClient::new("http://127.0.0.1:1", None);
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for axis in 0..4 {
                let mut coords = [0.0, 0.0, 10.0, 10.0];
                coords[axis] = value;
                let err = client
                    .trees_in(coords[0], coords[1], coords[2], coords[3], 100)
                    .expect_err("invalid coordinates must be rejected before HTTP");
                assert!(matches!(err, ClientError::InvalidRequest { .. }), "{err:?}");
                assert!(!err.worth_retrying());
            }
        }
    }

    #[test]
    fn invalid_backend_origins_are_rejected_locally_without_leaking_credentials() {
        for base in [
            "http://user:secret@127.0.0.1:1",
            "http://127.0.0.1:1/production",
            "http://127.0.0.1:1?target=production",
            "http://127.0.0.1:1#fragment",
            "file:///tmp/island",
            "http:///",
        ] {
            let client = IslandClient::new(base, Some("owner-token".into()));
            let err = client
                .version()
                .expect_err("unsafe origin must not be contacted");
            assert!(
                matches!(err, ClientError::InvalidRequest { .. }),
                "{base}: {err:?}"
            );
            assert!(!err.to_string().contains("secret"));
            assert!(!err.to_string().contains("owner-token"));
            let debug = format!("{client:?}");
            assert!(
                !debug.contains("secret"),
                "unsafe base leaked through Debug"
            );
            assert!(!debug.contains("owner-token"), "token leaked through Debug");
            assert!(!err.worth_retrying());
        }
    }

    #[test]
    fn bearer_tokens_require_tls_except_on_literal_loopback() {
        for base in [
            "http://example.com:8080",
            "http://localhost:8080",
            "http://127.0.0.1.example:8080",
            "http://192.0.2.1:8080",
        ] {
            let client = IslandClient::new(base, Some("private-token".into()));
            // Exercise origin validation directly so a regression cannot send
            // this test's bearer token to a public host.
            let err = client
                .validate_base()
                .expect_err("plaintext bearer token must be rejected");
            assert!(
                matches!(err, ClientError::InvalidRequest { .. }),
                "{base}: {err:?}"
            );
            assert!(!err.to_string().contains("private-token"));
            assert!(client.with_token(None).validate_base().is_ok());
        }
        for base in [
            "http://127.0.0.1:8080",
            "http://[::1]:8080",
            "https://example.com",
        ] {
            assert!(
                IslandClient::new(base, Some("private-token".into()))
                    .validate_base()
                    .is_ok(),
                "{base}"
            );
        }
        assert!(IslandClient::new("http://example.com", None)
            .with_token(Some("private-token".into()))
            .validate_base()
            .is_err());
    }

    #[test]
    fn redirect_does_not_forward_a_request_or_bearer_token() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").expect("local test listener");
        let port = listener.local_addr().expect("listener address").port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("local request");
            let mut request = [0u8; 2048];
            let count = stream.read(&mut request).expect("read request");
            let headers = String::from_utf8_lossy(&request[..count]);
            assert!(headers.contains("Bearer local-test-token"));
            stream
                .write_all(
                    b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/api/version\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .expect("write redirect");
        });

        let client = IslandClient::new(
            &format!("http://127.0.0.1:{port}"),
            Some("local-test-token".into()),
        );
        let err = client.version().expect_err("redirect must not be followed");
        // Following the redirect would produce Unreachable from port 1.
        assert!(!matches!(err, ClientError::Unreachable { .. }), "{err:?}");
        server.join().expect("redirect server completed");
    }

    #[test]
    fn failed_command_serialization_is_not_sent_as_null() {
        struct CannotSerialize;

        impl serde::Serialize for CannotSerialize {
            fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
            where
                S: serde::Serializer,
            {
                Err(serde::ser::Error::custom("intentional failure"))
            }
        }

        let client = IslandClient::new("http://127.0.0.1:1", None);
        let err = client
            .post_serialized("/api/control", &CannotSerialize)
            .expect_err("a serialization failure must not become an HTTP request");
        assert!(matches!(err, ClientError::InvalidRequest { .. }), "{err:?}");
        assert!(!err.worth_retrying());
    }
}
