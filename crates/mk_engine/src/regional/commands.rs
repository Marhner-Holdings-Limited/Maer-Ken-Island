//! Phase 4 Task 4: the only ways in from outside.
//!
//! Everything that reaches a running island from outside it is one of
//! these. That is the point: if the world can only be changed through a
//! named, recordable command, then recording the commands is enough to
//! reproduce the run — which is what [`super::replay`] does.
//!
//! A command is applied by the thread that owns the island, between steps,
//! never by whoever asked for it.

use serde::{Deserialize, Serialize};

use super::create_human::{CreateHumanError, IslandCreateHuman};
use super::embodiment::{
    AdmitExternalAccountRequest, AdmittedEmbodiment, EmbodimentError, EmbodimentLifecycleOutcome,
    ExternalAccountLifecycleCommand, ExternalIntentionCommand, IntentionQueuedOutcome,
    ParentingConsentCommand, ParentingConsentOutcome,
};
use super::interventions::{IslandApplied, IslandInterventionError};

/// Something asked of the island from outside.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IslandCommand {
    /// Put a new person into the world.
    CreateHuman(Box<IslandCreateHuman>),
    /// An operator intervention, in upstream's own vocabulary.
    ///
    /// Boxed because an `InterventionAction` is much the largest variant
    /// and every command would otherwise carry its size.
    ///
    /// The action is upstream's type rather than an island translation of
    /// it, so a log records what was actually asked for. Which of them the
    /// island can honour is
    /// [`regional::interventions::refusal`](super::interventions::refusal)'s
    /// business, and a refused action never reaches the log.
    Intervention(Box<mk_interventions::InterventionAction>),
    /// Change how the island is being run, without changing the world.
    Control(ControlCommand),
    /// Admit an external account with its own newly created biological inhabitant.
    AdmitExternalAccount(Box<AdmitExternalAccountRequest>),
    /// Record or withdraw a simulated adult inhabitant's consent to parent/host a minor entrant.
    SetParentingConsent(ParentingConsentCommand),
    /// Disconnect, reconnect, or revoke an external account's embodiment.
    ExternalAccountLifecycle(ExternalAccountLifecycleCommand),
    /// Submit a structured in-world intention for an active external embodiment.
    ExternalIntention(ExternalIntentionCommand),
    /// Enable the island's coastal fish stock for timed fishing and 6-hourly regeneration.
    EnableCoastalFishery {
        resilience: super::industry::fishery::Resilience,
        carrying_capacity_t: f64,
    },
    /// Start a timed in-world action for an autonomous native inhabitant.
    NativeTimedAction(super::actions::NativeTimedActionCommand),
    /// Start a timed in-world action for an authenticated external embodiment.
    ExternalTimedAction(super::actions::ExternalTimedActionCommand),
    /// Execute a shared society action (trade, job contract, land parcel, enterprise)
    /// for an autonomous native inhabitant.
    NativeSocietyAction(super::society::NativeSocietyCommand),
    /// Execute a shared society action for an authenticated external embodiment.
    ExternalSocietyAction(super::society::ExternalSocietyCommand),
    /// Atomically reconcile gateway citizen balances, open jobs, and land parcels
    /// into the canonical island economy.
    ReconcileGatewayLedger(Box<super::society::GatewayReconciliationImport>),
    /// Call payday now. The pay still has to be processed by each business's
    /// administration team, or its owners until it has one.
    RunEnterprisePayroll,
    /// The owner approves moving `cents` from the founders, half each, into a
    /// business the founders own, so that it can pay its staff.
    FundEnterprise { enterprise: String, cents: i64 },
    /// The owner approves the founders offering an administrator's job at a
    /// business they own to the townspeople without one.
    HireAdministrator { enterprise: String },
    /// The same for a manager, who then sees to its staff in Gem-D's place.
    HireManager { enterprise: String },
    /// Execute a canonical adult courtship, consent, or intimacy command (Hybrid Gate 5).
    SocialLifecycle(super::social_lifecycle::SocialLifecycleCommand),
    /// Execute a social lifecycle command for an autonomous native inhabitant.
    NativeSocialLifecycle(super::social_lifecycle::NativeSocialLifecycleCommand),
    /// Execute a social lifecycle command for an authenticated external embodiment.
    ExternalSocialLifecycle(super::social_lifecycle::ExternalSocialLifecycleCommand),
    /// Settle a frozen deceased estate hold to living spouse/offspring heirs or common estate.
    SettleDeceasedEstate { deceased_id: String },
}

