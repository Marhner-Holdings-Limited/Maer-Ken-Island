//! Canonical adult courtship, reciprocal consent, biological conception,
//! native-by-default offspring invariants, and deceased estate settlement
//! (Hybrid Civilisation Gate 5 / SOCL-01..SOCL-05).
//!
//! All `CognitionProvider::Native` and `CognitionProvider::External`
//! inhabitants use the exact same canonical age gate
//! (`MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0`), reciprocal consent state
//! machine, co-location check, and `crate::humans::lifecycle::attempt_conception`
//! pipeline. Reproduction never uses instant-spawn shortcuts and never inherits
//! external credentials or accounts. Deceased estate holds settle strictly to
//! living spouse/offspring heirs (or `Holder::Bank` and the common estate when
//! heirless), never to a returning AI account's new body.

use std::collections::{BTreeMap, BTreeSet};

use mk_core::human::{BiologicalSex, HumanStatus};
use serde::{Deserialize, Serialize};

use super::economy::money::{Cents, Holder, MoneyError};
use super::embodiment::{
    valid_identifier, CognitionProvider, EmbodimentError, MINIMUM_ADULT_CONSENT_AGE_YEARS,
};
use super::life::IslandLife;
use super::materials::Material;
use crate::humans::lifecycle::{attempt_conception, record_sexual_activity};
use crate::humans::HumanSystem;

/// Maximum Manhattan grid distance on the medium island grid for co-located
/// consensual intimacy, matching `crates/mk_engine/src/humans/mod.rs`.
pub const CO_LOCATION_MAX_GRID_DISTANCE: i32 = 1;

const MAX_SOCIAL_ID_LEN: usize = 128;

/// Reciprocal adult consent status for a canonical pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConsentState {
    Pending,
    Mutual,
    Refused,
    Withdrawn,
}

/// Cognition-provider pairing category covered uniformly by Gate 5 rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PairingKind {
    NativeNative,
    NativeExternal,
    ExternalExternal,
}

/// Classify a pairing from the two inhabitants' cognition providers.
pub fn classify_pairing(a: &CognitionProvider, b: &CognitionProvider) -> PairingKind {
    match (a, b) {
        (CognitionProvider::Native, CognitionProvider::Native) => PairingKind::NativeNative,
        (CognitionProvider::External { .. }, CognitionProvider::External { .. }) => {
            PairingKind::ExternalExternal
        }
        _ => PairingKind::NativeExternal,
    }
}

/// Deterministic canonical ordering for an unordered pair of inhabitant ids.
pub fn canonical_pair(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

/// Persisted courtship and reciprocal consent record for one adult pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourtshipRecord {
    pub pair: (String, String),
    pub proposer_id: String,
    pub partner_id: String,
    pub consent: ConsentState,
    pub pairing_kind: PairingKind,
    pub proposed_tick: u64,
    pub updated_tick: u64,
    pub last_actor_id: String,
    pub intimacy_attempts: u64,
    pub conceptions: u64,
}

/// Persisted audit record of a settled `DeceasedEstateHold`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EstateSettlementRecord {
    pub deceased_id: String,
    pub settled_at_tick: u64,
    pub heirs: Vec<String>,
    pub transferred_cents: Cents,
    pub transferred_parcels: Vec<(usize, usize)>,
    pub transferred_materials: BTreeMap<Material, f64>,
    pub reverted_to_common_estate: bool,
}

mod courtship_map_serde {
    use super::CourtshipRecord;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S>(
        map: &BTreeMap<(String, String), CourtshipRecord>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let entries: Vec<&CourtshipRecord> = map.values().collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<BTreeMap<(String, String), CourtshipRecord>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries = Vec::<CourtshipRecord>::deserialize(deserializer)?;
        let mut map = BTreeMap::new();
        for record in entries {
            if map.insert(record.pair.clone(), record).is_some() {
                return Err(serde::de::Error::custom(
                    "duplicate courtship pair in snapshot",
                ));
            }
        }
        Ok(map)
    }
}

/// Authoritative canonical courtship, consent, and estate settlement state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SocialLifecycleState {
    #[serde(with = "courtship_map_serde")]
    pub courtships: BTreeMap<(String, String), CourtshipRecord>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settled_estates: BTreeMap<String, EstateSettlementRecord>,
}

impl SocialLifecycleState {
    /// Returns `true` when no Gate 5 state has been recorded, leaving
    /// native-only `WEEK_DIGEST` hashes unchanged.
    pub fn is_empty(&self) -> bool {
        self.courtships.is_empty() && self.settled_estates.is_empty()
    }

    /// Look up the courtship record between two inhabitants in either order.
    pub fn courtship_between(&self, a: &str, b: &str) -> Option<&CourtshipRecord> {
        let key = canonical_pair(a, b);
        self.courtships.get(&key)
    }

