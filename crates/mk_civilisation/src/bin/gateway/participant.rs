//! Participant credentials stop at the gateway. Only fixed external command
//! routes are reachable on the operator-configured loopback island.
use super::{bearer, error, rate_limited_response, respond, GatewayRateLimiter};
use mk_civilisation::{
    LiveEmbodiment, LiveIsland, PersistedEmbodimentBinding, RollbackPlan, Store, StoreError,
};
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
                    "drop_anchor" => "DropAnchor",
                    "raise_anchor" => "RaiseAnchor",
                    "swim" => "Swim",
                    "swim_to_vessel" => "SwimToVessel",
                    "harvest_forest" => "HarvestForest",
                    "mine_placer" => "MinePlacer",
                    "quarry_stone" => "QuarryStone",
                    "process_charcoal" => "ProcessCharcoal",
                    "construct_structure" => "ConstructStructure",
                    "lend_a_hand" => "LendAHand",
                    "consume_food" => "ConsumeFood",
                    "consume_water" => "ConsumeWater",
                    "work_enterprise_shift" => "WorkEnterpriseShift",
                    "process_payroll" => "ProcessPayroll",
                    "evict_tenant" => "EvictTenant",
                    "see_doctor" => "SeeDoctor",
                    "buy_gas" => "BuyGas",
                    "buy_home" => "BuyHome",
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
            // An action without details is written as nothing, not as an empty
            // record.
            if matches!(variant, "SeeDoctor" | "BuyGas" | "BuyHome") {
                fields = Value::Null;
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
        Self::binding_in(&self.projection()?, &self.digest, account, actor)
    }

    fn binding_in(
        data: &Value,
        digest: &str,
        account: &str,
        actor: &str,
    ) -> Result<PersistedEmbodimentBinding, StatusCode> {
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
            scenario_digest: digest.into(),
            provider_kind: b["provider_kind"]
                .as_str()
                .ok_or(StatusCode::BAD_GATEWAY)?
                .into(),
            lifecycle_state: state.into(),
            admitted_tick: b["admitted_tick"].as_u64().ok_or(StatusCode::BAD_GATEWAY)?,
            starter_grant_issued: false,
        })
    }

    fn live(&self) -> Result<LiveIsland, String> {
        let state = self.projection().map_err(|status| match status {
            StatusCode::FORBIDDEN => "the island is running a different scenario".to_string(),
            _ => "the island cannot be reached".to_string(),
        })?;
        parse_live(&state, &self.digest)
            .ok_or_else(|| "the island sent an operator view this gateway cannot read".into())
    }

    /// Queue the sealed ledger on the island and wait to hear it was applied.
    fn import_ledger(&self, import: &impl serde::Serialize) -> Result<(), String> {
        let queued = self
            .request("POST", "reconcile")
            .send_json(import)
            .map_err(|_| "the island did not accept the ledger import")?
            .into_json::<Value>()
            .ok()
            .and_then(|body| body["command"].as_u64())
            .ok_or("the island did not say where the ledger import was queued")?;
        for _ in 0..240 {
            std::thread::sleep(Duration::from_millis(500));
            let Ok(reply) = self
                .request("GET", &format!("commands/{queued}"))
                .call()
                .map_err(|_| ())
                .and_then(|reply| reply.into_json::<Value>().map_err(|_| ()))
            else {
                continue;
            };
            match reply["state"].as_str() {
                Some("queued") => {}
                Some("intervened") => return Ok(()),
                _ => return Err(format!("the island refused the ledger import: {reply}")),
            }
        }
        Err("the island has not applied the ledger import yet; check rollback-status".into())
    }
}

fn parse_live(state: &Value, digest: &str) -> Option<LiveIsland> {
    let embodiments = state["embodiments"]
        .as_array()?
        .iter()
        .map(|b| {
            Some((
                b["account_id"].as_str()?.to_string(),
                LiveEmbodiment {
                    inhabitant_id: b["inhabitant_id"].as_str()?.into(),
                    provider_kind: b["provider_kind"].as_str()?.into(),
                    admitted_tick: b["admitted_tick"].as_u64()?,
                },
            ))
        })
        .collect::<Option<_>>()?;
    let reconciliations = state["reconciliations"]
        .as_array()?
        .iter()
        .map(|id| Some(id.as_str()?.to_string()))
        .collect::<Option<_>>()?;
    Some(LiveIsland {
        scenario_digest: digest.into(),
        embodiments,
        reconciliations,
    })
}

