//! Participant credentials stop at the gateway. Only fixed external command
//! routes are reachable on the operator-configured loopback island.
use super::{bearer, error, rate_limited_response, respond, GatewayRateLimiter};
use mk_civilisation::{PersistedEmbodimentBinding, Store, StoreError};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    env,
    sync::{Arc, Mutex},
    time::Duration,
};
use warp::{http::StatusCode, hyper::body::Bytes, reply::Response, Filter};

#[derive(Clone, Copy)]
enum Kind {
    Poll,
    Timed,
    Society,
    Social,
    Lifecycle,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    command_id: String,
    action: Value,
    account_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Social {
    action: String,
    target_id: String,
    actor_id: Option<String>,
    accept: Option<bool>,
}

fn translate(
    kind: Kind,
    binding: &PersistedEmbodimentBinding,
    input: Input,
) -> Option<(&'static str, Value)> {
    let account = &binding.account_id;
    let actor = &binding.inhabitant_id;
    if input.account_id.as_ref().is_some_and(|id| id != account)
        || input.command_id.is_empty()
        || input.command_id.len() > 128
        || !input
            .command_id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    {
        return None;
    }
    let mut command = json!({"account_id":account,"command_id":input.command_id});
    match kind {
        Kind::Poll => None,
        Kind::Lifecycle => {
            let variant = match input.action.as_str()? {
                "disconnect" => "Disconnect",
                "reconnect" => "Reconnect",
                "revoke" => "Revoke",
                _ => return None,
            };
            Some((
                "embodiments/lifecycle",
                json!({"Participant":{
                    "account_id":account, "inhabitant_id":actor,
                    "admitted_tick":binding.admitted_tick,
                    "command_id":input.command_id, "action":variant
                }}),
            ))
        }
        Kind::Timed | Kind::Society => {
            let mut fields = input.action;
            let map = fields.as_object_mut()?;
            let action = map.remove("action")?;
            let variant = if matches!(kind, Kind::Society) {
                match action.as_str()? {
                    "transfer_money" => "TransferMoney",
                    "claim_land_parcel" => "ClaimLandParcel",
                    "list_land_parcel" => "ListLandParcel",
                    "buy_land_parcel" => "BuyLandParcel",
                    "cancel_land_listing" => "CancelLandListing",
                    "list_material_offer" => "ListMaterialOffer",
                    "accept_material_offer" => "AcceptMaterialOffer",
                    "cancel_material_offer" => "CancelMaterialOffer",
                    "post_job_contract" => "PostJobContract",
                    "claim_job_contract" => "ClaimJobContract",
                    "settle_job_contract" => "SettleJobContract",
                    "cancel_job_contract" => "CancelJobContract",
                    "register_enterprise" => "RegisterEnterprise",
                    "offer_employment" => "OfferEmployment",
                    "accept_employment" => "AcceptEmployment",
                    _ => return None,
                }
            } else {
                match action.as_str()? {
                    "travel_land" => "TravelLand",
                    "build_vessel" => "BuildVessel",
                    "travel_sea" => "TravelSea",
                    "fish" => "Fish",
                    "harvest_forest" => "HarvestForest",
                    "mine_placer" => "MinePlacer",
                    "process_charcoal" => "ProcessCharcoal",
                    "construct_structure" => "ConstructStructure",
                    "consume_food" => "ConsumeFood",
                    "consume_water" => "ConsumeWater",
                    "work_enterprise_shift" => "WorkEnterpriseShift",
                    _ => return None,
                }
            };
            if map.keys().any(|k| {
                matches!(
                    k.as_str(),
                    "account_id" | "actor_id" | "inhabitant_id" | "command_id"
                )
            }) {
                return None;
            }
            if matches!(kind, Kind::Society) {
                command["action"] = json!({(variant):fields});
                return Some(("society", command));
            }
            command["request"] = json!({(variant):fields});
            Some(("timed-actions", command))
        }
        Kind::Social => {
            let social: Social = serde_json::from_value(input.action).ok()?;
            if social.actor_id.as_ref().is_some_and(|id| id != actor)
                || social.target_id == *actor
                || social.target_id.is_empty()
            {
                return None;
            }
            let partner = social.target_id;
            command["action"] = match (social.action.as_str(), social.accept) {
                ("propose_courtship", None) => {
                    json!({"ProposeCourtship":{"proposer_id":actor,"partner_id":partner}})
                }
                ("respond_consent", Some(accept)) => {
                    json!({"RespondConsent":{"responder_id":actor,"partner_id":partner,"accept":accept}})
                }
                ("withdraw_consent", None) => {
                    json!({"WithdrawConsent":{"actor_id":actor,"partner_id":partner}})
                }
                ("attempt_consensual_intimacy", None) => {
                    json!({"AttemptConsensualIntimacy":{"initiator_id":actor,"partner_id":partner}})
                }
                _ => return None,
            };
            Some(("social", command))
        }
    }
}

fn fail(status: StatusCode, code: &str) -> Response {
    respond(status, json!({"error":code}))
}

struct Island {
    agent: ureq::Agent,
    port: u16,
    token: String,
    digest: String,
}

impl Island {
    fn configured() -> Option<Self> {
        Some(Self {
            port: env::var("MAER_ISLAND_PORT")
                .ok()?
                .parse::<u16>()
                .ok()
                .filter(|p| *p > 0)?,
            token: env::var("ISLAND_CONTROL_TOKEN")
                .ok()
                .filter(|s| !s.trim().is_empty())?,
            digest: env::var("MAER_SCENARIO_DIGEST").ok()?,
            agent: ureq::AgentBuilder::new()
                .redirects(0)
                .try_proxy_from_env(false)
                .timeout(Duration::from_secs(5))
                .build(),
        })
    }