    /// Fail-closed snapshot validation against `humans.registry`.
    ///
    /// Rejects non-canonical pair keys, missing inhabitants, self-pairings,
    /// underage (`< 18.0`) consent records, invalid tick ordering, impossible
    /// conception counts, and malformed estate settlement records.
    pub fn validate_against_humans(
        &self,
        humans: &HumanSystem,
    ) -> Result<(), SocialLifecycleError> {
        for (pair, record) in &self.courtships {
            if pair.0.is_empty() || pair.1.is_empty() || pair.0 >= pair.1 {
                return Err(SocialLifecycleError::CorruptSnapshot(format!(
                    "non-canonical courtship key ({}, {})",
                    pair.0, pair.1
                )));
            }
            if &record.pair != pair {
                return Err(SocialLifecycleError::CorruptSnapshot(format!(
                    "courtship record pair {:?} disagrees with key {:?}",
                    record.pair, pair
                )));
            }
            if record.proposer_id == record.partner_id
                || canonical_pair(&record.proposer_id, &record.partner_id) != *pair
            {
                return Err(SocialLifecycleError::CorruptSnapshot(format!(
                    "corrupted courtship participants ({}, {})",
                    record.proposer_id, record.partner_id
                )));
            }
            if record.last_actor_id != record.proposer_id
                && record.last_actor_id != record.partner_id
            {
                return Err(SocialLifecycleError::CorruptSnapshot(format!(
                    "invalid courtship last_actor_id '{}' for pair {:?}",
                    record.last_actor_id, pair
                )));
            }
            if record.updated_tick < record.proposed_tick {
                return Err(SocialLifecycleError::CorruptSnapshot(format!(
                    "courtship updated_tick {} precedes proposed_tick {}",
                    record.updated_tick, record.proposed_tick
                )));
            }
            if record.conceptions > record.intimacy_attempts {
                return Err(SocialLifecycleError::CorruptSnapshot(format!(
                    "courtship conceptions {} exceeds intimacy_attempts {}",
                    record.conceptions, record.intimacy_attempts
                )));
            }

            for participant_id in [&record.proposer_id, &record.partner_id] {
                let Some(human) = humans.registry.get_human(participant_id) else {
                    return Err(SocialLifecycleError::CorruptSnapshot(format!(
                        "courtship participant '{participant_id}' missing from human registry"
                    )));
                };
                if !human.development.age_years.is_finite()
                    || human.development.age_years < MINIMUM_ADULT_CONSENT_AGE_YEARS
                {
                    return Err(SocialLifecycleError::CorruptSnapshot(format!(
                        "underage courtship participant '{participant_id}' (age {:.2} < {:.2})",
                        human.development.age_years, MINIMUM_ADULT_CONSENT_AGE_YEARS
                    )));
                }
            }
        }

        for (deceased_id, settlement) in &self.settled_estates {
            if &settlement.deceased_id != deceased_id {
                return Err(SocialLifecycleError::CorruptSnapshot(format!(
                    "estate settlement key '{deceased_id}' disagrees with record '{}'",
                    settlement.deceased_id
                )));
            }
            let Some(deceased) = humans.registry.get_human(deceased_id) else {
                return Err(SocialLifecycleError::CorruptSnapshot(format!(
                    "settled estate deceased '{deceased_id}' missing from human registry"
                )));
            };
            if !matches!(deceased.profile.status, HumanStatus::Dead) {
                return Err(SocialLifecycleError::CorruptSnapshot(format!(
                    "settled estate '{deceased_id}' is not deceased"
                )));
            }
            let mut seen_heirs = BTreeSet::new();
            for heir_id in &settlement.heirs {
                if heir_id == deceased_id || !seen_heirs.insert(heir_id.as_str()) {
                    return Err(SocialLifecycleError::CorruptSnapshot(format!(
                        "invalid heir '{heir_id}' in estate settlement for '{deceased_id}'"
                    )));
                }
                if humans.registry.get_human(heir_id).is_none() {
                    return Err(SocialLifecycleError::CorruptSnapshot(format!(
                        "estate heir '{heir_id}' missing from human registry"
                    )));
                }
            }
        }

        Ok(())
    }
}

/// Canonical adult social, courtship, consent, and intimacy commands shared
/// uniformly across `native–native`, `native–external`, and `external–external`
/// pairings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SocialLifecycleCommand {
    ProposeCourtship {
        proposer_id: String,
        partner_id: String,
    },
    RespondConsent {
        responder_id: String,
        partner_id: String,
        accept: bool,
    },
    WithdrawConsent {
        actor_id: String,
        partner_id: String,
    },
    AttemptConsensualIntimacy {
        initiator_id: String,
        partner_id: String,
    },
}

impl SocialLifecycleCommand {
    pub fn actor_id(&self) -> &str {
        match self {
            Self::ProposeCourtship { proposer_id, .. } => proposer_id,
            Self::RespondConsent { responder_id, .. } => responder_id,
            Self::WithdrawConsent { actor_id, .. } => actor_id,
            Self::AttemptConsensualIntimacy { initiator_id, .. } => initiator_id,
        }
    }

    pub fn partner_id(&self) -> &str {
        match self {
            Self::ProposeCourtship { partner_id, .. }
            | Self::RespondConsent { partner_id, .. }
            | Self::WithdrawConsent { partner_id, .. }
            | Self::AttemptConsensualIntimacy { partner_id, .. } => partner_id,
        }
    }
}

