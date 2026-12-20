//! Canonical embodiment & cognition-provider binding (Hybrid Civilisation Gate 2).
//!
//! Native humans retain their autonomous cognition (`HumanBeing::decide`), while
//! external AI accounts control only their authorized living biological
//! inhabitant via validated, tick-ordered commands and a deterministic
//! disconnect fallback policy. Credentials, tokens, and provider secrets never
//! enter this module or engine snapshots/replay logs.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use mk_core::human::{BiologicalSex, HumanStatus};
use serde::{Deserialize, Serialize};

use super::create_human::{CreateHumanError, CreatedIslander, IslandCreateHuman};
use super::life::IslandLife;
use crate::agents::{ActionKind, AgentAction, AgentWorldObservation};
use crate::humans::{HumanBeing, HumanSystem};

/// Minimum biological age (years) for adult consent and independent external entry.
pub const MINIMUM_ADULT_CONSENT_AGE_YEARS: f64 = 18.0;
/// Alias preserved for Gate 2 compatibility.
pub const MINIMUM_EXTERNAL_ADULT_AGE_YEARS: f64 = MINIMUM_ADULT_CONSENT_AGE_YEARS;
/// Minimum age gap (years) between a consenting simulated parent and a minor entrant.
pub const MINIMUM_PARENT_AGE_GAP_YEARS: f64 = 12.0;

/// Bounded per-account command-id history for deterministic idempotency.
pub const MAX_RECENT_COMMAND_IDS: usize = 1024;

/// Maximum length for account and command identifiers.
const MAX_IDENTIFIER_LEN: usize = 128;

/// Maximum length for non-secret provider labels.
const MAX_PROVIDER_KIND_LEN: usize = 64;

/// Who supplies decisions for a biological inhabitant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CognitionProvider {
    Native,
    External {
        account_id: String,
        state: EmbodimentState,
        fallback: DisconnectFallbackPolicy,
    },
}

/// Deterministic fallback policy when an externally controlled body has no
/// connected external intention for the current tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DisconnectFallbackPolicy {
    /// Pure deterministic biological survival: sleep/rest, hydrate, eat, seek
    /// shelter in extreme temperatures, or remain idle. Never uses RNG,
    /// wall-clock, or network, and never initiates social/reproductive/harm or
    /// computer-bridge commitments.
    #[default]
    SafeSurvival,
}

impl DisconnectFallbackPolicy {
    pub fn decide(&self, human: &HumanBeing, observation: &AgentWorldObservation) -> AgentAction {
        match self {
            Self::SafeSurvival => {
                if human.circadian.asleep
                    || human.circadian.is_bedtime(human.needs.fatigue)
                    || human.needs.fatigue >= 0.8
                {
                    AgentAction {
                        kind: ActionKind::Rest,
                        intensity: 0.0,
                    }
                } else if human.needs.thirst >= 0.45 {
                    AgentAction {
                        kind: ActionKind::SeekWater,
                        intensity: 0.8,
                    }
                } else if human.needs.hunger >= 0.45 {
                    AgentAction {
                        kind: ActionKind::SeekFood,
                        intensity: 0.8,
                    }
                } else if (observation.ambient_temperature_c < 8.0
                    || observation.ambient_temperature_c > 36.0)
                    && observation.shelter_quality < 0.8
                {
                    AgentAction {
                        kind: ActionKind::SeekShelter,
                        intensity: 0.8,
                    }
                } else {
                    AgentAction::idle()
                }
            }
        }
    }
}

/// Lifecycle state of an external account's binding to a biological inhabitant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EmbodimentState {
    ActiveConnected,
    ActiveDisconnected,
    Revoked { revoked_at_tick: u64 },
    Deceased { died_at_tick: u64 },
    Removed { removed_at_tick: u64 },
}

/// Safe canonical in-world action intents an external controller may submit.
///
/// Deliberately omits `WebSearch` and `SendEmail` (no host/private
/// infrastructure access) and defers `Intimacy`/`Harm` until Gate 5 reciprocal
/// consent/conflict contracts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExternalActionIntent {
    Idle,
    Rest,
    SeekWater,
    SeekFood,
    SeekShelter,
    SocialApproach,
    Explore,
    Gather,
    Mine,
    Move,
    Build,
    Craft,
    Transfer,
    Code,
    Work,
    Buy,
}

impl ExternalActionIntent {
    pub fn to_action_kind(self) -> ActionKind {
        match self {
            Self::Idle => ActionKind::Idle,
            Self::Rest => ActionKind::Rest,
            Self::SeekWater => ActionKind::SeekWater,
            Self::SeekFood => ActionKind::SeekFood,
            Self::SeekShelter => ActionKind::SeekShelter,
            Self::SocialApproach => ActionKind::SocialApproach,
            Self::Explore => ActionKind::Explore,
            Self::Gather => ActionKind::Gather,
            Self::Mine => ActionKind::Mine,
            Self::Move => ActionKind::Move,
            Self::Build => ActionKind::Build,
            Self::Craft => ActionKind::Craft,
            Self::Transfer => ActionKind::Transfer,
            Self::Code => ActionKind::Code,
            Self::Work => ActionKind::Work,
            Self::Buy => ActionKind::Buy,
        }
    }
}