    fn request(&self, method: &str, path: &str) -> ureq::Request {
        self.agent
            .request(
                method,
                &format!("http://127.0.0.1:{}/api/world/{path}", self.port),
            )
            .set("Authorization", &format!("Bearer {}", self.token))
    }

    fn projection(&self) -> Result<Value, StatusCode> {
        let reply = self
            .request("GET", "operator")
            .call()
            .map_err(|e| match e {
                ureq::Error::Status(429, _) => StatusCode::TOO_MANY_REQUESTS,
                _ => StatusCode::BAD_GATEWAY,
            })?;
        let state = reply
            .into_json::<Value>()
            .map_err(|_| StatusCode::BAD_GATEWAY)?;
        if state["scenario_digest"].as_str() != Some(self.digest.as_str()) {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(state)
    }

    fn binding(
        &self,
        account: &str,
        actor: &str,
    ) -> Result<PersistedEmbodimentBinding, StatusCode> {
        let data = self.projection()?;
        let b = data["embodiments"]
            .as_array()
            .ok_or(StatusCode::BAD_GATEWAY)?
            .iter()
            .find(|b| b["account_id"] == account && b["inhabitant_id"] == actor)
            .ok_or(StatusCode::FORBIDDEN)?;
        let state = match b["state"].as_str() {
            Some("ActiveConnected") => "connected",
            Some("ActiveDisconnected") => "disconnected",
            _ => return Err(StatusCode::FORBIDDEN),
        };
        Ok(PersistedEmbodimentBinding {
            account_id: account.into(),
            inhabitant_id: actor.into(),
            scenario_digest: self.digest.clone(),
            provider_kind: b["provider_kind"]
                .as_str()
                .ok_or(StatusCode::BAD_GATEWAY)?
                .into(),
            lifecycle_state: state.into(),
            admitted_tick: b["admitted_tick"].as_u64().ok_or(StatusCode::BAD_GATEWAY)?,
            starter_grant_issued: false,
        })
    }
}

// Revocation is terminal in the store and idempotent in the engine. Recheck
// even after success so restoring an older island cannot revive control.
fn reconcile_revocations(store: &Mutex<Store>, island: &Island) -> Result<(), ()> {
    let revoked = store
        .lock()
        .map_err(|_| ())?
        .revoked_participants(&island.digest)
        .map_err(|_| ())?;
    if revoked.is_empty() {
        return Ok(());
    }
    // Release SQLite before any network operation. One projection per pass.
    let projection = island.projection().map_err(|_| ())?;
    let accounts: std::collections::BTreeMap<_, _> = projection["embodiments"]
        .as_array()
        .ok_or(())?
        .iter()
        .filter_map(|b| Some((b["account_id"].as_str()?, b)))
        .collect();
    let mut budget = 4;
    for binding in revoked {
        let Some(live) = accounts.get(binding.account_id.as_str()) else {
            continue;
        };
        if !matches!(
            live["state"].as_str(),
            Some("ActiveConnected" | "ActiveDisconnected")
        ) || live["inhabitant_id"] != binding.inhabitant_id
            || live["provider_kind"] != binding.provider_kind
            || live["admitted_tick"].as_u64() != Some(binding.admitted_tick)
        {
            continue;
        }
        let reply = island
            .request("POST", "embodiments/lifecycle")
            .send_json(json!({"Revoke":{"account_id":binding.account_id}}))
            .map_err(|_| ())?;
        if reply.status() != 202 {
            return Err(());
        }
        budget -= 1;
        if budget == 0 {
            break;
        }
    }
    Ok(())
}

pub(super) fn monitor_revocations(store: Arc<Mutex<Store>>) {
    let Some(island) = Island::configured() else {
        return;
    };
    let island = Arc::new(island);
    tokio::spawn(async move {
        let mut failed = false;
        loop {
            let db = store.clone();
            let upstream = island.clone();
            let result =
                tokio::task::spawn_blocking(move || reconcile_revocations(&db, &upstream)).await;
            let retry = !matches!(result, Ok(Ok(())));
            if retry && !failed {
                eprintln!("Regional revocation sync failed. Retrying automatically.");
            }
            failed = retry;
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}

pub(super) fn live_binding(
    account: &str,
    actor: &str,
) -> Result<PersistedEmbodimentBinding, StatusCode> {
    Island::configured()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?
        .binding(account, actor)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Poll {
    command: u64,
    receipt: String,
}

fn receipt(token: &str, binding: &PersistedEmbodimentBinding, queue: u128, number: u64) -> String {
    let key = blake3::derive_key("maer-gateway regional receipt v1", token.as_bytes());
    let payload = json!([
        binding.scenario_digest,
        binding.account_id,
        binding.inhabitant_id,
        binding.admitted_tick,
        queue.to_string(),
        number
    ]);
    let mac = blake3::keyed_hash(&key, payload.to_string().as_bytes());
    format!("{queue}.{}", mac.to_hex())
}

fn poll(island: &Island, binding: &PersistedEmbodimentBinding, input: Poll) -> Response {
    let missing = || fail(StatusCode::NOT_FOUND, "unknown_receipt");
    let Some(queue) = input
        .receipt
        .split_once('.')
        .and_then(|(id, _)| id.parse::<u128>().ok())
    else {
        return missing();
    };
    let number = input.command;
    let expected = receipt(&island.token, binding, queue, number);
    if !super::constant_time_token_eq(&input.receipt, &expected) {
        return missing();
    }
    match island.request("GET", &format!("commands/{number}")).call() {
        Ok(reply) => {
            if reply
                .header("x-island-queue")
                .and_then(|id| id.parse::<u128>().ok())
                != Some(queue)
            {
                return missing();
            }
            if let Ok(body) = reply.into_json::<Value>() {
                if let Some(state @ ("queued" | "intervened" | "refused")) = body["state"].as_str()
                {
                    return respond(StatusCode::OK, json!({"command":number,"state":state}));
                }
            }
        }
        Err(ureq::Error::Status(404, _)) => return missing(),
        Err(ureq::Error::Status(429, _)) => return rate_limited_response(1),
        _ => {}
    }
    fail(StatusCode::BAD_GATEWAY, "island_unavailable")
}

fn forward(path: &str, command: Value, id: &str, binding: &PersistedEmbodimentBinding) -> Response {
    let Some(island) = Island::configured() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "island_unconfigured");
    };
    if island.digest != binding.scenario_digest {
        return fail(StatusCode::FORBIDDEN, "scenario_mismatch");
    }
    match island.binding(&binding.account_id, &binding.inhabitant_id) {
        Ok(live)
            if live.provider_kind == binding.provider_kind
                && live.admitted_tick == binding.admitted_tick => {}
        Err(StatusCode::TOO_MANY_REQUESTS) => return rate_limited_response(1),
        Err(StatusCode::BAD_GATEWAY) => return fail(StatusCode::BAD_GATEWAY, "island_unavailable"),
        _ => return fail(StatusCode::FORBIDDEN, "forbidden"),
    }
    let result = island.request("POST", path).send_json(command);
    match result {
        Ok(reply) if reply.status() == 202 => {
            if let Some((number, queue)) = reply.into_json::<Value>().ok().and_then(|body| {
                Some((
                    body["command"].as_u64()?,
                    body["queue"].as_str()?.parse::<u128>().ok()?,
                ))
            }) {
                let proof = receipt(&island.token, binding, queue, number);
                return respond(
                    StatusCode::ACCEPTED,
                    json!({"command_id":id,"command":number,"state":"queued","receipt":proof}),
                );
            }
        }
        Err(ureq::Error::Status(400, _)) => return fail(StatusCode::BAD_REQUEST, "invalid"),
        Err(ureq::Error::Status(409, _)) => return fail(StatusCode::CONFLICT, "unavailable"),
        Err(ureq::Error::Status(429, _)) => return rate_limited_response(1),
        _ => {}
    }
    fail(StatusCode::BAD_GATEWAY, "island_unavailable")
}

pub(super) fn routes(store: Arc<Mutex<Store>>) -> warp::filters::BoxedFilter<(Response,)> {
    let limits = GatewayRateLimiter::new(30, 300);
    warp::path!("v1" / "timed-actions")
        .map(|| Kind::Timed)
        .or(warp::path!("v1" / "society").map(|| Kind::Society))
        .unify()
        .or(warp::path!("v1" / "social").map(|| Kind::Social))
        .unify()
        .or(warp::path!("v1" / "embodiment" / "lifecycle").map(|| Kind::Lifecycle))
        .unify()
        .or(warp::path!("v1" / "outcome").map(|| Kind::Poll))
        .unify()
        .and(warp::post())
        .and(warp::header::optional::<String>("authorization"))
        .and(warp::body::content_length_limit(8192))
        .and(warp::body::bytes())
        .then(move |kind, header: Option<String>, body: Bytes| {
            let store = store.clone();
            let limits = limits.clone();
            async move {
                tokio::task::spawn_blocking(move || {
                    let result = bearer(&header).and_then(|token| {
                        store
                            .lock()
                            .map_err(|_| StoreError::Corrupt)?
                            .participant_binding(token)
                    });
                    let binding = match result {
                        Ok(b) => b,
                        Err(e) => return error(e),
                    };
                    let now = limits.origin.elapsed().as_millis() as u64;
                    if let Err(wait) = limits.check_at(&binding.account_id, now) {
                        return rate_limited_response(wait);
                    }
                    if matches!(kind, Kind::Poll) {
                        let Some(island) = Island::configured() else {
                            return fail(StatusCode::SERVICE_UNAVAILABLE, "island_unconfigured");
                        };
                        if island.digest != binding.scenario_digest {
                            return fail(StatusCode::FORBIDDEN, "scenario_mismatch");
                        }
                        return match serde_json::from_slice(&body) {
                            Ok(input) => poll(&island, &binding, input),
                            Err(_) => fail(StatusCode::BAD_REQUEST, "invalid"),
                        };
                    }
                    let Ok(input) = serde_json::from_slice::<Input>(&body) else {
                        return fail(StatusCode::BAD_REQUEST, "invalid");
                    };
                    let id = input.command_id.clone();
                    let Some((path, command)) = translate(kind, &binding, input) else {
                        return fail(StatusCode::BAD_REQUEST, "invalid");
                    };
                    forward(path, command, &id, &binding)
                })
                .await
                .unwrap_or_else(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal_error"))
            }
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipt_is_bound_to_the_queue_command_and_admission() {
        let mut binding = PersistedEmbodimentBinding {
            account_id: "alice".into(),
            inhabitant_id: "person-a".into(),
            scenario_digest: "a".repeat(64),
            provider_kind: "external.llm-v1".into(),
            lifecycle_state: "connected".into(),
            admitted_tick: 1,
            starter_grant_issued: false,
        };
        let proof = receipt("key", &binding, u128::MAX, 9);
        assert_ne!(proof, receipt("key", &binding, 1, 9));
        assert_ne!(proof, receipt("key", &binding, u128::MAX, 10));
        assert_ne!(proof, receipt("rotated", &binding, u128::MAX, 9));
        binding.admitted_tick += 1;
        assert_ne!(proof, receipt("key", &binding, u128::MAX, 9));
    }
}