/// Social lifecycle command dispatched for an autonomous native inhabitant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeSocialLifecycleCommand {
    pub action: SocialLifecycleCommand,
}

/// Social lifecycle command dispatched for an authenticated external embodiment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalSocialLifecycleCommand {
    pub account_id: String,
    pub command_id: String,
    pub action: SocialLifecycleCommand,
}

/// Result of applying a [`SocialLifecycleCommand`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocialLifecycleOutcome {
    pub pair: (String, String),
    pub consent: ConsentState,
    pub pairing_kind: PairingKind,
    pub intimacy_performed: bool,
    pub conceived: bool,
}

/// Result of settling a [`super::society::DeceasedEstateHold`].
#[derive(Debug, Clone, PartialEq)]
pub struct EstateSettlementOutcome {
    pub deceased_id: String,
    pub heirs: Vec<String>,
    pub transferred_cents: Cents,
    pub transferred_parcels: Vec<(usize, usize)>,
    pub transferred_materials: BTreeMap<Material, f64>,
    pub reverted_to_common_estate: bool,
}

/// Errors returned by Gate 5 social lifecycle, offspring invariant, and estate
/// settlement operations.
#[derive(Debug)]
pub enum SocialLifecycleError {
    Embodiment(EmbodimentError),
    Money(MoneyError),
    NotNativeInhabitant(String),
    ActorAccountMismatch {
        account_id: String,
        bound_inhabitant_id: String,
        claimed_actor_id: String,
    },
    InvalidIdentifier(String),
    SelfPairingForbidden,
    UnknownInhabitant(String),
    InhabitantDeceased(String),
    InhabitantNotDeceased(String),
    UnderageParticipant {
        inhabitant_id: String,
        age_years: f64,
        minimum_years: f64,
    },
    CourtshipNotFound {
        a: String,
        b: String,
    },
    CourtshipAlreadyPending {
        a: String,
        b: String,
    },
    AlreadyMutuallyPaired {
        a: String,
        b: String,
    },
    UnauthorizedResponder {
        responder_id: String,
        expected_partner_id: String,
    },
    UnauthorizedParticipant {
        actor_id: String,
        pair: (String, String),
    },
    InvalidConsentTransition {
        current: ConsentState,
        action: &'static str,
    },
    ConsentRequired {
        state: Option<ConsentState>,
    },
    NotCoLocated {
        a: String,
        b: String,
        distance: i32,
        max_distance: i32,
    },
    NoDeceasedEstateHold(String),
    EstateAlreadySettled(String),
    EconomyNotOpened,
    ConservationViolation(String),
    OffspringInvariantViolation(String),
    CorruptSnapshot(String),
}

impl std::fmt::Display for SocialLifecycleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Embodiment(e) => write!(f, "{e}"),
            Self::Money(e) => write!(f, "{e}"),
            Self::NotNativeInhabitant(id) => {
                write!(f, "inhabitant '{id}' is externally controlled, not native")
            }
            Self::ActorAccountMismatch {
                account_id,
                bound_inhabitant_id,
                claimed_actor_id,
            } => write!(
                f,
                "external account '{account_id}' controls '{bound_inhabitant_id}', cannot act as '{claimed_actor_id}'"
            ),
            Self::InvalidIdentifier(why) => write!(f, "invalid social identifier: {why}"),
            Self::SelfPairingForbidden => write!(f, "cannot pair an inhabitant with themselves"),
            Self::UnknownInhabitant(id) => write!(f, "unknown inhabitant '{id}'"),
            Self::InhabitantDeceased(id) => write!(f, "inhabitant '{id}' is deceased"),
            Self::InhabitantNotDeceased(id) => write!(f, "inhabitant '{id}' is still alive"),
            Self::UnderageParticipant {
                inhabitant_id,
                age_years,
                minimum_years,
            } => write!(
                f,
                "inhabitant '{inhabitant_id}' (age {age_years:.2}) is below adult consent age {minimum_years:.2}"
            ),
            Self::CourtshipNotFound { a, b } => {
                write!(f, "no courtship record exists between '{a}' and '{b}'")
            }
            Self::CourtshipAlreadyPending { a, b } => {
                write!(f, "courtship between '{a}' and '{b}' is already pending")
            }
            Self::AlreadyMutuallyPaired { a, b } => {
                write!(f, "'{a}' and '{b}' already hold mutual consent")
            }
            Self::UnauthorizedResponder {
                responder_id,
                expected_partner_id,
            } => write!(
                f,
                "'{responder_id}' cannot respond to courtship addressed to '{expected_partner_id}'"
            ),
            Self::UnauthorizedParticipant { actor_id, pair } => write!(
                f,
                "'{actor_id}' is not a participant of pair ({}, {})",
                pair.0, pair.1
            ),
            Self::InvalidConsentTransition { current, action } => {
                write!(f, "cannot apply {action} while consent state is {current:?}")
            }
            Self::ConsentRequired { state } => write!(
                f,
                "mutual adult consent required for intimacy (current state: {state:?})"
            ),
            Self::NotCoLocated {
                a,
                b,
                distance,
                max_distance,
            } => write!(
                f,
                "'{a}' and '{b}' are {distance} cells apart (max {max_distance} for intimacy)"
            ),
            Self::NoDeceasedEstateHold(id) => {
                write!(f, "no frozen deceased estate hold exists for '{id}'")
            }
            Self::EstateAlreadySettled(id) => {
                write!(f, "deceased estate for '{id}' has already been settled")
            }
            Self::EconomyNotOpened => write!(f, "island economy has not been opened"),
            Self::ConservationViolation(why) => {
                write!(f, "estate settlement conservation violation: {why}")
            }
            Self::OffspringInvariantViolation(why) => {
                write!(f, "natural offspring invariant violated: {why}")
            }
            Self::CorruptSnapshot(why) => write!(f, "corrupt social lifecycle snapshot: {why}"),
        }
    }
}

