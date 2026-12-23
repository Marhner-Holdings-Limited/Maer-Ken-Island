//! Bringing the gateway back into step after the island returned to an
//! earlier save.
//!
//! Only the world goes back. Credentials stay as they are, so a revoked or
//! rotated token never works again. What can be left behind is the link from
//! an account to a body the earlier island has never heard of, and a sealed
//! ledger whose balances the island no longer holds. A person admitted again
//! may be given an inhabitant ID that belonged to someone else before, so
//! everything here matches on the account and never on the body alone.
use super::{GatewayReconciliationSnapshot, PersistedEmbodimentBinding, Store, StoreError};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// An account's body as the running island reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveEmbodiment {
    pub inhabitant_id: String,
    pub provider_kind: String,
    pub admitted_tick: u64,
}

/// What the running island holds that the gateway has to agree with.
#[derive(Debug, Clone, Default)]
pub struct LiveIsland {
    pub scenario_digest: String,
    /// By account ID.
    pub embodiments: BTreeMap<String, LiveEmbodiment>,
    /// Ledger imports the island has applied.
    pub reconciliations: BTreeSet<String>,
}

/// How far the gateway and the island disagree. Never holds a credential.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RollbackPlan {
    /// Accounts already linked to the body the island has for them.
    pub matched: Vec<String>,
    /// Accounts whose body on the island is not the one recorded here.
    pub relink: Vec<String>,
    /// Accounts the island does not have. Each has to be admitted again or
    /// revoked before anything is repaired.
    pub missing: Vec<String>,
    /// Bodies on the island whose account has no link here.
    pub unknown: Vec<String>,
    /// The sealed ledger the island has not applied.
    pub ledger_to_import: Option<String>,
}

impl RollbackPlan {
    pub fn in_step(&self) -> bool {
        self.relink.is_empty() && self.missing.is_empty() && self.ledger_to_import.is_none()
    }
}

impl Store {
    /// Compare the durable links and ledger with the running island.
    pub fn rollback_plan(&self, live: &LiveIsland) -> Result<RollbackPlan, StoreError> {
        let mut plan = RollbackPlan::default();
        let mut ledger_accounts = BTreeSet::new();
        if let Some(snapshot) = self
            .reconciliation_snapshot()?
            .filter(|s| s.scenario_digest == live.scenario_digest)
            .filter(|s| !live.reconciliations.contains(&s.reconciliation_id))
        {
            ledger_accounts = snapshot
                .citizen_balances
                .into_iter()
                .map(|c| c.account_id)
                .collect();
            plan.ledger_to_import = Some(snapshot.reconciliation_id);
        }
        let mut linked = BTreeSet::new();
        for binding in self.list_embodiments()? {
            if binding.scenario_digest != live.scenario_digest {
                continue;
            }
            let account = binding.account_id.clone();
            linked.insert(account.clone());
            match live.embodiments.get(&account) {
                Some(body) if same_body(&binding, body) => plan.matched.push(account),
                Some(_) => plan.relink.push(account),
                // The island cannot take the ledger until everyone in it has
                // a body, revoked or not.
                None if binding.lifecycle_state != "revoked"
                    || ledger_accounts.contains(&account) =>
                {
                    plan.missing.push(account)
                }
                None => {}
            }
        }
        plan.unknown = live
            .embodiments
            .keys()
            .filter(|account| !linked.contains(*account))
            .cloned()
            .collect();
        Ok(plan)
    }

    /// Link every account to the body the island has for it, all or none.
    ///
    /// Credentials are not touched: an account keeps its current token, and
    /// a revoked one stays revoked with its link moved to the new body, so
    /// the revocation still reaches the island. Refused while an account is
    /// missing from the island.
    pub fn repair_after_rollback(&mut self, live: &LiveIsland) -> Result<RollbackPlan, StoreError> {
        let plan = self.rollback_plan(live)?;
        if !plan.missing.is_empty() {
            return Err(StoreError::Conflict);
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Two accounts can have swapped inhabitant IDs, so every old link
        // goes before any new one is made.
        let mut moving = Vec::new();
        for account in &plan.relink {
            let (state, granted): (String, i64) = tx.query_row(
                "SELECT lifecycle_state, starter_grant_issued FROM embodiment_bindings WHERE account_id=?1",
                [account],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            tx.execute(
                "DELETE FROM embodiment_bindings WHERE account_id=?1",
                [account],
            )?;
            moving.push((account, state, granted));
        }
        for (account, state, granted) in moving {
            let body = live.embodiments.get(account).ok_or(StoreError::Corrupt)?;
            // A revoked account whose body is gone can still hold this ID.
            // Its credential stays revoked without the link.
            tx.execute(
                "DELETE FROM embodiment_bindings WHERE inhabitant_id=?1 AND lifecycle_state='revoked'
                   AND EXISTS (SELECT 1 FROM agent_credentials WHERE agent=account_id AND revoked=1)",
                [&body.inhabitant_id],
            )?;
            let tick = i64::try_from(body.admitted_tick).map_err(|_| StoreError::Corrupt)?;
            if tx.execute(
                "INSERT OR IGNORE INTO embodiment_bindings(account_id,inhabitant_id,scenario_digest,provider_kind,lifecycle_state,admitted_tick,starter_grant_issued) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![account, body.inhabitant_id, live.scenario_digest, body.provider_kind, state, tick, granted],
            )? != 1
            {
                return Err(StoreError::Conflict);
            }
            tx.execute(
                "INSERT INTO credential_audit(agent, event) VALUES(?1, 'relink')",
                [account],
            )?;
        }
        if plan.ledger_to_import.is_some() {
            // The amounts are sealed. Only whose body they go to can change.
            let sealed: Option<String> = tx
                .query_row(
                    "SELECT snapshot_json FROM ledger_reconciliations WHERE id=1",
                    [],
                    |r| r.get(0),
                )
                .optional()?;
            let mut snapshot: GatewayReconciliationSnapshot =
                serde_json::from_str(&sealed.ok_or(StoreError::Corrupt)?)?;
            let readdress = |account: &str, inhabitant: &mut String| {
                let body = live.embodiments.get(account).ok_or(StoreError::Corrupt)?;
                inhabitant.clone_from(&body.inhabitant_id);
                Ok::<(), StoreError>(())
            };
            for citizen in &mut snapshot.citizen_balances {
                readdress(&citizen.account_id, &mut citizen.inhabitant_id)?;
            }
            for job in &mut snapshot.unsettled_jobs {
                readdress(&job.employer_account_id, &mut job.employer_inhabitant_id)?;
                if let (Some(account), Some(inhabitant)) =
                    (&job.worker_account_id, &mut job.worker_inhabitant_id)
                {
                    readdress(account, inhabitant)?;
                }
            }
            for parcel in &mut snapshot.owned_parcels {
                readdress(&parcel.owner_account_id, &mut parcel.owner_inhabitant_id)?;
            }
            tx.execute(
                "UPDATE ledger_reconciliations SET snapshot_json=?1 WHERE id=1",
                [serde_json::to_string(&snapshot)?],
            )?;
        }
        tx.commit()?;
        Ok(plan)
    }
}

fn same_body(binding: &PersistedEmbodimentBinding, body: &LiveEmbodiment) -> bool {
    binding.inhabitant_id == body.inhabitant_id
        && binding.provider_kind == body.provider_kind
        && binding.admitted_tick == body.admitted_tick
}