/// Report how far the store is from the running island. Changes nothing.
pub(super) fn rollback_status(store: &Store) -> Result<RollbackPlan, String> {
    let island = Island::configured().ok_or("the island connection is not configured")?;
    store
        .rollback_plan(&island.live()?)
        .map_err(|e| format!("{e:?}"))
}

/// Relink accounts to the island's bodies, then send it the sealed ledger if
/// it has not applied that. Safe to run again after any failure.
pub(super) fn rollback_repair(store: &mut Store) -> Result<RollbackPlan, String> {
    let island = Island::configured().ok_or("the island connection is not configured")?;
    let live = island.live()?;
    let plan = store.rollback_plan(&live).map_err(|e| format!("{e:?}"))?;
    if !plan.missing.is_empty() {
        return Err(format!(
            "nothing was changed: the island has nobody for {}. Admit each of them again under \
             the same account ID. An account that is not coming back can be revoked instead, \
             unless its balance is in the ledger still to be imported.",
            plan.missing.join(", ")
        ));
    }
    store
        .repair_after_rollback(&live)
        .map_err(|e| format!("nothing was changed: {e:?}"))?;
    if plan.ledger_to_import.is_some() {
        let import = store
            .reconciliation_import()
            .map_err(|e| format!("{e:?}"))?
            .ok_or("the sealed ledger is missing")?;
        island.import_ledger(&import)?;
    }
    Ok(plan)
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

fn ledger_applied(state: &Value, id: &str) -> bool {
    state["reconciliations"]
        .as_array()
        .is_some_and(|applied| applied.iter().any(|done| done == id))
}

fn forward(
    path: &str,
    command: Value,
    id: &str,
    binding: &PersistedEmbodimentBinding,
    ledger: Option<&str>,
) -> Response {
    let Some(island) = Island::configured() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "island_unconfigured");
    };
    if island.digest != binding.scenario_digest {
        return fail(StatusCode::FORBIDDEN, "scenario_mismatch");
    }
    let state = match island.projection() {
        Ok(state) => state,
        Err(StatusCode::TOO_MANY_REQUESTS) => return rate_limited_response(1),
        Err(StatusCode::BAD_GATEWAY) => return fail(StatusCode::BAD_GATEWAY, "island_unavailable"),
        Err(_) => return fail(StatusCode::FORBIDDEN, "forbidden"),
    };
    match Island::binding_in(
        &state,
        &island.digest,
        &binding.account_id,
        &binding.inhabitant_id,
    ) {
        Ok(live)
            if live.provider_kind == binding.provider_kind
                && live.admitted_tick == binding.admitted_tick => {}
        Err(StatusCode::BAD_GATEWAY) => return fail(StatusCode::BAD_GATEWAY, "island_unavailable"),
        _ => return fail(StatusCode::FORBIDDEN, "forbidden"),
    }
    if ledger.is_some_and(|id| !ledger_applied(&state, id)) {
        return fail(StatusCode::CONFLICT, "ledger_not_imported");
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
                        let store = store.lock().map_err(|_| StoreError::Corrupt)?;
                        let binding = store.participant_binding(token)?;
                        // Someone whose old balance is still to arrive must
                        // not act without it. Leaving is always allowed.
                        let ledger = if binding.starter_grant_issued
                            && !matches!(kind, Kind::Lifecycle | Kind::Poll)
                        {
                            store.reconciliation_marker()?.map(|m| m.reconciliation_id)
                        } else {
                            None
                        };
                        Ok((binding, ledger))
                    });
                    let (binding, ledger) = match result {
                        Ok(found) => found,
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
                    forward(path, command, &id, &binding, ledger.as_deref())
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
    fn a_ledger_counts_only_when_the_island_lists_it() {
        assert!(ledger_applied(&json!({"reconciliations":["a","b"]}), "b"));
        assert!(!ledger_applied(&json!({"reconciliations":["a"]}), "b"));
        assert!(!ledger_applied(&json!({}), "b"));
        assert!(parse_live(&json!({"embodiments":[]}), "d").is_none());
    }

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