impl std::error::Error for SocialLifecycleError {}

impl From<EmbodimentError> for SocialLifecycleError {
    fn from(e: EmbodimentError) -> Self {
        Self::Embodiment(e)
    }
}

impl From<MoneyError> for SocialLifecycleError {
    fn from(e: MoneyError) -> Self {
        Self::Money(e)
    }
}

impl IslandLife {
    /// Submit a social lifecycle command on behalf of an autonomous native inhabitant.
    pub fn submit_native_social_lifecycle(
        &mut self,
        cmd: NativeSocialLifecycleCommand,
    ) -> Result<SocialLifecycleOutcome, SocialLifecycleError> {
        let actor_id = cmd.action.actor_id().to_string();
        if !matches!(
            self.cognition_provider(&actor_id),
            CognitionProvider::Native
        ) {
            return Err(SocialLifecycleError::NotNativeInhabitant(actor_id));
        }
        self.apply_social_lifecycle(cmd.action)
    }

    /// Submit a social lifecycle command on behalf of an authenticated external embodiment.
    pub fn submit_external_social_lifecycle(
        &mut self,
        cmd: ExternalSocialLifecycleCommand,
    ) -> Result<SocialLifecycleOutcome, SocialLifecycleError> {
        let inhabitant_id = self.embodiments.check_external_command_eligibility(
            &cmd.account_id,
            &cmd.command_id,
            &self.humans,
        )?;
        let claimed = cmd.action.actor_id();
        if claimed != inhabitant_id {
            return Err(SocialLifecycleError::ActorAccountMismatch {
                account_id: cmd.account_id,
                bound_inhabitant_id: inhabitant_id,
                claimed_actor_id: claimed.to_string(),
            });
        }
        let outcome = self.apply_social_lifecycle(cmd.action)?;
        self.embodiments
            .record_external_command_id(&cmd.account_id, cmd.command_id);
        Ok(outcome)
    }