/// Running the island, as against changing it.
///
/// These are recorded because a replay should be able to say what the
/// operator did, but they move nothing: pausing an island and resuming it
/// leaves exactly the state it was paused in, and a speed is a statement
/// about real time, which never enters simulation state. So a replay
/// carries them for the record and applies nothing — and the final digest
/// is the same whether they are in the log or not, which
/// `island_replay` asserts rather than assumes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlCommand {
    Pause,
    Resume,
    /// Advance exactly `0` steps and stop again.
    Step(u64),
    /// Write a snapshot. The file it writes is not part of the world.
    Snapshot,
    /// How fast to run, as `island serve --speed` spells it.
    SetSpeed(String),
}

/// Why a command was not applied.
#[derive(Debug)]
pub enum CommandError {
    /// The island refused the creation, with a reason per problem.
    Create(CreateHumanError),
    /// The island refused the intervention, or has no meaning for it.
    Intervention(IslandInterventionError),
    /// The replay log cannot assign another unique sequence for this tick.
    ReplaySequenceExhausted { tick: u64 },
    /// A replayed command would move the per-tick sequence backwards.
    ReplaySequenceOutOfOrder {
        tick: u64,
        expected_at_least: u64,
        received: u64,
    },
    /// An external embodiment command failed validation or lifecycle rules.
    Embodiment(EmbodimentError),
    /// A shared timed action failed validation or world-state constraints.
    TimedAction(super::actions::TimedActionError),
    /// A shared society or gateway reconciliation operation failed.
    Society(super::society::SocietyError),
    /// A social lifecycle, consent, or estate settlement command failed.
    SocialLifecycle(super::social_lifecycle::SocialLifecycleError),
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Create(e) => write!(f, "{e}"),
            Self::Intervention(e) => write!(f, "{e}"),
            Self::ReplaySequenceExhausted { tick } => {
                write!(f, "replay command sequence exhausted at tick {tick}")
            }
            Self::ReplaySequenceOutOfOrder {
                tick,
                expected_at_least,
                received,
            } => write!(
                f,
                "replay command sequence {received} at tick {tick} is below the next sequence {expected_at_least}"
            ),
            Self::Embodiment(e) => write!(f, "{e}"),
            Self::TimedAction(e) => write!(f, "{e}"),
            Self::Society(e) => write!(f, "{e}"),
            Self::SocialLifecycle(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CommandError {}

/// What applying a command did.
#[derive(Debug, Clone)]
pub enum Applied {
    Created(super::create_human::CreatedIslander),
    /// An intervention that the island carried out, or a directive for the
    /// host to carry out.
    Intervened(IslandApplied),
    /// A control command: recorded, and nothing in the world moved.
    Noted,
    ExternalAdmitted(AdmittedEmbodiment),
    ParentingConsentUpdated(ParentingConsentOutcome),
    ExternalLifecycleUpdated(EmbodimentLifecycleOutcome),
    ExternalIntentionQueued(IntentionQueuedOutcome),
    CoastalFisheryEnabled,
    TimedActionStarted(super::actions::TimedActionStarted),
    SocietyApplied(super::society::SocietyActionOutcome),
    GatewayReconciled(super::society::ReconciliationReport),
    PaydayCalled {
        businesses: usize,
    },
    ManagerHired {
        enterprise: String,
        person: String,
    },
    AdministratorHired {
        enterprise: String,
        person: String,
    },
    EnterpriseFunded {
        enterprise: String,
        cents: i64,
    },
    SocialLifecycleUpdated(super::social_lifecycle::SocialLifecycleOutcome),
    DeceasedEstateSettled(super::social_lifecycle::EstateSettlementOutcome),
}