/// One validated external intention queued for the next matching substep.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueuedExternalIntention {
    pub command_id: String,
    pub submitted_tick: u64,
    pub intent: ExternalActionIntent,
    pub intensity: f64,
}

/// Authoritative binding between one external account and one canonical
/// biological inhabitant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmbodimentBinding {
    pub account_id: String,
    pub inhabitant_id: String,
    pub provider_kind: String,
    pub admitted_tick: u64,
    pub state: EmbodimentState,
    pub fallback_policy: DisconnectFallbackPolicy,
    pub starter_grant_issued: bool,
    pub pending_intention: Option<QueuedExternalIntention>,
    pub last_executed_tick: Option<u64>,
    pub recent_command_ids: VecDeque<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guardian_parent_ids: Vec<String>,
}

/// Registry of all external embodiment bindings on an island.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EmbodimentRegistry {
    pub by_account: BTreeMap<String, EmbodimentBinding>,
    pub by_inhabitant: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parenting_consents: BTreeMap<String, bool>,
}

pub fn valid_identifier(id: &str, max_len: usize) -> bool {
    !id.is_empty()
        && id.len() <= max_len
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn valid_provider_kind(kind: &str) -> bool {
    !kind.is_empty()
        && kind.len() <= MAX_PROVIDER_KIND_LEN
        && kind
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

fn is_protected_founder(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.eq_ignore_ascii_case("gem-d") || trimmed.eq_ignore_ascii_case("gem-k")
}

impl EmbodimentRegistry {
    pub fn is_empty(&self) -> bool {
        self.by_account.is_empty()
            && self.by_inhabitant.is_empty()
            && self.parenting_consents.is_empty()
    }

    pub fn cognition_provider(&self, inhabitant_id: &str) -> CognitionProvider {
        match self
            .by_inhabitant
            .get(inhabitant_id)
            .and_then(|account_id| self.by_account.get(account_id))
        {
            Some(binding) => CognitionProvider::External {
                account_id: binding.account_id.clone(),
                state: binding.state,
                fallback: binding.fallback_policy,
            },
            None => CognitionProvider::Native,
        }
    }

    pub fn binding_by_account(&self, account_id: &str) -> Option<&EmbodimentBinding> {
        self.by_account.get(account_id)
    }

    pub fn binding_by_inhabitant(&self, inhabitant_id: &str) -> Option<&EmbodimentBinding> {
        self.by_inhabitant
            .get(inhabitant_id)
            .and_then(|account_id| self.by_account.get(account_id))
    }

    /// Return `None` for native inhabitants (so `HumanBeing::decide` runs
    /// unchanged), or `Some(AgentAction)` for externally bound inhabitants.
    pub fn decision_for(
        &self,
        human: &HumanBeing,
        observation: &AgentWorldObservation,
        tick: u64,
    ) -> Option<AgentAction> {
        let binding = self.binding_by_inhabitant(human.agent_id())?;
        match binding.state {
            EmbodimentState::ActiveConnected => {
                if let Some(queued) = &binding.pending_intention {
                    if queued.submitted_tick <= tick {
                        return Some(AgentAction {
                            kind: queued.intent.to_action_kind(),
                            intensity: queued.intensity,
                        });
                    }
                }
                Some(binding.fallback_policy.decide(human, observation))
            }
            EmbodimentState::ActiveDisconnected | EmbodimentState::Revoked { .. } => {
                Some(binding.fallback_policy.decide(human, observation))
            }
            EmbodimentState::Deceased { .. } | EmbodimentState::Removed { .. } => None,
        }
    }

    /// Clear intentions that were active for `tick` on living bound bodies.
    pub fn consume_executed_intentions(&mut self, tick: u64, alive_ids: &BTreeSet<String>) {
        for binding in self.by_account.values_mut() {
            if matches!(binding.state, EmbodimentState::ActiveConnected)
                && alive_ids.contains(&binding.inhabitant_id)
            {
                if let Some(queued) = &binding.pending_intention {
                    if queued.submitted_tick <= tick {
                        binding.pending_intention = None;
                        binding.last_executed_tick = Some(tick);
                    }
                }
            }
        }
    }

    pub fn mark_deceased(&mut self, inhabitant_id: &str, tick: u64) {
        if let Some(account_id) = self.by_inhabitant.get(inhabitant_id).cloned() {
            if let Some(binding) = self.by_account.get_mut(&account_id) {
                binding.state = EmbodimentState::Deceased { died_at_tick: tick };
                binding.pending_intention = None;
            }
        }
    }

    pub fn mark_removed(&mut self, inhabitant_id: &str, tick: u64) {
        if let Some(account_id) = self.by_inhabitant.get(inhabitant_id).cloned() {
            if let Some(binding) = self.by_account.get_mut(&account_id) {
                binding.state = EmbodimentState::Removed {
                    removed_at_tick: tick,
                };
                binding.pending_intention = None;
            }
        }
    }

    /// Read-only validation that `account_id` is an active, connected external
    /// embodiment of a living inhabitant and `command_id` has not already been
    /// accepted. Returns the bound `inhabitant_id` on success.
    pub(crate) fn check_external_command_eligibility(
        &self,
        account_id: &str,
        command_id: &str,
        humans: &HumanSystem,
    ) -> Result<String, EmbodimentError> {
        if !valid_identifier(account_id, MAX_IDENTIFIER_LEN) {
            return Err(EmbodimentError::InvalidField(
                "account_id must be 1..=128 ASCII alphanumeric, '-' or '_' characters".to_string(),
            ));
        }
        if !valid_identifier(command_id, MAX_IDENTIFIER_LEN) {
            return Err(EmbodimentError::InvalidField(
                "command_id must be 1..=128 ASCII alphanumeric, '-' or '_' characters".to_string(),
            ));
        }
        let binding = self
            .by_account
            .get(account_id)
            .ok_or_else(|| EmbodimentError::UnknownAccount(account_id.to_string()))?;

        match binding.state {
            EmbodimentState::ActiveConnected => {}
            EmbodimentState::ActiveDisconnected => {
                return Err(EmbodimentError::AccountNotConnected {
                    account_id: account_id.to_string(),
                    state: binding.state,
                });
            }
            EmbodimentState::Revoked { .. } => {
                return Err(EmbodimentError::AccountRevoked(account_id.to_string()));
            }
            EmbodimentState::Deceased { .. } | EmbodimentState::Removed { .. } => {
                return Err(EmbodimentError::InhabitantDeceased(
                    binding.inhabitant_id.clone(),
                ));
            }
        }

        let alive = humans
            .registry
            .get_human(&binding.inhabitant_id)
            .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive));
        if !alive {
            return Err(EmbodimentError::InhabitantDeceased(
                binding.inhabitant_id.clone(),
            ));
        }

        if binding
            .recent_command_ids
            .iter()
            .any(|seen| seen == command_id)
        {
            return Err(EmbodimentError::DuplicateCommandId {
                account_id: account_id.to_string(),
                command_id: command_id.to_string(),
            });
        }

        Ok(binding.inhabitant_id.clone())
    }

    /// Record an accepted `command_id` in the bounded per-account idempotency window.
    pub(crate) fn record_external_command_id(&mut self, account_id: &str, command_id: String) {
        if let Some(binding) = self.by_account.get_mut(account_id) {
            if binding.recent_command_ids.len() == MAX_RECENT_COMMAND_IDS {
                binding.recent_command_ids.pop_front();
            }
            binding.recent_command_ids.push_back(command_id);
        }
    }

    /// Verify bijectivity, identifier invariants, founder protection, and
    /// consistency with `humans.registry` on snapshot restore.
    pub fn validate_against_humans(&self, humans: &HumanSystem) -> Result<(), EmbodimentError> {
        if self.by_account.len() != self.by_inhabitant.len() {
            return Err(EmbodimentError::CorruptSnapshot(
                "embodiment account and inhabitant indices have different lengths".to_string(),
            ));
        }
        for (account_id, binding) in &self.by_account {
            if account_id != &binding.account_id
                || !valid_identifier(account_id, MAX_IDENTIFIER_LEN)
                || !valid_identifier(&binding.inhabitant_id, MAX_IDENTIFIER_LEN)
                || !valid_provider_kind(&binding.provider_kind)
            {
                return Err(EmbodimentError::CorruptSnapshot(format!(
                    "malformed embodiment binding for account '{account_id}'"
                )));
            }
            if is_protected_founder(&binding.inhabitant_id) {
                return Err(EmbodimentError::ProtectedNativeInhabitant(
                    binding.inhabitant_id.clone(),
                ));
            }
            if self.by_inhabitant.get(&binding.inhabitant_id) != Some(account_id) {
                return Err(EmbodimentError::CorruptSnapshot(format!(
                    "non-bijective embodiment mapping for '{}'",
                    binding.inhabitant_id
                )));
            }
            if let Some(pending) = &binding.pending_intention {
                if !matches!(binding.state, EmbodimentState::ActiveConnected) {
                    return Err(EmbodimentError::CorruptSnapshot(format!(
                        "inactive embodiment '{account_id}' carries a pending intention"
                    )));
                }
                if !valid_identifier(&pending.command_id, MAX_IDENTIFIER_LEN)
                    || !pending.intensity.is_finite()
                    || !(0.0..=1.0).contains(&pending.intensity)
                {
                    return Err(EmbodimentError::CorruptSnapshot(format!(
                        "invalid pending intention for account '{account_id}'"
                    )));
                }
            }
            if binding.recent_command_ids.len() > MAX_RECENT_COMMAND_IDS {
                return Err(EmbodimentError::CorruptSnapshot(format!(
                    "recent_command_ids exceeds MAX_RECENT_COMMAND_IDS for account '{account_id}'"
                )));
            }
            let mut seen_commands = BTreeSet::new();
            for cmd_id in &binding.recent_command_ids {
                if !valid_identifier(cmd_id, MAX_IDENTIFIER_LEN)
                    || !seen_commands.insert(cmd_id.as_str())
                {
                    return Err(EmbodimentError::CorruptSnapshot(format!(
                        "invalid or duplicate recent_command_id for account '{account_id}'"
                    )));
                }
            }
            if binding.guardian_parent_ids.len() > 2 {
                return Err(EmbodimentError::CorruptSnapshot(format!(
                    "guardian_parent_ids exceeds 2 for account '{account_id}'"
                )));
            }
            let mut seen_guardians = BTreeSet::new();
            for gid in &binding.guardian_parent_ids {
                if !valid_identifier(gid, MAX_IDENTIFIER_LEN)
                    || gid == &binding.inhabitant_id
                    || !seen_guardians.insert(gid.as_str())
                {
                    return Err(EmbodimentError::CorruptSnapshot(format!(
                        "invalid guardian_parent_id '{gid}' for account '{account_id}'"
                    )));
                }
            }
            let human = humans.registry.get_human(&binding.inhabitant_id);
            match binding.state {
                EmbodimentState::ActiveConnected
                | EmbodimentState::ActiveDisconnected
                | EmbodimentState::Revoked { .. } => {
                    let Some(human) = human else {
                        return Err(EmbodimentError::CorruptSnapshot(format!(
                            "active embodiment '{}' is missing from human registry",
                            binding.inhabitant_id
                        )));
                    };
                    if !matches!(human.profile.status, HumanStatus::Alive) {
                        return Err(EmbodimentError::CorruptSnapshot(format!(
                            "active embodiment '{}' is not alive",
                            binding.inhabitant_id
                        )));
                    }
                }
                EmbodimentState::Deceased { .. } => {
                    let Some(human) = human else {
                        return Err(EmbodimentError::CorruptSnapshot(format!(
                            "deceased embodiment '{}' is missing from human registry",
                            binding.inhabitant_id
                        )));
                    };
                    if !matches!(human.profile.status, HumanStatus::Dead) {
                        return Err(EmbodimentError::CorruptSnapshot(format!(
                            "deceased embodiment '{}' is still alive",
                            binding.inhabitant_id
                        )));
                    }
                }
                EmbodimentState::Removed { .. } => {
                    if human.is_some() {
                        return Err(EmbodimentError::CorruptSnapshot(format!(
                            "removed embodiment '{}' still exists in human registry",
                            binding.inhabitant_id
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Consenting simulated parent placement for a minor (`< 18.0`) external entrant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinorParentPlacement {
    pub parent_ids: Vec<String>,
}

/// Record or withdraw a living adult inhabitant's consent to parent/host minor entrants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParentingConsentCommand {
    pub inhabitant_id: String,
    pub consenting: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentingConsentOutcome {
    pub inhabitant_id: String,
    pub consenting: bool,
}

/// Request to admit a new external account with its own newly created
/// canonical biological inhabitant.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AdmitExternalAccountRequest {
    pub account_id: String,
    pub provider_kind: String,
    pub fallback_policy: DisconnectFallbackPolicy,
    #[serde(default)]
    pub minor_parent_placement: Option<MinorParentPlacement>,
    pub human: IslandCreateHuman,
}

/// Participant transitions share the same bounded command history as work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LifecycleAction {
    Disconnect,
    Reconnect,
    Revoke,
}

/// Lifecycle transition for an already-admitted external account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExternalAccountLifecycleCommand {
    Disconnect {
        account_id: String,
    },
    Reconnect {
        account_id: String,
    },
    Revoke {
        account_id: String,
    },
    // Append after the original variants to preserve historical replay encoding.
    Participant {
        account_id: String,
        inhabitant_id: String,
        admitted_tick: u64,
        command_id: String,
        action: LifecycleAction,
    },
}

/// Structured intention submitted by an active connected external account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExternalIntentionCommand {
    pub account_id: String,
    pub command_id: String,
    pub intent: ExternalActionIntent,
    pub intensity: f64,
}

#[derive(Debug, Clone)]
pub struct AdmittedEmbodiment {
    pub account_id: String,
    pub created: CreatedIslander,
    pub starter_grant_issued: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbodimentLifecycleOutcome {
    pub account_id: String,
    pub inhabitant_id: String,
    pub state: EmbodimentState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentionQueuedOutcome {
    pub account_id: String,
    pub inhabitant_id: String,
    pub command_id: String,
    pub intent: ExternalActionIntent,
}

#[derive(Debug)]
pub enum EmbodimentError {
    InvalidField(String),
    DuplicateAccount(String),
    UnknownAccount(String),
    ProtectedNativeInhabitant(String),
    UnderageExternalEmbodiment {
        age_years: f64,
        minimum_years: f64,
    },
    IneligibleOrNonConsentingParent {
        parent_id: String,
        reason: String,
    },
    AccountNotConnected {
        account_id: String,
        state: EmbodimentState,
    },
    AccountRevoked(String),
    InhabitantDeceased(String),
    DuplicateCommandId {
        account_id: String,
        command_id: String,
    },
    Create(CreateHumanError),
    CorruptSnapshot(String),
}

impl std::fmt::Display for EmbodimentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidField(why) => write!(f, "invalid embodiment field: {why}"),
            Self::DuplicateAccount(account) => {
                write!(f, "external account '{account}' is already embodied")
            }
            Self::UnknownAccount(account) => {
                write!(f, "unknown external account '{account}'")
            }
            Self::ProtectedNativeInhabitant(id) => {
                write!(f, "native inhabitant '{id}' cannot be externally embodied")
            }
            Self::UnderageExternalEmbodiment {
                age_years,
                minimum_years,
            } => write!(
                f,
                "external embodiment age {age_years:.2} is below adult minimum {minimum_years:.2}"
            ),
            Self::IneligibleOrNonConsentingParent { parent_id, reason } => write!(
                f,
                "parent '{parent_id}' is ineligible or has not consented: {reason}"
            ),
            Self::AccountNotConnected { account_id, state } => write!(
                f,
                "external account '{account_id}' is not connected (state: {state:?})"
            ),
            Self::AccountRevoked(account_id) => {
                write!(f, "external account '{account_id}' has been revoked")
            }
            Self::InhabitantDeceased(inhabitant_id) => {
                write!(f, "embodied inhabitant '{inhabitant_id}' is deceased")
            }
            Self::DuplicateCommandId {
                account_id,
                command_id,
            } => write!(
                f,
                "duplicate command_id '{command_id}' for external account '{account_id}'"
            ),
            Self::Create(err) => write!(f, "{err}"),
            Self::CorruptSnapshot(why) => write!(f, "corrupt embodiment snapshot: {why}"),
        }
    }
}

impl std::error::Error for EmbodimentError {}

impl IslandLife {
    pub fn cognition_provider(&self, agent_id: &str) -> CognitionProvider {
        self.embodiments.cognition_provider(agent_id)
    }

    pub fn set_parenting_consent(
        &mut self,
        cmd: ParentingConsentCommand,
    ) -> Result<ParentingConsentOutcome, EmbodimentError> {
        let Some(human) = self.humans.registry.get_human(&cmd.inhabitant_id) else {
            return Err(EmbodimentError::IneligibleOrNonConsentingParent {
                parent_id: cmd.inhabitant_id,
                reason: "inhabitant does not exist".to_string(),
            });
        };
        if !matches!(human.profile.status, HumanStatus::Alive) {
            return Err(EmbodimentError::IneligibleOrNonConsentingParent {
                parent_id: cmd.inhabitant_id,
                reason: "inhabitant is not alive".to_string(),
            });
        }
        if human.development.age_years < MINIMUM_ADULT_CONSENT_AGE_YEARS {
            return Err(EmbodimentError::IneligibleOrNonConsentingParent {
                parent_id: cmd.inhabitant_id,
                reason: format!(
                    "parent age {:.2} is below adult consent age {:.2}",
                    human.development.age_years, MINIMUM_ADULT_CONSENT_AGE_YEARS
                ),
            });
        }
        self.embodiments
            .parenting_consents
            .insert(cmd.inhabitant_id.clone(), cmd.consenting);
        Ok(ParentingConsentOutcome {
            inhabitant_id: cmd.inhabitant_id,
            consenting: cmd.consenting,
        })
    }

    pub fn admit_external_account(
        &mut self,
        request: AdmitExternalAccountRequest,
    ) -> Result<AdmittedEmbodiment, EmbodimentError> {
        if !valid_identifier(&request.account_id, MAX_IDENTIFIER_LEN) {
            return Err(EmbodimentError::InvalidField(
                "account_id must be 1..=128 ASCII alphanumeric, '-' or '_' characters".to_string(),
            ));
        }
        if !valid_provider_kind(&request.provider_kind) {
            return Err(EmbodimentError::InvalidField(
                "provider_kind must be 1..=64 ASCII alphanumeric, '-', '_' or '.' characters"
                    .to_string(),
            ));
        }
        if self
            .embodiments
            .by_account
            .contains_key(&request.account_id)
        {
            return Err(EmbodimentError::DuplicateAccount(request.account_id));
        }
        if is_protected_founder(&request.human.name) {
            return Err(EmbodimentError::ProtectedNativeInhabitant(
                request.human.name.trim().to_string(),
            ));
        }
        let requested_name = request.human.name.trim();
        if self.humans.registry.iter().any(|human| {
            matches!(
                self.embodiments.cognition_provider(human.agent_id()),
                CognitionProvider::Native
            ) && human.agent_id().eq_ignore_ascii_case(requested_name)
        }) {
            return Err(EmbodimentError::ProtectedNativeInhabitant(
                requested_name.to_string(),
            ));
        }
        if !request.human.age_years.is_finite() || request.human.age_years < 0.0 {
            return Err(EmbodimentError::InvalidField(
                "age_years must be finite and non-negative".to_string(),
            ));
        }

        let is_minor = request.human.age_years < MINIMUM_ADULT_CONSENT_AGE_YEARS;
        let (created, guardian_parent_ids) = if is_minor {
            let Some(placement) = request.minor_parent_placement.as_ref() else {
                return Err(EmbodimentError::UnderageExternalEmbodiment {
                    age_years: request.human.age_years,
                    minimum_years: MINIMUM_ADULT_CONSENT_AGE_YEARS,
                });
            };
            if placement.parent_ids.is_empty() || placement.parent_ids.len() > 2 {
                return Err(EmbodimentError::IneligibleOrNonConsentingParent {
                    parent_id: placement.parent_ids.first().cloned().unwrap_or_default(),
                    reason: "minor placement requires 1 or 2 consenting parent_ids".to_string(),
                });
            }
            let mut seen_parents = BTreeSet::new();
            let mut parent_sexes = Vec::with_capacity(placement.parent_ids.len());
            for pid in &placement.parent_ids {
                if !valid_identifier(pid, MAX_IDENTIFIER_LEN) || !seen_parents.insert(pid.as_str())
                {
                    return Err(EmbodimentError::IneligibleOrNonConsentingParent {
                        parent_id: pid.clone(),
                        reason: "parent_ids must be valid and unique".to_string(),
                    });
                }
                let Some(parent) = self.humans.registry.get_human(pid) else {
                    return Err(EmbodimentError::IneligibleOrNonConsentingParent {
                        parent_id: pid.clone(),
                        reason: "parent does not exist".to_string(),
                    });
                };
                if !matches!(parent.profile.status, HumanStatus::Alive) {
                    return Err(EmbodimentError::IneligibleOrNonConsentingParent {
                        parent_id: pid.clone(),
                        reason: "parent is not alive".to_string(),
                    });
                }
                if parent.development.age_years < MINIMUM_ADULT_CONSENT_AGE_YEARS {
                    return Err(EmbodimentError::IneligibleOrNonConsentingParent {
                        parent_id: pid.clone(),
                        reason: format!(
                            "parent age {:.2} is below adult consent age {:.2}",
                            parent.development.age_years, MINIMUM_ADULT_CONSENT_AGE_YEARS
                        ),
                    });
                }
                if parent.development.age_years
                    < request.human.age_years + MINIMUM_PARENT_AGE_GAP_YEARS
                {
                    return Err(EmbodimentError::IneligibleOrNonConsentingParent {
                        parent_id: pid.clone(),
                        reason: format!(
                            "parent age {:.2} must exceed minor age {:.2} by at least {:.1} years",
                            parent.development.age_years,
                            request.human.age_years,
                            MINIMUM_PARENT_AGE_GAP_YEARS
                        ),
                    });
                }
                if self.embodiments.parenting_consents.get(pid) != Some(&true) {
                    return Err(EmbodimentError::IneligibleOrNonConsentingParent {
                        parent_id: pid.clone(),
                        reason: "parent has not recorded explicit parenting consent".to_string(),
                    });
                }
                parent_sexes.push((pid.clone(), *parent.biological_sex()));
            }

            let created = self
                .create_human_with_parent_placement(request.human, &placement.parent_ids[0])
                .map_err(EmbodimentError::Create)?;

            let (father_id, mother_id) = match parent_sexes.as_slice() {
                [(p1, s1), (p2, s2)] => {
                    if matches!(s1, BiologicalSex::Male) && !matches!(s2, BiologicalSex::Male) {
                        (p1.clone(), p2.clone())
                    } else if matches!(s2, BiologicalSex::Male)
                        && !matches!(s1, BiologicalSex::Male)
                    {
                        (p2.clone(), p1.clone())
                    } else {
                        (p1.clone(), p2.clone())
                    }
                }
                [(p1, _)] => (p1.clone(), p1.clone()),
                _ => unreachable!("validated 1..=2 parents"),
            };

            let tick = self.tick;
            if let Some(child) = self.humans.registry.get_human_mut(&created.agent_id) {
                let child_id = child.agent_id().to_string();
                let birth_timestamp = child.profile.core_identity.birth_timestamp.clone();
                if let Some(schema) = child.profile.canonical_schema.as_mut() {
                    schema
                        .reproductive_systems
                        .genetics_system
                        .birth_records
                        .push(mk_core::human::schema::BirthRecordSchema {
                            birth_id: format!("placed_{child_id}_tick{tick}"),
                            genotype_id: format!("genotype_{child_id}"),
                            father_id,
                            mother_id,
                            birth_timestamp,
                            agent_id: child_id,
                            mutations: Vec::new(),
                        });
                }
                child.refresh_phase11_layers();
                child.reproduction =
                    crate::humans::reproduction::ReproductiveSystemSnapshot::from_profile(
                        &child.profile,
                    );
            }

            (created, placement.parent_ids.clone())
        } else {
            if request.minor_parent_placement.is_some() {
                return Err(EmbodimentError::InvalidField(
                    "minor_parent_placement is only valid for entrants under 18.0".to_string(),
                ));
            }
            let created = self
                .create_human(request.human)
                .map_err(EmbodimentError::Create)?;
            (created, Vec::new())
        };
        let inhabitant_id = created.agent_id.clone();

        let binding = EmbodimentBinding {
            account_id: request.account_id.clone(),
            inhabitant_id: inhabitant_id.clone(),
            provider_kind: request.provider_kind.clone(),
            admitted_tick: self.tick,
            state: EmbodimentState::ActiveConnected,
            fallback_policy: request.fallback_policy,
            starter_grant_issued: true,
            pending_intention: None,
            last_executed_tick: None,
            recent_command_ids: VecDeque::new(),
            guardian_parent_ids,
        };
        self.embodiments
            .by_account
            .insert(request.account_id.clone(), binding);
        self.embodiments
            .by_inhabitant
            .insert(inhabitant_id.clone(), request.account_id.clone());

        let event = serde_json::json!({
            "kind": "embodiment_admitted",
            "account_id": request.account_id,
            "provider_kind": request.provider_kind,
            "tick": self.tick,
            "sim_time_s": self.sim_time_s,
        });
        let _ = self.humans.registry.record_event(&inhabitant_id, &event);

        Ok(AdmittedEmbodiment {
            account_id: request.account_id,
            created,
            starter_grant_issued: true,
        })
    }

    pub fn apply_external_lifecycle(
        &mut self,
        cmd: ExternalAccountLifecycleCommand,
    ) -> Result<EmbodimentLifecycleOutcome, EmbodimentError> {
        use ExternalAccountLifecycleCommand as Command;
        let (account_id, action, participant) = match cmd {
            Command::Disconnect { account_id } => (account_id, LifecycleAction::Disconnect, None),
            Command::Reconnect { account_id } => (account_id, LifecycleAction::Reconnect, None),
            Command::Revoke { account_id } => (account_id, LifecycleAction::Revoke, None),
            Command::Participant {
                account_id,
                inhabitant_id,
                admitted_tick,
                command_id,
                action,
            } => (
                account_id,
                action,
                Some((inhabitant_id, admitted_tick, command_id)),
            ),
        };
        if !valid_identifier(&account_id, MAX_IDENTIFIER_LEN) {
            return Err(EmbodimentError::InvalidField(
                "account_id must be 1..=128 ASCII alphanumeric, '-' or '_' characters".to_string(),
            ));
        }

        let binding = self
            .embodiments
            .by_account
            .get_mut(&account_id)
            .ok_or_else(|| EmbodimentError::UnknownAccount(account_id.clone()))?;

        if let Some((actor, tick, id)) = &participant {
            if binding.inhabitant_id != *actor || binding.admitted_tick != *tick {
                return Err(EmbodimentError::InvalidField(
                    "stale participant admission".into(),
                ));
            }
            if !valid_identifier(id, MAX_IDENTIFIER_LEN) {
                return Err(EmbodimentError::InvalidField(
                    "invalid lifecycle command_id".into(),
                ));
            }
            if binding.recent_command_ids.contains(id) {
                return Err(EmbodimentError::DuplicateCommandId {
                    account_id,
                    command_id: id.clone(),
                });
            }
            if matches!(binding.state, EmbodimentState::Revoked { .. }) {
                return Err(EmbodimentError::AccountRevoked(account_id));
            }
        }
        match action {
            LifecycleAction::Disconnect => match binding.state {
                EmbodimentState::ActiveConnected | EmbodimentState::ActiveDisconnected => {
                    binding.state = EmbodimentState::ActiveDisconnected;
                    binding.pending_intention = None;
                }
                EmbodimentState::Revoked { .. } => {
                    return Err(EmbodimentError::AccountRevoked(account_id));
                }
                EmbodimentState::Deceased { .. } | EmbodimentState::Removed { .. } => {
                    return Err(EmbodimentError::InhabitantDeceased(
                        binding.inhabitant_id.clone(),
                    ));
                }
            },
            LifecycleAction::Reconnect => match binding.state {
                EmbodimentState::ActiveConnected | EmbodimentState::ActiveDisconnected => {
                    let alive = self
                        .humans
                        .registry
                        .get_human(&binding.inhabitant_id)
                        .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive));
                    if !alive {
                        return Err(EmbodimentError::InhabitantDeceased(
                            binding.inhabitant_id.clone(),
                        ));
                    }
                    binding.state = EmbodimentState::ActiveConnected;
                }
                EmbodimentState::Revoked { .. } => {
                    return Err(EmbodimentError::AccountRevoked(account_id));
                }
                EmbodimentState::Deceased { .. } | EmbodimentState::Removed { .. } => {
                    return Err(EmbodimentError::InhabitantDeceased(
                        binding.inhabitant_id.clone(),
                    ));
                }
            },
            LifecycleAction::Revoke => match binding.state {
                EmbodimentState::ActiveConnected
                | EmbodimentState::ActiveDisconnected
                | EmbodimentState::Revoked { .. } => {
                    if !matches!(binding.state, EmbodimentState::Revoked { .. }) {
                        binding.state = EmbodimentState::Revoked {
                            revoked_at_tick: self.tick,
                        };
                    }
                    binding.pending_intention = None;
                }
                EmbodimentState::Deceased { .. } | EmbodimentState::Removed { .. } => {
                    return Err(EmbodimentError::InhabitantDeceased(
                        binding.inhabitant_id.clone(),
                    ));
                }
            },
        }

        let outcome = EmbodimentLifecycleOutcome {
            account_id,
            inhabitant_id: binding.inhabitant_id.clone(),
            state: binding.state,
        };
        if let Some((_, _, id)) = participant {
            self.embodiments
                .record_external_command_id(&outcome.account_id, id);
        }
        Ok(outcome)
    }

    pub fn submit_external_intention(
        &mut self,
        cmd: ExternalIntentionCommand,
    ) -> Result<IntentionQueuedOutcome, EmbodimentError> {
        let inhabitant_id = self.embodiments.check_external_command_eligibility(
            &cmd.account_id,
            &cmd.command_id,
            &self.humans,
        )?;
        if !cmd.intensity.is_finite() || !(0.0..=1.0).contains(&cmd.intensity) {
            return Err(EmbodimentError::InvalidField(
                "intensity must be finite and within 0.0..=1.0".to_string(),
            ));
        }

        self.embodiments
            .record_external_command_id(&cmd.account_id, cmd.command_id.clone());
        if let Some(binding) = self.embodiments.by_account.get_mut(&cmd.account_id) {
            binding.pending_intention = Some(QueuedExternalIntention {
                command_id: cmd.command_id.clone(),
                submitted_tick: self.tick,
                intent: cmd.intent,
                intensity: cmd.intensity,
            });
        }

        Ok(IntentionQueuedOutcome {
            account_id: cmd.account_id,
            inhabitant_id,
            command_id: cmd.command_id,
            intent: cmd.intent,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentWorldObservation, GridPosition};
    use mk_core::human::BiologicalSex;

    fn test_observation() -> AgentWorldObservation {
        AgentWorldObservation {
            ambient_temperature_c: 20.0,
            shelter_quality: 0.9,
            ..Default::default()
        }
    }

    #[test]
    fn identifier_validation_accepts_safe_ids_and_rejects_empty_or_special_chars() {
        assert!(valid_identifier("acct-alpha_01", MAX_IDENTIFIER_LEN));
        assert!(!valid_identifier("", MAX_IDENTIFIER_LEN));
        assert!(!valid_identifier("bad id", MAX_IDENTIFIER_LEN));
        assert!(!valid_identifier("bad/id", MAX_IDENTIFIER_LEN));
        assert!(valid_provider_kind("openai.gpt-5"));
        assert!(!valid_provider_kind("bad provider"));
    }

    #[test]
    fn safe_survival_fallback_prioritizes_sleep_thirst_hunger_shelter_then_idle() {
        let policy = DisconnectFallbackPolicy::SafeSurvival;
        let mut human = HumanBeing::new("ext-1".to_string(), BiologicalSex::Female);
        human.set_runtime_position(GridPosition::new(5, 5));
        let mut obs = test_observation();

        human.circadian.asleep = true;
        assert_eq!(policy.decide(&human, &obs).kind, ActionKind::Rest);

        human.circadian.asleep = false;
        human.needs.fatigue = 0.2;
        human.needs.thirst = 0.6;
        assert_eq!(policy.decide(&human, &obs).kind, ActionKind::SeekWater);

        human.needs.thirst = 0.1;
        human.needs.hunger = 0.6;
        assert_eq!(policy.decide(&human, &obs).kind, ActionKind::SeekFood);

        human.needs.hunger = 0.1;
        obs.ambient_temperature_c = 3.0;
        obs.shelter_quality = 0.2;
        assert_eq!(policy.decide(&human, &obs).kind, ActionKind::SeekShelter);

        obs.ambient_temperature_c = 20.0;
        obs.shelter_quality = 0.9;
        assert_eq!(policy.decide(&human, &obs).kind, ActionKind::Idle);
    }
}