    /// Apply a canonical adult courtship, consent, or consensual intimacy
    /// command across any pairing (`native–native`, `native–external`, or
    /// `external–external`) using the single canonical rule set.
    pub fn apply_social_lifecycle(
        &mut self,
        cmd: SocialLifecycleCommand,
    ) -> Result<SocialLifecycleOutcome, SocialLifecycleError> {
        let actor_id = cmd.actor_id().to_string();
        let partner_id = cmd.partner_id().to_string();
        self.require_living_adult(&actor_id)?;
        self.require_living_adult(&partner_id)?;
        if actor_id == partner_id {
            return Err(SocialLifecycleError::SelfPairingForbidden);
        }

        let pair = canonical_pair(&actor_id, &partner_id);
        let pairing_kind = classify_pairing(
            &self.cognition_provider(&actor_id),
            &self.cognition_provider(&partner_id),
        );
        let tick = self.tick;

        match cmd {
            SocialLifecycleCommand::ProposeCourtship {
                proposer_id,
                partner_id,
            } => {
                if let Some(existing) = self.social_lifecycle.courtships.get(&pair) {
                    match existing.consent {
                        ConsentState::Pending => {
                            return Err(SocialLifecycleError::CourtshipAlreadyPending {
                                a: pair.0,
                                b: pair.1,
                            });
                        }
                        ConsentState::Mutual => {
                            return Err(SocialLifecycleError::AlreadyMutuallyPaired {
                                a: pair.0,
                                b: pair.1,
                            });
                        }
                        ConsentState::Refused | ConsentState::Withdrawn => {}
                    }
                }
                let prev_attempts = self
                    .social_lifecycle
                    .courtships
                    .get(&pair)
                    .map_or(0, |r| r.intimacy_attempts);
                let prev_conceptions = self
                    .social_lifecycle
                    .courtships
                    .get(&pair)
                    .map_or(0, |r| r.conceptions);
                let record = CourtshipRecord {
                    pair: pair.clone(),
                    proposer_id: proposer_id.clone(),
                    partner_id,
                    consent: ConsentState::Pending,
                    pairing_kind,
                    proposed_tick: tick,
                    updated_tick: tick,
                    last_actor_id: proposer_id,
                    intimacy_attempts: prev_attempts,
                    conceptions: prev_conceptions,
                };
                self.social_lifecycle
                    .courtships
                    .insert(pair.clone(), record);
                Ok(SocialLifecycleOutcome {
                    pair,
                    consent: ConsentState::Pending,
                    pairing_kind,
                    intimacy_performed: false,
                    conceived: false,
                })
            }
            SocialLifecycleCommand::RespondConsent {
                responder_id,
                partner_id: _,
                accept,
            } => {
                let record = self
                    .social_lifecycle
                    .courtships
                    .get_mut(&pair)
                    .ok_or_else(|| SocialLifecycleError::CourtshipNotFound {
                        a: pair.0.clone(),
                        b: pair.1.clone(),
                    })?;
                if record.consent != ConsentState::Pending {
                    return Err(SocialLifecycleError::InvalidConsentTransition {
                        current: record.consent,
                        action: "RespondConsent",
                    });
                }
                if responder_id != record.partner_id {
                    return Err(SocialLifecycleError::UnauthorizedResponder {
                        responder_id,
                        expected_partner_id: record.partner_id.clone(),
                    });
                }
                let next = if accept {
                    ConsentState::Mutual
                } else {
                    ConsentState::Refused
                };
                record.consent = next;
                record.updated_tick = tick;
                record.last_actor_id = responder_id;
                let a = record.proposer_id.clone();
                let b = record.partner_id.clone();

                if accept {
                    if let Some(ha) = self.humans.registry.get_human_mut(&a) {
                        ha.pair_bond = Some(b.clone());
                    }
                    if let Some(hb) = self.humans.registry.get_human_mut(&b) {
                        hb.pair_bond = Some(a);
                    }
                }

                Ok(SocialLifecycleOutcome {
                    pair,
                    consent: next,
                    pairing_kind,
                    intimacy_performed: false,
                    conceived: false,
                })
            }
            SocialLifecycleCommand::WithdrawConsent {
                actor_id,
                partner_id: _,
            } => {
                let record = self
                    .social_lifecycle
                    .courtships
                    .get_mut(&pair)
                    .ok_or_else(|| SocialLifecycleError::CourtshipNotFound {
                        a: pair.0.clone(),
                        b: pair.1.clone(),
                    })?;
                if actor_id != record.proposer_id && actor_id != record.partner_id {
                    return Err(SocialLifecycleError::UnauthorizedParticipant { actor_id, pair });
                }
                if !matches!(record.consent, ConsentState::Pending | ConsentState::Mutual) {
                    return Err(SocialLifecycleError::InvalidConsentTransition {
                        current: record.consent,
                        action: "WithdrawConsent",
                    });
                }
                record.consent = ConsentState::Withdrawn;
                record.updated_tick = tick;
                record.last_actor_id = actor_id;
                let a = record.proposer_id.clone();
                let b = record.partner_id.clone();

                if let Some(ha) = self.humans.registry.get_human_mut(&a) {
                    if ha.pair_bond.as_deref() == Some(b.as_str()) {
                        ha.pair_bond = None;
                    }
                }
                if let Some(hb) = self.humans.registry.get_human_mut(&b) {
                    if hb.pair_bond.as_deref() == Some(a.as_str()) {
                        hb.pair_bond = None;
                    }
                }

                Ok(SocialLifecycleOutcome {
                    pair,
                    consent: ConsentState::Withdrawn,
                    pairing_kind,
                    intimacy_performed: false,
                    conceived: false,
                })
            }
            SocialLifecycleCommand::AttemptConsensualIntimacy {
                initiator_id,
                partner_id,
            } => {
                let consent = self
                    .social_lifecycle
                    .courtships
                    .get(&pair)
                    .map(|r| r.consent);
                if consent != Some(ConsentState::Mutual) {
                    return Err(SocialLifecycleError::ConsentRequired { state: consent });
                }

                let idx_a = self
                    .humans
                    .registry
                    .get_all_humans()
                    .iter()
                    .position(|h| h.agent_id() == initiator_id)
                    .ok_or_else(|| SocialLifecycleError::UnknownInhabitant(initiator_id.clone()))?;
                let idx_b = self
                    .humans
                    .registry
                    .get_all_humans()
                    .iter()
                    .position(|h| h.agent_id() == partner_id)
                    .ok_or_else(|| SocialLifecycleError::UnknownInhabitant(partner_id.clone()))?;

                let distance = {
                    let all = self.humans.registry.get_all_humans();
                    let a = &all[idx_a];
                    let b = &all[idx_b];
                    (a.position.row - b.position.row).abs()
                        + (a.position.col - b.position.col).abs()
                };
                if distance > CO_LOCATION_MAX_GRID_DISTANCE {
                    return Err(SocialLifecycleError::NotCoLocated {
                        a: initiator_id,
                        b: partner_id,
                        distance,
                        max_distance: CO_LOCATION_MAX_GRID_DISTANCE,
                    });
                }

                let dt_years = self.scenario.cadences.human_seconds as f64 / (365.25 * 86_400.0);
                let conception = {
                    let humans = self.humans.registry.get_all_humans_mut();
                    let (initiator, partner) = if idx_a < idx_b {
                        let (left, right) = humans.split_at_mut(idx_b);
                        (&mut left[idx_a], &mut right[0])
                    } else {
                        let (left, right) = humans.split_at_mut(idx_a);
                        (&mut right[0], &mut left[idx_b])
                    };

                    initiator.pair_bond = Some(partner.agent_id().to_string());
                    partner.pair_bond = Some(initiator.agent_id().to_string());
                    for person in [&mut *initiator, &mut *partner] {
                        person.reproduction.satisfaction = 1.0;
                        person.reproduction.frustration =
                            (person.reproduction.frustration - 0.3).clamp(0.0, 1.0);
                        person.reproduction.bonding_average =
                            (person.reproduction.bonding_average + 0.1).clamp(0.0, 1.0);
                        person.reproduction.sexual_activity_count += 1;
                        person.social_systems.apply_social_shock(0.1);
                    }
                    initiator.last_action_success = true;

                    match (*initiator.biological_sex(), *partner.biological_sex()) {
                        (BiologicalSex::Female, BiologicalSex::Male) => Some(attempt_conception(
                            initiator, partner, dt_years, &self.rng, tick,
                        )),
                        (BiologicalSex::Male, BiologicalSex::Female) => Some(attempt_conception(
                            partner, initiator, dt_years, &self.rng, tick,
                        )),
                        _ => None,
                    }
                };

                record_sexual_activity(
                    &mut self.humans.registry,
                    &initiator_id,
                    &partner_id,
                    tick,
                    conception,
                );
                record_sexual_activity(
                    &mut self.humans.registry,
                    &partner_id,
                    &initiator_id,
                    tick,
                    conception,
                );

                let conceived = conception == Some(true);
                if let Some(record) = self.social_lifecycle.courtships.get_mut(&pair) {
                    record.intimacy_attempts += 1;
                    if conceived {
                        record.conceptions += 1;
                    }
                    record.updated_tick = tick;
                    record.last_actor_id = initiator_id;
                }

                Ok(SocialLifecycleOutcome {
                    pair,
                    consent: ConsentState::Mutual,
                    pairing_kind,
                    intimacy_performed: true,
                    conceived,
                })
            }
        }
    }

    /// Assert that a naturally born offspring defaults to
    /// `CognitionProvider::Native`, has zero external account/credential
    /// bindings, and carries persistent `BirthRecordSchema` parentage.
    pub fn verify_native_offspring_invariant(
        &self,
        child_id: &str,
    ) -> Result<(String, String), SocialLifecycleError> {
        let Some(child) = self.humans.registry.get_human(child_id) else {
            return Err(SocialLifecycleError::OffspringInvariantViolation(format!(
                "offspring '{child_id}' does not exist in human registry"
            )));
        };
        if !matches!(self.cognition_provider(child_id), CognitionProvider::Native)
            || self.embodiments.binding_by_inhabitant(child_id).is_some()
        {
            return Err(SocialLifecycleError::OffspringInvariantViolation(format!(
                "naturally born offspring '{child_id}' must default to CognitionProvider::Native with zero external accounts"
            )));
        }
        let Some((father_id, mother_id)) = child.parent_agent_ids() else {
            return Err(SocialLifecycleError::OffspringInvariantViolation(format!(
                "offspring '{child_id}' is missing persistent BirthRecordSchema parentage"
            )));
        };
        let has_conception_record = child.profile.canonical_schema().is_some_and(|s| {
            !s.reproductive_systems
                .genetics_system
                .conception_history
                .is_empty()
        });
        if !has_conception_record {
            return Err(SocialLifecycleError::OffspringInvariantViolation(format!(
                "naturally born offspring '{child_id}' is missing canonical conception_history"
            )));
        }
        Ok((father_id, mother_id))
    }

    /// Audit all naturally delivered offspring (`birth_` records) on the island
    /// to ensure every one remains `CognitionProvider::Native` by default with
    /// zero inherited external accounts.
    pub fn audit_natural_offspring_native_defaults(&self) -> Result<(), SocialLifecycleError> {
        for human in self.humans.registry.iter() {
            let naturally_born = human.profile.canonical_schema().is_some_and(|schema| {
                schema
                    .reproductive_systems
                    .genetics_system
                    .birth_records
                    .iter()
                    .any(|rec| {
                        rec.agent_id == human.agent_id() && rec.birth_id.starts_with("birth_")
                    })
            });
            if naturally_born {
                self.verify_native_offspring_invariant(human.agent_id())?;
            }
        }
        Ok(())
    }

    /// Settle a frozen [`super::society::DeceasedEstateHold`] (SOCL-05) to
    /// living spouse and offspring heirs, or to `Holder::Bank` and the common
    /// estate if heirless. Explicitly refuses and prevents transferring assets
    /// to a returning external AI account's new body.
    pub fn settle_deceased_estate(
        &mut self,
        deceased_id: &str,
    ) -> Result<EstateSettlementOutcome, SocialLifecycleError> {
        if !valid_identifier(deceased_id, MAX_SOCIAL_ID_LEN) {
            return Err(SocialLifecycleError::InvalidIdentifier(format!(
                "invalid deceased_id '{deceased_id}'"
            )));
        }
        if self
            .social_lifecycle
            .settled_estates
            .contains_key(deceased_id)
        {
            return Err(SocialLifecycleError::EstateAlreadySettled(
                deceased_id.to_string(),
            ));
        }
        let deceased = self
            .humans
            .registry
            .get_human(deceased_id)
            .ok_or_else(|| SocialLifecycleError::UnknownInhabitant(deceased_id.to_string()))?;
        if !matches!(deceased.profile.status, HumanStatus::Dead) {
            return Err(SocialLifecycleError::InhabitantNotDeceased(
                deceased_id.to_string(),
            ));
        }

        let hold = self
            .society
            .estates
            .get(deceased_id)
            .cloned()
            .ok_or_else(|| SocialLifecycleError::NoDeceasedEstateHold(deceased_id.to_string()))?;

        // Belt-and-suspenders guard: if the deceased inhabitant had an external
        // account binding, no body bound to that account can ever inherit.
        let deceased_account_id = self
            .embodiments
            .binding_by_inhabitant(deceased_id)
            .map(|b| b.account_id.clone());

        let mut spouses = BTreeSet::new();
        for record in self.social_lifecycle.courtships.values() {
            if record.consent != ConsentState::Mutual {
                continue;
            }
            let candidate = if record.proposer_id == deceased_id {
                Some(&record.partner_id)
            } else if record.partner_id == deceased_id {
                Some(&record.proposer_id)
            } else {
                None
            };
            if let Some(partner_id) = candidate {
                if self.is_eligible_living_heir(
                    partner_id,
                    deceased_id,
                    deceased_account_id.as_deref(),
                ) {
                    spouses.insert(partner_id.clone());
                }
            }
        }
        if let Some(partner_id) = deceased.pair_bond.as_deref() {
            if self.is_eligible_living_heir(partner_id, deceased_id, deceased_account_id.as_deref())
            {
                spouses.insert(partner_id.to_string());
            }
        }

        let mut offspring = BTreeSet::new();
        for human in self.humans.registry.iter() {
            let child_id = human.agent_id();
            if !self.is_eligible_living_heir(child_id, deceased_id, deceased_account_id.as_deref())
            {
                continue;
            }
            if let Some((father_id, mother_id)) = human.parent_agent_ids() {
                if father_id == deceased_id || mother_id == deceased_id {
                    offspring.insert(child_id.to_string());
                }
            }
        }

        // Deterministic heir order: living spouse(s) first, then living offspring.
        let mut heirs = Vec::with_capacity(spouses.len() + offspring.len());
        let mut seen = BTreeSet::new();
        for id in spouses.into_iter().chain(offspring) {
            if seen.insert(id.clone()) {
                heirs.push(id);
            }
        }

        let now_s = self.sim_time_s;
        let tick = self.tick;
        let memo = format!("estate settlement for {deceased_id}");

        if hold.frozen_balance_cents < 0 {
            return Err(SocialLifecycleError::ConservationViolation(format!(
                "negative frozen balance {} for '{deceased_id}'",
                hold.frozen_balance_cents
            )));
        }

        if hold.frozen_balance_cents > 0 {
            let economy = self
                .money
                .as_mut()
                .ok_or(SocialLifecycleError::EconomyNotOpened)?;
            let actual_balance = economy
                .ledger
                .balance(&Holder::Person(deceased_id.to_string()));
            if actual_balance < hold.frozen_balance_cents {
                return Err(SocialLifecycleError::ConservationViolation(format!(
                    "deceased '{deceased_id}' ledger balance {actual_balance} < frozen {}",
                    hold.frozen_balance_cents
                )));
            }
            if heirs.is_empty() {
                economy.ledger.transfer(
                    now_s,
                    &Holder::Person(deceased_id.to_string()),
                    &Holder::Bank,
                    hold.frozen_balance_cents,
                    &memo,
                )?;
            } else {
                let n = heirs.len() as i64;
                let base = hold.frozen_balance_cents / n;
                let rem = hold.frozen_balance_cents % n;
                for (idx, heir_id) in heirs.iter().enumerate() {
                    let share = base + if (idx as i64) < rem { 1 } else { 0 };
                    if share > 0 {
                        economy.ledger.transfer(
                            now_s,
                            &Holder::Person(deceased_id.to_string()),
                            &Holder::Person(heir_id.clone()),
                            share,
                            &memo,
                        )?;
                    }
                }
            }
        }

        if heirs.is_empty() {
            for cell in &hold.frozen_parcels {
                if self
                    .society
                    .parcels
                    .get(cell)
                    .is_some_and(|p| p.owner_id == deceased_id)
                {
                    self.society.parcels.remove(cell);
                }
            }
        } else {
            for (idx, cell) in hold.frozen_parcels.iter().enumerate() {
                let heir_id = &heirs[idx % heirs.len()];
                if let Some(parcel) = self.society.parcels.get_mut(cell) {
                    if parcel.owner_id == deceased_id {
                        parcel.owner_id = heir_id.clone();
                    }
                }
            }
        }

        for (material, kg) in &hold.frozen_materials {
            if !kg.is_finite() || *kg < 0.0 {
                return Err(SocialLifecycleError::ConservationViolation(format!(
                    "invalid frozen material {material:?} amount {kg} for '{deceased_id}'"
                )));
            }
            if *kg == 0.0 {
                continue;
            }
            self.society
                .debit_holding(deceased_id, *material, *kg)
                .map_err(|e| SocialLifecycleError::ConservationViolation(e.to_string()))?;
            if !heirs.is_empty() {
                let mut remaining = *kg;
                let count = heirs.len();
                for (idx, heir_id) in heirs.iter().enumerate() {
                    let share = if idx + 1 == count {
                        remaining.max(0.0)
                    } else {
                        (*kg / count as f64).min(remaining)
                    };
                    remaining = (remaining - share).max(0.0);
                    self.society.credit_holding(heir_id, *material, share);
                }
            }
        }

        if let Some(economy) = self.money.as_mut() {
            economy.pass_shares_on(deceased_id, &heirs);
        }

        self.society.estates.remove(deceased_id);
        let reverted_to_common_estate = heirs.is_empty();
        let record = EstateSettlementRecord {
            deceased_id: deceased_id.to_string(),
            settled_at_tick: tick,
            heirs: heirs.clone(),
            transferred_cents: hold.frozen_balance_cents,
            transferred_parcels: hold.frozen_parcels.clone(),
            transferred_materials: hold.frozen_materials.clone(),
            reverted_to_common_estate,
        };
        self.social_lifecycle
            .settled_estates
            .insert(deceased_id.to_string(), record);

        Ok(EstateSettlementOutcome {
            deceased_id: deceased_id.to_string(),
            heirs,
            transferred_cents: hold.frozen_balance_cents,
            transferred_parcels: hold.frozen_parcels,
            transferred_materials: hold.frozen_materials,
            reverted_to_common_estate,
        })
    }

    fn is_eligible_living_heir(
        &self,
        candidate_id: &str,
        deceased_id: &str,
        deceased_account_id: Option<&str>,
    ) -> bool {
        if candidate_id == deceased_id {
            return false;
        }
        if let Some(acct_id) = deceased_account_id {
            if self
                .embodiments
                .binding_by_inhabitant(candidate_id)
                .is_some_and(|b| b.account_id == acct_id)
            {
                return false;
            }
        }
        self.humans
            .registry
            .get_human(candidate_id)
            .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive))
    }

    fn require_living_adult(&self, id: &str) -> Result<(), SocialLifecycleError> {
        let human = self
            .humans
            .registry
            .get_human(id)
            .ok_or_else(|| SocialLifecycleError::UnknownInhabitant(id.to_string()))?;
        if !matches!(human.profile.status, HumanStatus::Alive) {
            return Err(SocialLifecycleError::InhabitantDeceased(id.to_string()));
        }
        let age_years = human.development.age_years;
        if !age_years.is_finite() || age_years < MINIMUM_ADULT_CONSENT_AGE_YEARS {
            return Err(SocialLifecycleError::UnderageParticipant {
                inhabitant_id: id.to_string(),
                age_years,
                minimum_years: MINIMUM_ADULT_CONSENT_AGE_YEARS,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional::embodiment::{DisconnectFallbackPolicy, EmbodimentState};

    #[test]
    fn canonical_pair_and_pairing_classification_are_order_independent() {
        assert_eq!(
            canonical_pair("Gem-K", "Gem-D"),
            ("Gem-D".to_string(), "Gem-K".to_string())
        );
        assert_eq!(
            canonical_pair("Gem-D", "Gem-K"),
            ("Gem-D".to_string(), "Gem-K".to_string())
        );

        let native = CognitionProvider::Native;
        let external = CognitionProvider::External {
            account_id: "acct-1".to_string(),
            state: EmbodimentState::ActiveConnected,
            fallback: DisconnectFallbackPolicy::SafeSurvival,
        };
        assert_eq!(
            classify_pairing(&native, &native),
            PairingKind::NativeNative
        );
        assert_eq!(
            classify_pairing(&native, &external),
            PairingKind::NativeExternal
        );
        assert_eq!(
            classify_pairing(&external, &native),
            PairingKind::NativeExternal
        );
        assert_eq!(
            classify_pairing(&external, &external),
            PairingKind::ExternalExternal
        );
    }

    #[test]
    fn empty_social_lifecycle_state_serializes_and_reports_empty() {
        let state = SocialLifecycleState::default();
        assert!(state.is_empty());
        let json = serde_json::to_value(&state).expect("serializes");
        let roundtrip: SocialLifecycleState = serde_json::from_value(json).expect("deserializes");
        assert!(roundtrip.is_empty());
    }
}
