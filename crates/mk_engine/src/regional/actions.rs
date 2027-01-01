//! Shared timed action dispatch for both native and external inhabitants
//! (Hybrid Civilisation Gate 3).
//!
//! Native humans (`CognitionProvider::Native`) and externally controlled
//! biological inhabitants (`CognitionProvider::External`) execute land/sea
//! movement, vessel construction, coastal fishing, forest harvesting, placer
//! mining, charcoal processing, slope-checked construction, and food/water
//! consumption through this single authoritative, deterministic timed pipeline.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use mk_core::human::HumanStatus;
use mk_island::{DomainLevel, IslandDomain};
use serde::{Deserialize, Serialize};

use super::at_sea::{Mooring, Swimmer, ANCHOR_S};
use super::choice::Work;
use super::economy::enterprise::PayReference;
use super::embodiment::{CognitionProvider, EmbodimentError, MINIMUM_ADULT_CONSENT_AGE_YEARS};
use super::estate_layout::Space;
use super::geology::Lithology;
use super::geophysics::{is_buildable_cell, RegionalGeophysics};
use super::humans::{medium_cell_of, EstatePosition};
use super::industry::fishery::{FishStock, FisheryError, FisheryModel, Resilience};
use super::labour::{LabourBody, LabourError, LabourTool};
use super::life::{
    IslandLife, IslandLifeError, AWAKE_AT_HOME_ACTIVITY, EXCRETION_TO_SOIL_FRACTION, WORK_DONE,
};
use super::materials::{composition, Material, SOIL_DRINKABLE_FRACTION};
use super::resources::{ResourceError, SecondaryModels, SiteKind};
use super::skills::Task;
use crate::agents::{ActionKind, AgentAction, GridPosition};
use crate::humans::lifecycle::WALKING_MET;
use crate::humans::{HumanBeing, HumanSystem};
use crate::resource_economy::RecipeId;
use crate::validation::ReferenceDomain;

/// Timber required to build one coastal wooden rowboat/dory (kg air-dry wood).
pub const VESSEL_WOOD_KG: f64 = 120.0;
/// Equivalent timber-frame floor area (m²) used to cost vessel carpentry time.
pub const VESSEL_EQUIV_FLOOR_M2: f64 = 4.0;
/// Rough hull/shelter framing share of RSMeans full-house finish labour.
pub const SIMPLE_FRAME_LABOUR_SHARE: f64 = 0.10;
/// Cargo/catch capacity of a wooden coastal vessel (kg).
pub const VESSEL_CAPACITY_KG: f64 = 300.0;
/// How fast the fish of the shelf breed, taken together. A choice: each
/// species has its own class.
const SHELF_FISH: Resilience = Resilience::Medium;
/// Speed of a rowed boat through the water (m/s). A choice.
pub const VESSEL_BASE_SPEED_M_S: f64 = 1.8;

/// Reference air-dry wood mass of a 30 cm DBH tree (kg) for felling time scaling.
pub const REFERENCE_30CM_TREE_WOOD_KG: f64 = 350.0;
/// Maximum wood mass requested in a single forest harvest action (kg).
pub const MAX_HARVEST_WOOD_KG: f64 = 500.0;
/// The most stone somebody sets out to break in one go: eight hours of it at
/// the packs' pace.
pub const MAX_QUARRY_STONE_KG: f64 = 7_200.0;
/// Charcoal kiln batch processing throughput (kg wood/h).
pub const CHARCOAL_PROCESS_KG_PER_HOUR: f64 = 40.0;

/// Duration of a deliberate eating action (s).
pub const EAT_DURATION_S: f64 = 900.0;
/// Duration of a deliberate drinking action (s).
pub const DRINK_DURATION_S: f64 = 180.0;
/// Maximum food or water mass requested in a single consumption action (kg).
pub const MAX_CONSUME_KG: f64 = 5.0;
/// Maximum retained completed action records in `TimedActionState`.
pub const MAX_COMPLETED_LOG: usize = 256;

/// Water per kcal of human energy expenditure (kg/kcal), matching `life.rs`.
const WATER_KG_PER_KCAL: f64 = 0.001;

/// Canonical timed in-world action request shared by native and external actors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TimedActionRequest {
    TravelLand {
        dest_row: usize,
        dest_col: usize,
    },
    BuildVessel {
        dock_row: usize,
        dock_col: usize,
    },
    TravelSea {
        vessel_id: u64,
        dest_row: usize,
        dest_col: usize,
    },
    Fish {
        vessel_id: u64,
        wanted_kg: f64,
    },
    /// Let down the anchor of the boat one is in.
    DropAnchor {
        vessel_id: u64,
    },
    /// Haul it in again.
    RaiseAnchor {
        vessel_id: u64,
    },
    /// Go into the water, or on through it, and swim to a cell of sea or
    /// land.
    Swim {
        dest_row: usize,
        dest_col: usize,
    },
    /// Swim to a boat and climb in.
    SwimToVessel {
        vessel_id: u64,
    },
    HarvestForest {
        kg_wanted: f64,
    },
    MinePlacer {
        site_id: u32,
    },
    /// Break rubble out of the rock where one stands, to build with.
    QuarryStone {
        kg_wanted: f64,
    },
    ProcessCharcoal {
        wood_kg: f64,
    },
    ConstructStructure {
        recipe: RecipeId,
        row: usize,
        col: usize,
        wood_kg: f64,
    },
    /// Work beside somebody who is cutting wood or building, on their job.
    LendAHand {
        to: String,
    },
    ConsumeFood {
        material: Material,
        kg_wanted: f64,
    },
    ConsumeWater {
        kg_wanted: f64,
    },
    WorkEnterpriseShift {
        enterprise: String,
        hours: f64,
    },
    /// Work out and pay a business's wages once payday has come.
    ProcessPayroll {
        enterprise: String,
    },
    /// See the town's doctor, for oneself or somebody at home, and pay.
    SeeDoctor,
    /// Fetch and pay for a bottle of the petroleum business's gas to cook on.
    BuyGas,
    /// Buy the home one's household rents from the founders, with a mortgage
    /// for what one does not have.
    BuyHome,
    /// Go through Gem Homes' books and write up rent a month overdue.
    DocumentArrears,
    /// Put a household out of a home whose unpaid rent has been written up.
    EvictTenant {
        house_label: String,
    },
}

/// Command submitting a timed action for a native inhabitant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativeTimedActionCommand {
    pub inhabitant_id: String,
    pub request: TimedActionRequest,
}

/// Command submitting a timed action for an authenticated external embodiment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExternalTimedActionCommand {
    pub account_id: String,
    pub command_id: String,
    pub request: TimedActionRequest,
}

/// A physical coastal vessel built from real timber and stationed on sea cells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vessel {
    pub id: u64,
    pub structure_id: u64,
    pub owner_id: String,
    pub position: (usize, usize),
    pub wood_kg: f64,
    pub capacity_kg: f64,
    pub operator: Option<String>,
    /// Where it lies (m); the middle of its cell until it has been moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_m: Option<(f64, f64)>,
    #[serde(default, skip_serializing_if = "Mooring::is_tied")]
    pub mooring: Mooring,
    /// Everyone in it.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub aboard: BTreeSet<String>,
    /// Turned over or full of water. It floats, but carries nobody until it
    /// comes ashore.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub swamped: bool,
}

/// Regenerating coastal fish stock integrated with `IslandLife`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoastalFishery {
    pub stock: FishStock,
    /// Accumulated 6-hourly intervals deferred when a near-capacity increment
    /// is below `FishStock`'s binary64 representation tolerance.
    #[serde(default)]
    pub pending_regen_dt_s: f64,
}

/// Which cognition provider initiated an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionProviderTag {
    Native,
    External,
}

/// Committed payload for an in-progress timed action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ActiveTimedActionKind {
    TravelLand {
        dest_row: usize,
        dest_col: usize,
        disembark_vessel_id: Option<u64>,
        /// Seconds of it on foot after leaving a boat.
        #[serde(default)]
        walk_s: f64,
        /// Whether they have left the boat.
        #[serde(default)]
        ashore: bool,
    },
    BuildVessel {
        dock_row: usize,
        dock_col: usize,
        structure_id: u64,
        wood_kg: f64,
    },
    TravelSea {
        vessel_id: u64,
        dest_row: usize,
        dest_col: usize,
        /// Seconds on foot to the boat before getting in.
        #[serde(default)]
        walk_s: f64,
        #[serde(default)]
        arrived: bool,
    },
    Fish {
        vessel_id: u64,
        wanted_kg: f64,
    },
    DropAnchor {
        vessel_id: u64,
    },
    RaiseAnchor {
        vessel_id: u64,
    },
    Swim {
        dest_row: usize,
        dest_col: usize,
        arrived: bool,
    },
    SwimToVessel {
        vessel_id: u64,
        arrived: bool,
    },
    HarvestForest {
        kg_wanted: f64,
    },
    MinePlacer {
        site_id: u32,
    },
    QuarryStone {
        kg_wanted: f64,
    },
    ProcessCharcoal {
        wood_kg: f64,
    },
    ConstructStructure {
        recipe: RecipeId,
        row: usize,
        col: usize,
        structure_id: u64,
        wood_kg: f64,
    },
    /// Work beside somebody who is cutting wood or building, on their job:
    /// it ends when theirs does.
    LendAHand {
        to: String,
    },
    ConsumeFood {
        material: Material,
        kg_wanted: f64,
    },
    ConsumeWater {
        kg_wanted: f64,
    },
    WorkEnterpriseShift {
        enterprise: String,
        hours: f64,
    },
    /// Work out and pay a business's wages once payday has come.
    ProcessPayroll {
        enterprise: String,
    },
    /// See the town's doctor, for oneself or somebody at home, and pay.
    SeeDoctor,
    /// Fetch and pay for a bottle of the petroleum business's gas to cook on.
    BuyGas,
    /// Buy the home one's household rents from the founders, with a mortgage
    /// for what one does not have.
    BuyHome,
    /// Go through Gem Homes' books and write up rent a month overdue.
    DocumentArrears,
    /// Put a household out of a home whose unpaid rent has been written up.
    EvictTenant {
        house_label: String,
    },
}

impl ActiveTimedActionKind {
    /// What it takes to be good at it, for work two people can share.
    pub(super) fn shared_task(&self) -> Option<Task> {
        match self {
            Self::HarvestForest { .. } => Some(Task::Felling),
            Self::ConstructStructure { .. } => Some(Task::Building),
            _ => None,
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::TravelLand { .. } => "TravelLand",
            Self::BuildVessel { .. } => "BuildVessel",
            Self::TravelSea { .. } => "TravelSea",
            Self::Fish { .. } => "Fish",
            Self::DropAnchor { .. } => "DropAnchor",
            Self::RaiseAnchor { .. } => "RaiseAnchor",
            Self::Swim { .. } => "Swim",
            Self::SwimToVessel { .. } => "SwimToVessel",
            Self::HarvestForest { .. } => "HarvestForest",
            Self::MinePlacer { .. } => "MinePlacer",
            Self::QuarryStone { .. } => "QuarryStone",
            Self::ProcessCharcoal { .. } => "ProcessCharcoal",
            Self::ConstructStructure { .. } => "ConstructStructure",
            Self::LendAHand { .. } => "LendAHand",
            Self::ConsumeFood { .. } => "ConsumeFood",
            Self::ConsumeWater { .. } => "ConsumeWater",
            Self::WorkEnterpriseShift { .. } => "WorkEnterpriseShift",
            Self::ProcessPayroll { .. } => "ProcessPayroll",
            Self::SeeDoctor => "SeeDoctor",
            Self::BuyGas => "BuyGas",
            Self::BuyHome => "BuyHome",
            Self::DocumentArrears => "DocumentArrears",
            Self::EvictTenant { .. } => "EvictTenant",
        }
    }
}

/// One in-progress timed action owned by a living inhabitant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveTimedAction {
    pub inhabitant_id: String,
    pub provider: ActionProviderTag,
    pub started_tick: u64,
    pub kind: ActiveTimedActionKind,
    pub duration_s: f64,
    pub worked_s: f64,
    pub met: f64,
    pub carried_kg: f64,
}

/// Summary record of a completed timed action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompletedTimedAction {
    pub tick: u64,
    pub inhabitant_id: String,
    pub provider: ActionProviderTag,
    pub kind_label: String,
    pub amount: f64,
}

/// Outcome returned when a timed action is accepted and started.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimedActionStarted {
    pub inhabitant_id: String,
    pub provider: ActionProviderTag,
    pub kind_label: String,
    pub duration_s: f64,
}

/// Persisted state for shared timed actions, vessels, and coastal fishery.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TimedActionState {
    pub active: BTreeMap<String, ActiveTimedAction>,
    pub vessels: BTreeMap<u64, Vessel>,
    pub next_vessel_id: u64,
    pub fishery: Option<CoastalFishery>,
    pub reserved_wood_kg: f64,
    #[serde(default)]
    pub reserved_wood_by_actor: BTreeMap<String, f64>,
    pub completed: VecDeque<CompletedTimedAction>,
    /// Everyone in the water.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub in_the_sea: BTreeMap<String, Swimmer>,
    /// Stone broken out of the island's rock so far (kg).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub quarried_kg: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl TimedActionState {
    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
            && self.vessels.is_empty()
            && self.next_vessel_id == 0
            && self.fishery.is_none()
            && self.reserved_wood_kg == 0.0
            && self.reserved_wood_by_actor.is_empty()
            && self.completed.is_empty()
            && self.in_the_sea.is_empty()
            && self.quarried_kg == 0.0
    }

    /// The boat `inhabitant_id` is in.
    pub fn boat_of(&self, inhabitant_id: &str) -> Option<u64> {
        self.vessels
            .values()
            .find(|v| v.aboard.contains(inhabitant_id))
            .map(|v| v.id)
    }

    /// Whether `inhabitant_id` is in a boat or in the water.
    pub fn afloat(&self, inhabitant_id: &str) -> bool {
        self.in_the_sea.contains_key(inhabitant_id) || self.boat_of(inhabitant_id).is_some()
    }

    pub(crate) fn reserved_wood_for(&self, inhabitant_id: &str) -> f64 {
        self.reserved_wood_by_actor
            .get(inhabitant_id)
            .copied()
            .unwrap_or(0.0)
    }

    fn reserve_wood_for(&mut self, inhabitant_id: &str, kg: f64) {
        self.reserved_wood_kg += kg;
        *self
            .reserved_wood_by_actor
            .entry(inhabitant_id.to_string())
            .or_insert(0.0) += kg;
    }

    fn release_wood_for(&mut self, inhabitant_id: &str, kg: f64) {
        self.reserved_wood_kg = (self.reserved_wood_kg - kg).max(0.0);
        if let Some(entry) = self.reserved_wood_by_actor.get_mut(inhabitant_id) {
            *entry = (*entry - kg).max(0.0);
            if *entry <= 1e-12 {
                self.reserved_wood_by_actor.remove(inhabitant_id);
            }
        }
    }

    pub fn has_active(&self, inhabitant_id: &str) -> bool {
        self.active.contains_key(inhabitant_id)
    }

    /// Whether `inhabitant_id`'s time may count as ordinary hours at
    /// `enterprise`: not while they are in the middle of something else.
    /// Processing pay and a hired shift are booked when they are done.
    pub fn free_to_work_at(&self, inhabitant_id: &str, enterprise: &str) -> bool {
        match self.active.get(inhabitant_id).map(|a| &a.kind) {
            None => true,
            Some(
                ActiveTimedActionKind::DocumentArrears | ActiveTimedActionKind::EvictTenant { .. },
            ) => enterprise == super::town::HOMES,
            Some(_) => false,
        }
    }

    /// Whether somebody is already processing `name`'s pay.
    pub fn pay_in_hand(&self, name: &str) -> bool {
        self.active.values().any(|a| {
            matches!(&a.kind, ActiveTimedActionKind::ProcessPayroll { enterprise } if enterprise == name)
        })
    }

    /// Whether somebody is with the doctor.
    pub fn visit_in_hand(&self) -> bool {
        self.active
            .values()
            .any(|a| matches!(a.kind, ActiveTimedActionKind::SeeDoctor))
    }

    /// Whether `id` is with the doctor.
    pub fn is_seeing_doctor(&self, id: &str) -> bool {
        self.active
            .get(id)
            .is_some_and(|a| matches!(a.kind, ActiveTimedActionKind::SeeDoctor))
    }

    /// Whether `id` is out fetching a bottle of gas.
    pub fn fetching_gas(&self, id: &str) -> bool {
        self.active
            .get(id)
            .is_some_and(|a| matches!(a.kind, ActiveTimedActionKind::BuyGas))
    }

    /// Whether somebody is already writing up overdue rent.
    pub fn arrears_in_hand(&self) -> bool {
        self.active
            .values()
            .any(|a| matches!(a.kind, ActiveTimedActionKind::DocumentArrears))
    }

    /// Override autonomous movement/seeking while a human has an active timed
    /// action so `apply_movement`/`directed_seek_step` cannot hijack them,
    /// while pausing for urgent hydration or food needs, or to cool down.
    pub fn decision_override(&self, human: &HumanBeing) -> Option<AgentAction> {
        if let Some(action) = self.active.get(human.agent_id()) {
            let crossing_water = matches!(
                action.kind,
                ActiveTimedActionKind::TravelSea { .. }
                    | ActiveTimedActionKind::TravelLand {
                        disembark_vessel_id: Some(_),
                        ..
                    }
                    | ActiveTimedActionKind::Swim { .. }
                    | ActiveTimedActionKind::SwimToVessel { .. }
            );
            if crossing_water && self.afloat(human.agent_id()) {
                // There is nothing to eat or drink out there: getting to
                // the shore comes first.
                Some(AgentAction {
                    kind: ActionKind::Work,
                    intensity: 1.0,
                })
            } else if let Some(dying) = human.dying() {
                // No job is worth dying for.
                Some(AgentAction {
                    kind: dying.remedy(),
                    intensity: 1.0,
                })
            } else if human.needs.thirst >= 0.65 {
                Some(AgentAction {
                    kind: ActionKind::SeekWater,
                    intensity: 0.8,
                })
            } else if human.needs.hunger >= 0.65 {
                Some(AgentAction {
                    kind: ActionKind::SeekFood,
                    intensity: 0.8,
                })
            } else if human.needs.hot >= 1.0 {
                // Where ISO 7933 has people stop work.
                Some(AgentAction {
                    kind: ActionKind::Rest,
                    intensity: 1.0,
                })
            } else {
                Some(AgentAction {
                    kind: ActionKind::Work,
                    intensity: 1.0,
                })
            }
        } else {
            None
        }
    }

    /// Cancel any active timed action for `inhabitant_id`, releasing reserved
    /// wood and vessel operator claims.
    pub fn cancel_for(&mut self, inhabitant_id: &str) {
        if let Some(action) = self.active.remove(inhabitant_id) {
            if let ActiveTimedActionKind::ProcessCharcoal { wood_kg } = action.kind {
                self.release_wood_for(inhabitant_id, wood_kg);
            }
        }
        for vessel in self.vessels.values_mut() {
            if vessel.operator.as_deref() == Some(inhabitant_id) {
                vessel.operator = None;
            }
        }
    }

    pub(crate) fn validate(
        &self,
        humans: &HumanSystem,
        domain: &IslandDomain,
        geophysics: &RegionalGeophysics,
    ) -> Result<(), TimedActionError> {
        if !self.reserved_wood_kg.is_finite() || self.reserved_wood_kg < 0.0 {
            return Err(TimedActionError::InvalidSnapshot(
                "negative or non-finite reserved_wood_kg".to_string(),
            ));
        }
        let rows = domain.rows(DomainLevel::Medium);
        let cols = domain.cols(DomainLevel::Medium);
        for (id, vessel) in &self.vessels {
            if *id == 0 || vessel.id != *id || *id > self.next_vessel_id {
                return Err(TimedActionError::InvalidSnapshot(format!(
                    "invalid vessel id {id}"
                )));
            }
            if vessel.position.0 >= rows || vessel.position.1 >= cols {
                return Err(TimedActionError::InvalidSnapshot(format!(
                    "vessel {id} out of domain bounds"
                )));
            }
            if *geophysics
                .land_mask
                .get(vessel.position.0, vessel.position.1)
            {
                return Err(TimedActionError::InvalidSnapshot(format!(
                    "vessel {id} stationed on land cell"
                )));
            }
            if !vessel.wood_kg.is_finite()
                || vessel.wood_kg <= 0.0
                || !vessel.capacity_kg.is_finite()
                || vessel.capacity_kg <= 0.0
            {
                return Err(TimedActionError::InvalidSnapshot(format!(
                    "vessel {id} has invalid mass/capacity"
                )));
            }
            let lies_in = |(x, y): (f64, f64)| {
                domain.cell_containing_m(DomainLevel::Medium, x, y) == Some(vessel.position)
            };
            if vessel.at_m.is_some_and(|at| !lies_in(at)) {
                return Err(TimedActionError::InvalidSnapshot(format!(
                    "vessel {id} lies outside its cell"
                )));
            }
        }
        for (id, s) in &self.in_the_sea {
            let at = domain.cell_containing_m(DomainLevel::Medium, s.x_m, s.y_m);
            if at.is_none_or(|(r, c)| *geophysics.land_mask.get(r, c))
                || !s.in_water_s.is_finite()
                || s.in_water_s < 0.0
                || !s.cooled_c.is_finite()
                || s.cooled_c < 0.0
            {
                return Err(TimedActionError::InvalidSnapshot(format!(
                    "'{id}' is not anywhere in the sea"
                )));
            }
        }
        for (id, action) in &self.active {
            if id != &action.inhabitant_id {
                return Err(TimedActionError::InvalidSnapshot(format!(
                    "mismatched active action key '{id}'"
                )));
            }
            let alive = humans
                .registry
                .get_human(id)
                .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive));
            if !alive {
                return Err(TimedActionError::InvalidSnapshot(format!(
                    "active timed action for non-living inhabitant '{id}'"
                )));
            }
            if !action.duration_s.is_finite()
                || action.duration_s <= 0.0
                || !action.worked_s.is_finite()
                || action.worked_s < 0.0
                || !action.met.is_finite()
                || action.met <= 0.0
                || !action.carried_kg.is_finite()
                || action.carried_kg < 0.0
            {
                return Err(TimedActionError::InvalidSnapshot(format!(
                    "invalid timing or MET on active action for '{id}'"
                )));
            }
        }
        Ok(())
    }

    fn record_completed(&mut self, entry: CompletedTimedAction) {
        if self.completed.len() == MAX_COMPLETED_LOG {
            self.completed.pop_front();
        }
        self.completed.push_back(entry);
    }
}

/// Errors returned when validating, starting, or restoring timed actions.
#[derive(Debug)]
pub enum TimedActionError {
    Embodiment(EmbodimentError),
    NotNativeInhabitant(String),
    UnknownInhabitant(String),
    InhabitantDeceased(String),
    MinorContractForbidden {
        inhabitant_id: String,
        age_years: f64,
        minimum_years: f64,
        action: String,
    },
    ActionAlreadyActive(String),
    /// The rock here is no good for building, or is carbonate.
    NoBuildingStoneHere,
    /// They have not built enough yet to know how to build this.
    NotYetSkilled(RecipeId),
    /// That person is not here cutting wood or building.
    NothingToHelpWith(String),
    InvalidCell {
        row: usize,
        col: usize,
    },
    AlreadyAtDestination {
        row: usize,
        col: usize,
    },
    DestinationNotAdjacent {
        from: (usize, usize),
        to: (usize, usize),
    },
    SeaRequiresVessel {
        row: usize,
        col: usize,
    },
    VesselRequiredOnSea,
    LandRequired,
    UnknownVessel(u64),
    VesselInUse(u64),
    NotAtVessel {
        vessel_id: u64,
        vessel_pos: (usize, usize),
    },
    /// The boat is not against the shore, so nobody can step into it.
    VesselOutOfReach(u64),
    /// Nor has it room for them.
    VesselFull(u64),
    VesselSwamped(u64),
    CannotSwim,
    /// They are not in the boat.
    NotAboard(u64),
    /// Wind and water are too strong to row or swim against.
    CannotMakeHeadway,
    /// The anchor rope is too short for the water here.
    WaterTooDeep {
        depth_m: f64,
        deepest_m: f64,
    },
    /// The boat is not at anchor, or not free to be anchored.
    NotAtAnchor(u64),
    AlreadyMoored(u64),
    NoFisheryStock,
    Fishery(FisheryError),
    NoBiomassToHarvest,
    NoResourcesSurveyed,
    Resource(ResourceError),
    WrongCellForSite {
        site_id: u32,
        site_cell: (usize, usize),
    },
    NotBuildable {
        row: usize,
        col: usize,
    },
    CellOccupied {
        row: usize,
        col: usize,
    },
    BuildSiteReserved {
        row: usize,
        col: usize,
    },
    ParcelOwnedByAnother {
        row: usize,
        col: usize,
        owner: String,
    },
    NotAtBuildSite {
        row: usize,
        col: usize,
    },
    InvalidRecipe(String),
    InsufficientStock {
        material: Material,
        needed_kg: f64,
        available_kg: f64,
    },
    InvalidAmount(String),
    NoWaterAvailable,
    EnterpriseUnavailable(String),
    NotEnterpriseStaff {
        enterprise: String,
        inhabitant_id: String,
    },
    /// No payday is waiting at this business.
    PayrollNotDue(String),
    /// Somebody is already processing this business's pay.
    PayrollInHand(String),
    /// Only the administration team may process pay, or the owners until
    /// there is one.
    NotPayrollProcessor {
        enterprise: String,
        inhabitant_id: String,
    },
    /// Nobody at home needs the doctor, who is not in, has somebody with them
    /// or costs more than there is to spare.
    DoctorUnavailable,
    /// The home has gas, the depot has none, or there is no money to spare.
    GasUnavailable,
    /// The home is not for sale to them, or the bank would refuse the loan.
    HomeUnavailable,
    /// No overdue rent to write up, or none written up at this home.
    NoArrears(String),
    Labour(LabourError),
    Audit(String),
    InvalidSnapshot(String),
}

impl std::fmt::Display for TimedActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Embodiment(e) => write!(f, "{e}"),
            Self::NotNativeInhabitant(id) => {
                write!(f, "inhabitant '{id}' is externally controlled, not native")
            }
            Self::UnknownInhabitant(id) => write!(f, "unknown inhabitant '{id}'"),
            Self::InhabitantDeceased(id) => write!(f, "inhabitant '{id}' is not alive"),
            Self::MinorContractForbidden {
                inhabitant_id,
                age_years,
                minimum_years,
                action,
            } => write!(
                f,
                "inhabitant '{inhabitant_id}' (age {age_years:.2}) is under adult contract age {minimum_years:.2} for {action}"
            ),
            Self::ActionAlreadyActive(id) => {
                write!(f, "inhabitant '{id}' already has an active timed action")
            }
            Self::NoBuildingStoneHere => write!(f, "the rock here is not building stone"),
            Self::NothingToHelpWith(id) => {
                write!(f, "{id} is not cutting wood or building here")
            }
            Self::NotYetSkilled(recipe) => write!(
                f,
                "not practised enough at building for {recipe:?}: build more, or learn from somebody practised"
            ),
            Self::InvalidCell { row, col } => {
                write!(f, "cell ({row}, {col}) is outside island bounds")
            }
            Self::AlreadyAtDestination { row, col } => {
                write!(f, "already at destination ({row}, {col})")
            }
            Self::DestinationNotAdjacent { from, to } => {
                write!(f, "destination {to:?} is not adjacent to {from:?}")
            }
            Self::SeaRequiresVessel { row, col } => {
                write!(
                    f,
                    "sea cell ({row}, {col}) cannot be walked without a vessel"
                )
            }
            Self::VesselRequiredOnSea => {
                write!(f, "cannot walk between sea cells without a vessel")
            }
            Self::LandRequired => write!(f, "action requires standing on a land cell"),
            Self::UnknownVessel(id) => write!(f, "unknown vessel {id}"),
            Self::VesselInUse(id) => write!(f, "vessel {id} is already operated by another actor"),
            Self::NotAtVessel {
                vessel_id,
                vessel_pos,
            } => write!(
                f,
                "actor must be at or adjacent to vessel {vessel_id} at {vessel_pos:?}"
            ),
            Self::VesselOutOfReach(id) => {
                write!(f, "vessel {id} is not alongside the shore; swim to it")
            }
            Self::VesselFull(id) => write!(f, "vessel {id} cannot carry another person"),
            Self::VesselSwamped(id) => write!(f, "vessel {id} is full of water"),
            Self::CannotSwim => write!(f, "actor never learned to swim"),
            Self::NotAboard(id) => write!(f, "actor is not aboard vessel {id}"),
            Self::CannotMakeHeadway => {
                write!(f, "wind and current are too strong to make headway")
            }
            Self::WaterTooDeep { depth_m, deepest_m } => write!(
                f,
                "the sea is {depth_m:.0} m deep here; the anchor holds down to {deepest_m:.0} m"
            ),
            Self::NotAtAnchor(id) => write!(f, "vessel {id} is not at anchor"),
            Self::AlreadyMoored(id) => write!(f, "vessel {id} is already held where it is"),
            Self::NoFisheryStock => write!(f, "coastal fishery stock is not enabled"),
            Self::Fishery(e) => write!(f, "{e}"),
            Self::NoBiomassToHarvest => write!(f, "current cell has no harvestable biomass"),
            Self::NoResourcesSurveyed => write!(f, "island mineral resources are not surveyed"),
            Self::Resource(e) => write!(f, "{e}"),
            Self::WrongCellForSite { site_id, site_cell } => {
                write!(f, "actor must stand on site {site_id} cell {site_cell:?}")
            }
            Self::NotBuildable { row, col } => {
                write!(f, "cell ({row}, {col}) is not buildable (sea or too steep)")
            }
            Self::CellOccupied { row, col } => {
                write!(f, "cell ({row}, {col}) already has a constructed structure")
            }
            Self::BuildSiteReserved { row, col } => {
                write!(f, "cell ({row}, {col}) already has an active construction")
            }
            Self::ParcelOwnedByAnother { row, col, owner } => {
                write!(f, "parcel ({row}, {col}) is owned by '{owner}'")
            }
            Self::NotAtBuildSite { row, col } => {
                write!(f, "actor must stand on build cell ({row}, {col})")
            }
            Self::InvalidRecipe(why) => write!(f, "invalid construction recipe: {why}"),
            Self::InsufficientStock {
                material,
                needed_kg,
                available_kg,
            } => write!(
                f,
                "insufficient {material:?}: need {needed_kg:.2} kg, have {available_kg:.2} kg"
            ),
            Self::InvalidAmount(why) => write!(f, "invalid amount: {why}"),
            Self::NoWaterAvailable => write!(f, "no accessible water at current location"),
            Self::EnterpriseUnavailable(name) => write!(f, "enterprise '{name}' does not exist"),
            Self::NotEnterpriseStaff {
                enterprise,
                inhabitant_id,
            } => write!(
                f,
                "inhabitant '{inhabitant_id}' is not employed by '{enterprise}'"
            ),
            Self::PayrollNotDue(name) => write!(f, "no pay is waiting at '{name}'"),
            Self::PayrollInHand(name) => {
                write!(f, "somebody is already processing the pay at '{name}'")
            }
            Self::DoctorUnavailable => write!(
                f,
                "no consultation: none is needed, the doctor is not free or it cannot be paid for"
            ),
            Self::GasUnavailable => write!(
                f,
                "no gas: the home has some, the depot has none or it cannot be paid for"
            ),
            Self::HomeUnavailable => write!(
                f,
                "no sale: the home is not theirs to buy, owes rent or the bank refuses the loan"
            ),
            Self::NoArrears(name) => write!(f, "there is no overdue rent to act on at '{name}'"),
            Self::NotPayrollProcessor {
                enterprise,
                inhabitant_id,
            } => write!(
                f,
                "'{inhabitant_id}' may not keep the books of '{enterprise}': its administration \
                 team does, or its owners until it has one"
            ),
            Self::Labour(e) => write!(f, "{e}"),
            Self::Audit(why) => write!(f, "ledger audit failed: {why}"),
            Self::InvalidSnapshot(why) => write!(f, "corrupt timed action snapshot: {why}"),
        }
    }
}

impl std::error::Error for TimedActionError {}

impl From<EmbodimentError> for TimedActionError {
    fn from(e: EmbodimentError) -> Self {
        Self::Embodiment(e)
    }
}

impl From<FisheryError> for TimedActionError {
    fn from(e: FisheryError) -> Self {
        Self::Fishery(e)
    }
}

impl From<ResourceError> for TimedActionError {
    fn from(e: ResourceError) -> Self {
        Self::Resource(e)
    }
}

impl From<LabourError> for TimedActionError {
    fn from(e: LabourError) -> Self {
        Self::Labour(e)
    }
}

pub(super) fn is_adjacent(a: (usize, usize), b: (usize, usize)) -> bool {
    a != b && a.0.abs_diff(b.0) <= 1 && a.1.abs_diff(b.1) <= 1
}

/// Whether rubble broken out of `rock` is sound to build with and carries no
/// carbon. Limestone and marble build well, but their carbon would have to be
/// booked out of the ground; mudstone, coal and salt do not stand.
fn gives_building_stone(rock: Lithology) -> bool {
    matches!(
        rock,
        Lithology::OceanicBasalt
            | Lithology::ArcAndesite
            | Lithology::Rhyolite
            | Lithology::Granite
            | Lithology::Greywacke
            | Lithology::Schist
            | Lithology::Gneiss
            | Lithology::Sandstone
            | Lithology::CratonicGneiss
    )
}

fn structure_floor_m2(id: RecipeId) -> f64 {
    match id {
        RecipeId::WoodenShelter => 4.0,
        RecipeId::Storage => 6.0,
        RecipeId::Workshop => 10.0,
        RecipeId::StoneHouse => 30.0,
        _ => 0.0,
    }
}

pub(super) fn min_structure_wood_kg(id: RecipeId) -> f64 {
    match id {
        RecipeId::WoodenShelter => 40.0,
        RecipeId::Storage => 60.0,
        RecipeId::Workshop => 100.0,
        RecipeId::StoneHouse => 150.0,
        _ => 0.0,
    }
}

impl IslandLife {
    /// `id` takes up to `wanted_kg` of fish from the sea. Returns what there
    /// was to take.
    pub(super) fn land_catch(&mut self, id: &str, wanted_kg: f64) -> Result<f64, IslandLifeError> {
        let now_s = self.sim_time_s;
        let Some(fishery) = self.actions.fishery.as_mut() else {
            return Ok(0.0);
        };
        let caught_kg = fishery
            .stock
            .harvest_biomass(wanted_kg / 1_000.0)
            .map_err(|e| IslandLifeError::Audit(e.to_string()))?
            * 1_000.0;
        if caught_kg > 0.0 {
            self.audited(|life, ledger| {
                let _ = life.materials.land_fish(caught_kg, ledger);
            })?;
            self.society.credit_holding(id, Material::Meat, caught_kg);
            self.skills
                .practise(&self.learning, id, Task::Foraging, 1.0, now_s as f64);
            self.came_of(id, Work::Fish, WORK_DONE);
        }
        Ok(caught_kg)
    }

    /// Fish one person lands in an hour with hook and line (kg).
    fn fish_caught_kg_per_h(&self) -> Result<f64, LabourError> {
        const RATE: &str = "hook_and_line_catch_rate";
        self.labour
            .library()
            .item(ReferenceDomain::Industry, RATE)
            .and_then(|i| i.central())
            .ok_or_else(|| LabourError::MissingReference(RATE.into()))
    }

    /// Put the fish of a surveyed shelf in the sea round a new island: as
    /// much to the square kilometre, over the same depths. That shelf is
    /// fished already, so an untouched one would hold more.
    pub(super) fn stock_the_sea(&mut self) -> Result<(), IslandLifeError> {
        let missing =
            |key: &str| IslandLifeError::Labour(LabourError::MissingReference(key.into()));
        let (shallow_m, deep_m, t_per_km2) = {
            let item = |key: &str| {
                self.labour
                    .library()
                    .item(ReferenceDomain::Industry, key)
                    .ok_or_else(|| missing(key))
            };
            const BIOMASS: &str = "inshore_fish_biomass_nz";
            const AREA: &str = "inshore_survey_area_nz";
            const DEPTHS: &str = "inshore_survey_depths_nz";
            let species = item(BIOMASS)?.table().ok_or_else(|| missing(BIOMASS))?;
            let biomass_t: f64 = species
                .rows
                .iter()
                .filter_map(|row| species.get(&row.label, "biomass_t"))
                .sum();
            let area_km2 = item(AREA)?.point().ok_or_else(|| missing(AREA))?;
            let (shallow, deep) = item(DEPTHS)?.range().ok_or_else(|| missing(DEPTHS))?;
            (shallow, deep, biomass_t / area_km2)
        };
        let land = &self.physical.geophysics.land_mask;
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let shelf_cells = (0..rows)
            .flat_map(|row| (0..cols).map(move |col| (row, col)))
            .filter(|&(row, col)| !*land.get(row, col))
            .filter(|&cell| (shallow_m..=deep_m).contains(&self.sea_depth_m(cell)))
            .count();
        let shelf_km2 = shelf_cells as f64 * self.domain.cell_area_m2(DomainLevel::Medium) / 1.0e6;
        if shelf_km2 > 0.0 {
            self.enable_coastal_fishery(SHELF_FISH, shelf_km2 * t_per_km2)
                .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
        }
        Ok(())
    }

    /// Enable the island's coastal fish stock for timed vessel fishing and
    /// 6-hourly Schaefer regeneration.
    pub fn enable_coastal_fishery(
        &mut self,
        resilience: Resilience,
        carrying_capacity_t: f64,
    ) -> Result<(), TimedActionError> {
        let _model = FisheryModel::from_reference(self.labour.library())
            .map_err(|e| TimedActionError::InvalidAmount(format!("{e:?}")))?;
        let stock = FishStock::unexploited(resilience, carrying_capacity_t)?;
        self.actions.fishery = Some(CoastalFishery {
            stock,
            pending_regen_dt_s: 0.0,
        });
        Ok(())
    }

    /// Submit a timed action for an autonomous native inhabitant.
    pub fn submit_native_timed_action(
        &mut self,
        cmd: NativeTimedActionCommand,
    ) -> Result<TimedActionStarted, TimedActionError> {
        if !matches!(
            self.cognition_provider(&cmd.inhabitant_id),
            CognitionProvider::Native
        ) {
            return Err(TimedActionError::NotNativeInhabitant(cmd.inhabitant_id));
        }
        self.start_timed_action(&cmd.inhabitant_id, cmd.request, ActionProviderTag::Native)
    }

    /// Submit a timed action for an authenticated external embodiment.
    pub fn submit_external_timed_action(
        &mut self,
        cmd: ExternalTimedActionCommand,
    ) -> Result<TimedActionStarted, TimedActionError> {
        let inhabitant_id = self.embodiments.check_external_command_eligibility(
            &cmd.account_id,
            &cmd.command_id,
            &self.humans,
        )?;
        let started =
            self.start_timed_action(&inhabitant_id, cmd.request, ActionProviderTag::External)?;
        self.embodiments
            .record_external_command_id(&cmd.account_id, cmd.command_id);
        Ok(started)
    }

    pub(super) fn start_timed_action(
        &mut self,
        inhabitant_id: &str,
        request: TimedActionRequest,
        provider: ActionProviderTag,
    ) -> Result<TimedActionStarted, TimedActionError> {
        let human = self
            .humans
            .registry
            .get_human(inhabitant_id)
            .ok_or_else(|| TimedActionError::UnknownInhabitant(inhabitant_id.to_string()))?;
        if !matches!(human.profile.status, HumanStatus::Alive) {
            return Err(TimedActionError::InhabitantDeceased(
                inhabitant_id.to_string(),
            ));
        }
        if self.actions.has_active(inhabitant_id) {
            return Err(TimedActionError::ActionAlreadyActive(
                inhabitant_id.to_string(),
            ));
        }

        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let cur_cell = self.standing_cell(inhabitant_id, rows, cols);
        let body = LabourBody::from_human(human);
        let carried_kg = self
            .inventories
            .get(inhabitant_id)
            .map_or(0.0, |inv| inv.total_mass_kg());
        let now_s = self.sim_time_s as f64;
        let land_mask = &self.physical.geophysics.land_mask;
        let on_land = *land_mask.get(cur_cell.0, cur_cell.1);
        let unreserved_wood = (self.available_material_for(inhabitant_id, Material::Wood)
            - self.actions.reserved_wood_for(inhabitant_id))
        .max(0.0);

        let (kind, duration_s, met, action_carried_kg) = match request {
            TimedActionRequest::TravelLand { dest_row, dest_col } => {
                if dest_row >= rows || dest_col >= cols {
                    return Err(TimedActionError::InvalidCell {
                        row: dest_row,
                        col: dest_col,
                    });
                }
                if cur_cell == (dest_row, dest_col) {
                    return Err(TimedActionError::AlreadyAtDestination {
                        row: dest_row,
                        col: dest_col,
                    });
                }
                if !is_adjacent(cur_cell, (dest_row, dest_col)) {
                    return Err(TimedActionError::DestinationNotAdjacent {
                        from: cur_cell,
                        to: (dest_row, dest_col),
                    });
                }
                if !*land_mask.get(dest_row, dest_col) {
                    return Err(TimedActionError::SeaRequiresVessel {
                        row: dest_row,
                        col: dest_col,
                    });
                }
                let to_m = self
                    .domain
                    .cell_center_m(DomainLevel::Medium, dest_row, dest_col);
                // By boat to the shore, and on foot from there.
                let (from_m, row_s, disembark_vessel_id) = if on_land {
                    let from_m =
                        self.domain
                            .cell_center_m(DomainLevel::Medium, cur_cell.0, cur_cell.1);
                    (from_m, 0.0, None)
                } else {
                    let vessel = self
                        .actions
                        .boat_of(inhabitant_id)
                        .and_then(|vid| self.actions.vessels.get(&vid))
                        .ok_or(TimedActionError::VesselRequiredOnSea)?;
                    if vessel
                        .operator
                        .as_deref()
                        .is_some_and(|op| op != inhabitant_id)
                    {
                        return Err(TimedActionError::VesselInUse(vessel.id));
                    }
                    let boat_m = self.boat_at_m(vessel);
                    let shore_m = self.nearest_in_cell((dest_row, dest_col), boat_m);
                    let speed_m_s = self
                        .rowing_m_s(boat_m, shore_m)
                        .ok_or(TimedActionError::CannotMakeHeadway)?;
                    let away_m = (shore_m.0 - boat_m.0).hypot(shore_m.1 - boat_m.1);
                    (shore_m, away_m / speed_m_s, Some(vessel.id))
                };
                let dist_m = (to_m.0 - from_m.0).hypot(to_m.1 - from_m.1);
                let climb = self.climb_m(from_m, to_m);
                let walk_s = self
                    .labour
                    .walking_time_s(&body, dist_m, climb, carried_kg)?;
                let walk_met = self
                    .labour
                    .loaded_walking_met(&body, carried_kg, WALKING_MET)?;
                if let Some(vid) = disembark_vessel_id {
                    if let Some(v) = self.actions.vessels.get_mut(&vid) {
                        v.operator = Some(inhabitant_id.to_string());
                    }
                }
                (
                    ActiveTimedActionKind::TravelLand {
                        dest_row,
                        dest_col,
                        disembark_vessel_id,
                        walk_s,
                        ashore: false,
                    },
                    (row_s + walk_s).max(60.0),
                    walk_met,
                    carried_kg,
                )
            }
            TimedActionRequest::BuildVessel { dock_row, dock_col } => {
                if !on_land {
                    return Err(TimedActionError::LandRequired);
                }
                if dock_row >= rows || dock_col >= cols {
                    return Err(TimedActionError::InvalidCell {
                        row: dock_row,
                        col: dock_col,
                    });
                }
                if !is_adjacent(cur_cell, (dock_row, dock_col)) {
                    return Err(TimedActionError::DestinationNotAdjacent {
                        from: cur_cell,
                        to: (dock_row, dock_col),
                    });
                }
                if *land_mask.get(dock_row, dock_col) {
                    return Err(TimedActionError::InvalidCell {
                        row: dock_row,
                        col: dock_col,
                    });
                }
                if unreserved_wood < VESSEL_WOOD_KG {
                    return Err(TimedActionError::InsufficientStock {
                        material: Material::Wood,
                        needed_kg: VESSEL_WOOD_KG,
                        available_kg: unreserved_wood,
                    });
                }
                let mut built_id = None;
                self.audited(|life, _| {
                    built_id = life.materials.build(Material::Wood, VESSEL_WOOD_KG).ok();
                })
                .map_err(|e| TimedActionError::Audit(e.to_string()))?;
                let structure_id = built_id.ok_or(TimedActionError::InsufficientStock {
                    material: Material::Wood,
                    needed_kg: VESSEL_WOOD_KG,
                    available_kg: unreserved_wood,
                })?;
                self.consume_actor_material_attribution(
                    inhabitant_id,
                    Material::Wood,
                    VESSEL_WOOD_KG,
                );
                let task = self
                    .labour
                    .build_timber_frame(VESSEL_EQUIV_FLOOR_M2, true)?;
                let skill =
                    self.skills
                        .time_factor(&self.learning, inhabitant_id, Task::Building, now_s);
                (
                    ActiveTimedActionKind::BuildVessel {
                        dock_row,
                        dock_col,
                        structure_id,
                        wood_kg: VESSEL_WOOD_KG,
                    },
                    (task.duration_s * SIMPLE_FRAME_LABOUR_SHARE * skill).max(60.0),
                    task.met,
                    0.0,
                )
            }
            TimedActionRequest::TravelSea {
                vessel_id,
                dest_row,
                dest_col,
            } => {
                if dest_row >= rows || dest_col >= cols {
                    return Err(TimedActionError::InvalidCell {
                        row: dest_row,
                        col: dest_col,
                    });
                }
                if *land_mask.get(dest_row, dest_col) {
                    return Err(TimedActionError::InvalidCell {
                        row: dest_row,
                        col: dest_col,
                    });
                }
                let vessel = self
                    .actions
                    .vessels
                    .get(&vessel_id)
                    .ok_or(TimedActionError::UnknownVessel(vessel_id))?
                    .clone();
                if vessel
                    .operator
                    .as_deref()
                    .is_some_and(|op| op != inhabitant_id)
                {
                    return Err(TimedActionError::VesselInUse(vessel_id));
                }
                let aboard = vessel.aboard.contains(inhabitant_id);
                if !aboard && !on_land {
                    return Err(TimedActionError::NotAboard(vessel_id));
                }
                if !aboard && !is_adjacent(cur_cell, vessel.position) {
                    return Err(TimedActionError::NotAtVessel {
                        vessel_id,
                        vessel_pos: vessel.position,
                    });
                }
                if !aboard && !vessel.mooring.alongside() {
                    return Err(TimedActionError::VesselOutOfReach(vessel_id));
                }
                if !aboard && !self.room_aboard(&vessel, inhabitant_id) {
                    return Err(TimedActionError::VesselFull(vessel_id));
                }
                if cur_cell == (dest_row, dest_col) {
                    return Err(TimedActionError::AlreadyAtDestination {
                        row: dest_row,
                        col: dest_col,
                    });
                }
                let boarding = !aboard && (dest_row, dest_col) == vessel.position;
                if !boarding && !is_adjacent(vessel.position, (dest_row, dest_col)) {
                    return Err(TimedActionError::DestinationNotAdjacent {
                        from: vessel.position,
                        to: (dest_row, dest_col),
                    });
                }
                let boat_m = self.boat_at_m(&vessel);
                // On foot from where they are to the boat.
                let walk_s = if aboard {
                    0.0
                } else {
                    let here =
                        self.domain
                            .cell_center_m(DomainLevel::Medium, cur_cell.0, cur_cell.1);
                    let shore = self.nearest_in_cell(cur_cell, boat_m);
                    self.labour.walking_time_s(
                        &body,
                        (shore.0 - here.0).hypot(shore.1 - here.1),
                        self.climb_m(here, shore),
                        carried_kg,
                    )?
                };
                let row_s = if boarding {
                    0.0
                } else {
                    let to_m = self
                        .domain
                        .cell_center_m(DomainLevel::Medium, dest_row, dest_col);
                    let speed_m_s = self
                        .rowing_m_s(boat_m, to_m)
                        .ok_or(TimedActionError::CannotMakeHeadway)?;
                    (to_m.0 - boat_m.0).hypot(to_m.1 - boat_m.1) / speed_m_s
                };
                let met = self.labour.met("walking_4_8_kmh_level")?;
                if let Some(v) = self.actions.vessels.get_mut(&vessel_id) {
                    v.operator = Some(inhabitant_id.to_string());
                }
                (
                    ActiveTimedActionKind::TravelSea {
                        vessel_id,
                        dest_row,
                        dest_col,
                        walk_s,
                        arrived: false,
                    },
                    (walk_s + row_s).max(60.0),
                    met,
                    0.0,
                )
            }
            request @ (TimedActionRequest::DropAnchor { vessel_id }
            | TimedActionRequest::RaiseAnchor { vessel_id }) => {
                let vessel = self
                    .actions
                    .vessels
                    .get(&vessel_id)
                    .ok_or(TimedActionError::UnknownVessel(vessel_id))?;
                if !vessel.aboard.contains(inhabitant_id) {
                    return Err(TimedActionError::NotAboard(vessel_id));
                }
                if vessel
                    .operator
                    .as_deref()
                    .is_some_and(|op| op != inhabitant_id)
                {
                    return Err(TimedActionError::VesselInUse(vessel_id));
                }
                let kind = if matches!(request, TimedActionRequest::DropAnchor { .. }) {
                    if vessel.mooring == Mooring::Anchored {
                        return Err(TimedActionError::AlreadyMoored(vessel_id));
                    }
                    let depth_m = self.sea_depth_m(vessel.position);
                    let deepest_m = self.water.deepest_anchorage_m();
                    if depth_m > deepest_m {
                        return Err(TimedActionError::WaterTooDeep { depth_m, deepest_m });
                    }
                    ActiveTimedActionKind::DropAnchor { vessel_id }
                } else {
                    if vessel.mooring != Mooring::Anchored {
                        return Err(TimedActionError::NotAtAnchor(vessel_id));
                    }
                    ActiveTimedActionKind::RaiseAnchor { vessel_id }
                };
                let met = self.labour.met("walking_4_8_kmh_level")?;
                if let Some(v) = self.actions.vessels.get_mut(&vessel_id) {
                    v.operator = Some(inhabitant_id.to_string());
                }
                (kind, ANCHOR_S, met, 0.0)
            }
            request @ (TimedActionRequest::Swim { .. }
            | TimedActionRequest::SwimToVessel { .. }) => {
                if !self.can_swim(inhabitant_id) {
                    return Err(TimedActionError::CannotSwim);
                }
                let boat = self.actions.boat_of(inhabitant_id);
                let afloat = !on_land;
                let (dest, kind) = match request {
                    TimedActionRequest::SwimToVessel { vessel_id } => {
                        let vessel = self
                            .actions
                            .vessels
                            .get(&vessel_id)
                            .ok_or(TimedActionError::UnknownVessel(vessel_id))?;
                        if boat == Some(vessel_id) {
                            return Err(TimedActionError::AlreadyAtDestination {
                                row: vessel.position.0,
                                col: vessel.position.1,
                            });
                        }
                        if vessel.swamped {
                            return Err(TimedActionError::VesselSwamped(vessel_id));
                        }
                        if !self.room_aboard(vessel, inhabitant_id) {
                            return Err(TimedActionError::VesselFull(vessel_id));
                        }
                        (
                            vessel.position,
                            ActiveTimedActionKind::SwimToVessel {
                                vessel_id,
                                arrived: false,
                            },
                        )
                    }
                    TimedActionRequest::Swim { dest_row, dest_col } => {
                        if dest_row >= rows
                            || dest_col >= cols
                            || (on_land && *land_mask.get(dest_row, dest_col))
                        {
                            return Err(TimedActionError::InvalidCell {
                                row: dest_row,
                                col: dest_col,
                            });
                        }
                        (
                            (dest_row, dest_col),
                            ActiveTimedActionKind::Swim {
                                dest_row,
                                dest_col,
                                arrived: false,
                            },
                        )
                    }
                    _ => unreachable!("only the two swims get here"),
                };
                if !(is_adjacent(cur_cell, dest) || (afloat && cur_cell == dest)) {
                    return Err(TimedActionError::DestinationNotAdjacent {
                        from: cur_cell,
                        to: dest,
                    });
                }
                // In at the shore, or over the side.
                let from = if let Some(s) = self.actions.in_the_sea.get(inhabitant_id) {
                    (s.x_m, s.y_m)
                } else if let Some(v) = boat.and_then(|vid| self.actions.vessels.get(&vid)) {
                    self.boat_at_m(v)
                } else {
                    let here =
                        self.domain
                            .cell_center_m(DomainLevel::Medium, cur_cell.0, cur_cell.1);
                    self.nearest_in_cell(dest, here)
                };
                let to = match &kind {
                    ActiveTimedActionKind::SwimToVessel { vessel_id, .. } => {
                        self.boat_at_m(&self.actions.vessels[vessel_id])
                    }
                    _ if *land_mask.get(dest.0, dest.1) => self.nearest_in_cell(dest, from),
                    _ => self
                        .domain
                        .cell_center_m(DomainLevel::Medium, dest.0, dest.1),
                };
                let away_m = (to.0 - from.0).hypot(to.1 - from.1);
                let duration_s = (away_m / (self.water.swim_m_s * human.strength())).max(60.0);
                let met = self.labour.met("swimming_open_water")?;
                if !self.actions.in_the_sea.contains_key(inhabitant_id) {
                    self.puts_in_the_water(inhabitant_id, from);
                }
                (kind, duration_s, met, 0.0)
            }
            TimedActionRequest::Fish {
                vessel_id,
                wanted_kg,
            } => {
                if self.actions.fishery.is_none() {
                    return Err(TimedActionError::NoFisheryStock);
                }
                let vessel = self
                    .actions
                    .vessels
                    .get(&vessel_id)
                    .ok_or(TimedActionError::UnknownVessel(vessel_id))?
                    .clone();
                if vessel
                    .operator
                    .as_deref()
                    .is_some_and(|op| op != inhabitant_id)
                {
                    return Err(TimedActionError::VesselInUse(vessel_id));
                }
                if !vessel.aboard.contains(inhabitant_id) {
                    return Err(TimedActionError::NotAboard(vessel_id));
                }
                if !wanted_kg.is_finite() || wanted_kg <= 0.0 || wanted_kg > vessel.capacity_kg {
                    return Err(TimedActionError::InvalidAmount(format!(
                        "wanted_kg must be in (0, {:.1}]",
                        vessel.capacity_kg
                    )));
                }
                let skill =
                    self.skills
                        .time_factor(&self.learning, inhabitant_id, Task::Foraging, now_s);
                let duration_s =
                    ((wanted_kg / self.fish_caught_kg_per_h()?) * 3_600.0 * skill).max(60.0);
                let met = self.labour.met("foraging_with_pack")?;
                if let Some(v) = self.actions.vessels.get_mut(&vessel_id) {
                    v.operator = Some(inhabitant_id.to_string());
                }
                (
                    ActiveTimedActionKind::Fish {
                        vessel_id,
                        wanted_kg,
                    },
                    duration_s,
                    met,
                    0.0,
                )
            }
            TimedActionRequest::HarvestForest { kg_wanted } => {
                if !on_land {
                    return Err(TimedActionError::LandRequired);
                }
                if !kg_wanted.is_finite() || kg_wanted <= 0.0 || kg_wanted > MAX_HARVEST_WOOD_KG {
                    return Err(TimedActionError::InvalidAmount(format!(
                        "kg_wanted must be in (0, {MAX_HARVEST_WOOD_KG:.1}]"
                    )));
                }
                if *self.ecology.biomass_kgc_m2.get(cur_cell.0, cur_cell.1) <= 0.0 {
                    return Err(TimedActionError::NoBiomassToHarvest);
                }
                let base = self.labour.fell_tree(LabourTool::SteelAxe, 30.0)?;
                let skill =
                    self.skills
                        .time_factor(&self.learning, inhabitant_id, Task::Felling, now_s);
                let scale = (kg_wanted / REFERENCE_30CM_TREE_WOOD_KG).max(0.05);
                let duration_s = (base.duration_s * scale * skill).max(60.0);
                (
                    ActiveTimedActionKind::HarvestForest { kg_wanted },
                    duration_s,
                    base.met,
                    0.0,
                )
            }
            TimedActionRequest::LendAHand { to } => {
                let Some((job, share)) = self.job_to_share(inhabitant_id, &to) else {
                    return Err(TimedActionError::NothingToHelpWith(to));
                };
                let left_s = (job.duration_s - job.worked_s).max(0.0) / (1.0 + share);
                let met = job.met;
                (
                    ActiveTimedActionKind::LendAHand { to },
                    left_s.max(60.0),
                    met,
                    0.0,
                )
            }
            TimedActionRequest::MinePlacer { site_id } => {
                if !on_land {
                    return Err(TimedActionError::LandRequired);
                }
                let resources = self
                    .resources
                    .as_ref()
                    .ok_or(TimedActionError::NoResourcesSurveyed)?;
                let site = resources
                    .site(site_id)
                    .ok_or(ResourceError::UnknownSite(site_id))?;
                if site.is_exhausted() {
                    return Err(ResourceError::Exhausted(site_id).into());
                }
                if site.cell != cur_cell {
                    return Err(TimedActionError::WrongCellForSite {
                        site_id,
                        site_cell: site.cell,
                    });
                }
                let models = SecondaryModels::from_reference(self.labour.library())
                    .map_err(|e| LabourError::MissingReference(format!("{e:?}")))?;
                match site.kind {
                    SiteKind::PlacerGold => {}
                    SiteKind::Primary(super::deposits::DepositKind::Petroleum) => {
                        return Err(ResourceError::NeedsDrillRig(site_id).into());
                    }
                    SiteKind::Primary(_) => {
                        return Err(ResourceError::Buried {
                            site: site_id,
                            depth_m: site.depth_m,
                        }
                        .into());
                    }
                    SiteKind::Ironsand | SiteKind::PlacerDiamond | SiteKind::PlacerPlatinum => {
                        return Err(ResourceError::WrongTool {
                            site: site_id,
                            tool: LabourTool::GoldPan,
                        }
                        .into());
                    }
                }
                let panning = self.labour.pan_gravel(
                    LabourTool::GoldPan,
                    site.grade * models.placer_gravel_t_m3,
                    false,
                )?;
                let skill =
                    self.skills
                        .time_factor(&self.learning, inhabitant_id, Task::Panning, now_s);
                (
                    ActiveTimedActionKind::MinePlacer { site_id },
                    (panning.duration_s * skill).max(60.0),
                    panning.met,
                    0.0,
                )
            }
            TimedActionRequest::QuarryStone { kg_wanted } => {
                if !on_land {
                    return Err(TimedActionError::LandRequired);
                }
                if !kg_wanted.is_finite() || kg_wanted <= 0.0 || kg_wanted > MAX_QUARRY_STONE_KG {
                    return Err(TimedActionError::InvalidAmount(format!(
                        "kg_wanted must be in (0, {MAX_QUARRY_STONE_KG:.1}]"
                    )));
                }
                let rock = *self
                    .physical
                    .geophysics
                    .lithology
                    .get(cur_cell.0, cur_cell.1);
                if !gives_building_stone(rock) {
                    return Err(TimedActionError::NoBuildingStoneHere);
                }
                let task = self.labour.quarry_rubble(kg_wanted)?;
                let skill =
                    self.skills
                        .time_factor(&self.learning, inhabitant_id, Task::Quarrying, now_s);
                (
                    ActiveTimedActionKind::QuarryStone { kg_wanted },
                    (task.duration_s * skill).max(60.0),
                    task.met,
                    0.0,
                )
            }
            TimedActionRequest::ProcessCharcoal { wood_kg } => {
                if !on_land {
                    return Err(TimedActionError::LandRequired);
                }
                if !wood_kg.is_finite() || wood_kg <= 0.0 || wood_kg > MAX_HARVEST_WOOD_KG {
                    return Err(TimedActionError::InvalidAmount(format!(
                        "wood_kg must be in (0, {MAX_HARVEST_WOOD_KG:.1}]"
                    )));
                }
                if unreserved_wood < wood_kg {
                    return Err(TimedActionError::InsufficientStock {
                        material: Material::Wood,
                        needed_kg: wood_kg,
                        available_kg: unreserved_wood,
                    });
                }
                self.actions.reserve_wood_for(inhabitant_id, wood_kg);
                let duration_s = ((wood_kg / CHARCOAL_PROCESS_KG_PER_HOUR) * 3_600.0).max(60.0);
                let met = self.labour.met(AWAKE_AT_HOME_ACTIVITY)?;
                (
                    ActiveTimedActionKind::ProcessCharcoal { wood_kg },
                    duration_s,
                    met,
                    0.0,
                )
            }
            TimedActionRequest::ConstructStructure {
                recipe: recipe_id,
                row,
                col,
                wood_kg,
            } => {
                if row >= rows || col >= cols {
                    return Err(TimedActionError::InvalidCell { row, col });
                }
                if cur_cell != (row, col) {
                    return Err(TimedActionError::NotAtBuildSite { row, col });
                }
                let is_structure = matches!(
                    recipe_id,
                    RecipeId::WoodenShelter
                        | RecipeId::Workshop
                        | RecipeId::Storage
                        | RecipeId::StoneHouse
                );
                if !is_structure {
                    return Err(TimedActionError::InvalidRecipe(
                        "recipe does not produce a structure".to_string(),
                    ));
                }
                // Somebody learns to build in stone by building, and sooner
                // for having been shown how (R7).
                let stone_house = recipe_id == RecipeId::StoneHouse;
                if stone_house
                    && !self.skills.is_practised(
                        &self.learning,
                        inhabitant_id,
                        Task::Building,
                        now_s,
                    )
                {
                    return Err(TimedActionError::NotYetSkilled(recipe_id));
                }
                if !is_buildable_cell(
                    &self.physical.geophysics.elevation_m,
                    &self.physical.geophysics.land_mask,
                    self.domain.cell_size_m(DomainLevel::Medium),
                    row,
                    col,
                ) {
                    return Err(TimedActionError::NotBuildable { row, col });
                }
                let pos = GridPosition::new(row as i32, col as i32);
                if self.economy.structures.iter().any(|s| s.position == pos) {
                    return Err(TimedActionError::CellOccupied { row, col });
                }
                if self.actions.active.values().any(|action| {
                    matches!(
                        &action.kind,
                        ActiveTimedActionKind::ConstructStructure {
                            row: active_row,
                            col: active_col,
                            ..
                        } if *active_row == row && *active_col == col
                    )
                }) {
                    return Err(TimedActionError::BuildSiteReserved { row, col });
                }
                if let Some(parcel) = self.society.parcels.get(&(row, col)) {
                    if parcel.owner_id != inhabitant_id {
                        return Err(TimedActionError::ParcelOwnedByAnother {
                            row,
                            col,
                            owner: parcel.owner_id.clone(),
                        });
                    }
                }
                let min_wood = min_structure_wood_kg(recipe_id);
                if !wood_kg.is_finite() || wood_kg < min_wood {
                    return Err(TimedActionError::InvalidAmount(format!(
                        "wood_kg must be at least {min_wood:.1} kg for {recipe_id:?}"
                    )));
                }
                if unreserved_wood < wood_kg {
                    return Err(TimedActionError::InsufficientStock {
                        material: Material::Wood,
                        needed_kg: wood_kg,
                        available_kg: unreserved_wood,
                    });
                }
                let floor_m2 = structure_floor_m2(recipe_id);
                let stone_kg = if stone_house {
                    self.labour.stone_house_walls(floor_m2)?.1
                } else {
                    0.0
                };
                let stone_here = self.available_material_for(inhabitant_id, Material::Stone);
                if stone_here < stone_kg {
                    return Err(TimedActionError::InsufficientStock {
                        material: Material::Stone,
                        needed_kg: stone_kg,
                        available_kg: stone_here,
                    });
                }
                let mut built_id = None;
                self.audited(|life, _| {
                    built_id = life.materials.build(Material::Wood, wood_kg).ok();
                    if built_id.is_some() && stone_kg > 0.0 {
                        life.materials
                            .build(Material::Stone, stone_kg)
                            .expect("the stone was there a moment ago");
                    }
                })
                .map_err(|e| TimedActionError::Audit(e.to_string()))?;
                let structure_id = built_id.ok_or(TimedActionError::InsufficientStock {
                    material: Material::Wood,
                    needed_kg: wood_kg,
                    available_kg: unreserved_wood,
                })?;
                self.consume_actor_material_attribution(inhabitant_id, Material::Wood, wood_kg);
                self.consume_actor_material_attribution(inhabitant_id, Material::Stone, stone_kg);
                let (task, share) = match recipe_id {
                    RecipeId::StoneHouse => (self.labour.build_stone_house(floor_m2)?, 1.0),
                    _ => (
                        self.labour
                            .build_timber_frame(structure_floor_m2(recipe_id), true)?,
                        SIMPLE_FRAME_LABOUR_SHARE,
                    ),
                };
                let skill =
                    self.skills
                        .time_factor(&self.learning, inhabitant_id, Task::Building, now_s);
                (
                    ActiveTimedActionKind::ConstructStructure {
                        recipe: recipe_id,
                        row,
                        col,
                        structure_id,
                        wood_kg,
                    },
                    (task.duration_s * share * skill).max(60.0),
                    task.met,
                    0.0,
                )
            }
            TimedActionRequest::ConsumeFood {
                material,
                kg_wanted,
            } => {
                if !matches!(
                    material,
                    Material::PlantFood | Material::Meat | Material::Milk | Material::Vegetables
                ) {
                    return Err(TimedActionError::InvalidAmount(
                        "food must be PlantFood, Meat, Milk or Vegetables".to_string(),
                    ));
                }
                if !kg_wanted.is_finite() || kg_wanted <= 0.0 || kg_wanted > MAX_CONSUME_KG {
                    return Err(TimedActionError::InvalidAmount(format!(
                        "kg_wanted must be in (0, {MAX_CONSUME_KG:.1}]"
                    )));
                }
                let avail = self.available_material_for(inhabitant_id, material);
                if avail <= 0.0 {
                    return Err(TimedActionError::InsufficientStock {
                        material,
                        needed_kg: kg_wanted,
                        available_kg: avail,
                    });
                }
                let met = self.labour.met(AWAKE_AT_HOME_ACTIVITY)?;
                (
                    ActiveTimedActionKind::ConsumeFood {
                        material,
                        kg_wanted,
                    },
                    EAT_DURATION_S,
                    met,
                    0.0,
                )
            }
            TimedActionRequest::ConsumeWater { kg_wanted } => {
                if !on_land {
                    return Err(TimedActionError::LandRequired);
                }
                if !kg_wanted.is_finite() || kg_wanted <= 0.0 || kg_wanted > MAX_CONSUME_KG {
                    return Err(TimedActionError::InvalidAmount(format!(
                        "kg_wanted must be in (0, {MAX_CONSUME_KG:.1}]"
                    )));
                }
                let has_tank = self.is_at_home(inhabitant_id, cur_cell)
                    && self
                        .household_water
                        .as_ref()
                        .is_some_and(|t| t.stored_kg > 0.0);
                let has_surface = *self
                    .physical
                    .hydrology
                    .surface_water
                    .get(cur_cell.0, cur_cell.1)
                    > 0.0
                    || *self.physical.hydrology.runoff.get(cur_cell.0, cur_cell.1) > 0.0;
                let has_soil = self
                    .physical
                    .hydrology
                    .soil_water
                    .get(cur_cell.0, cur_cell.1)
                    .moisture_fraction
                    >= SOIL_DRINKABLE_FRACTION;
                let has_stock = self.materials.stock_kg(Material::Water) > 0.0;
                if !has_tank && !has_surface && !has_soil && !has_stock {
                    return Err(TimedActionError::NoWaterAvailable);
                }
                let met = self.labour.met(AWAKE_AT_HOME_ACTIVITY)?;
                (
                    ActiveTimedActionKind::ConsumeWater { kg_wanted },
                    DRINK_DURATION_S,
                    met,
                    0.0,
                )
            }
            TimedActionRequest::WorkEnterpriseShift { enterprise, hours } => {
                let age_years = self
                    .humans
                    .registry
                    .get_human(inhabitant_id)
                    .map(|h| h.development.age_years)
                    .unwrap_or(0.0);
                if !age_years.is_finite() || age_years < MINIMUM_ADULT_CONSENT_AGE_YEARS {
                    return Err(TimedActionError::MinorContractForbidden {
                        inhabitant_id: inhabitant_id.to_string(),
                        age_years,
                        minimum_years: MINIMUM_ADULT_CONSENT_AGE_YEARS,
                        action: "WorkEnterpriseShift".to_string(),
                    });
                }
                if !hours.is_finite() || hours <= 0.0 || hours > 12.0 {
                    return Err(TimedActionError::InvalidAmount(
                        "shift hours must be in (0.0, 12.0]".to_string(),
                    ));
                }
                let economy = self
                    .money
                    .as_ref()
                    .ok_or_else(|| TimedActionError::EnterpriseUnavailable(enterprise.clone()))?;
                let ent = economy
                    .enterprise(&enterprise)
                    .ok_or_else(|| TimedActionError::EnterpriseUnavailable(enterprise.clone()))?;
                if !ent.staff.iter().any(|e| e.person == inhabitant_id) {
                    return Err(TimedActionError::NotEnterpriseStaff {
                        enterprise,
                        inhabitant_id: inhabitant_id.to_string(),
                    });
                }
                let met = self.labour.met(AWAKE_AT_HOME_ACTIVITY)?;
                (
                    ActiveTimedActionKind::WorkEnterpriseShift { enterprise, hours },
                    (hours * 3_600.0).max(60.0),
                    met,
                    0.0,
                )
            }
            TimedActionRequest::ProcessPayroll { enterprise } => {
                let ent = self
                    .money
                    .as_ref()
                    .and_then(|m| m.enterprise(&enterprise))
                    .ok_or_else(|| TimedActionError::EnterpriseUnavailable(enterprise.clone()))?;
                if ent.payroll_due_s.is_none() {
                    return Err(TimedActionError::PayrollNotDue(enterprise));
                }
                if self.actions.pay_in_hand(&enterprise) {
                    return Err(TimedActionError::PayrollInHand(enterprise));
                }
                if !self
                    .payroll_processors(&enterprise)
                    .iter()
                    .any(|id| id == inhabitant_id)
                {
                    return Err(TimedActionError::NotPayrollProcessor {
                        enterprise,
                        inhabitant_id: inhabitant_id.to_string(),
                    });
                }
                let pay = PayReference::from_reference(self.labour.library())
                    .map_err(|e| TimedActionError::Audit(e.to_string()))?;
                let met = self.labour.met(AWAKE_AT_HOME_ACTIVITY)?;
                (
                    ActiveTimedActionKind::ProcessPayroll { enterprise },
                    pay.pay_run_hours * 3_600.0,
                    met,
                    0.0,
                )
            }
            TimedActionRequest::SeeDoctor => {
                let audit =
                    |e: super::life::IslandLifeError| TimedActionError::Audit(e.to_string());
                if self.actions.visit_in_hand()
                    || !self.can_see_doctor(inhabitant_id).map_err(audit)?
                {
                    return Err(TimedActionError::DoctorUnavailable);
                }
                let consultation_s = self.service_models().map_err(audit)?.consultation_s;
                let met = self.labour.met(AWAKE_AT_HOME_ACTIVITY)?;
                (ActiveTimedActionKind::SeeDoctor, consultation_s, met, 0.0)
            }
            TimedActionRequest::BuyGas => {
                let audit =
                    |e: super::life::IslandLifeError| TimedActionError::Audit(e.to_string());
                if !self.can_buy_gas(inhabitant_id).map_err(audit)? {
                    return Err(TimedActionError::GasUnavailable);
                }
                let errand_s = self.bottled_gas_models().map_err(audit)?.errand_s;
                let met = self.labour.met(AWAKE_AT_HOME_ACTIVITY)?;
                (ActiveTimedActionKind::BuyGas, errand_s, met, 0.0)
            }
            TimedActionRequest::BuyHome => {
                let audit =
                    |e: super::life::IslandLifeError| TimedActionError::Audit(e.to_string());
                if self.home_loan_for(inhabitant_id).map_err(audit)?.is_none() {
                    return Err(TimedActionError::HomeUnavailable);
                }
                let errand_s = self.bottled_gas_models().map_err(audit)?.errand_s;
                let met = self.labour.met(AWAKE_AT_HOME_ACTIVITY)?;
                (ActiveTimedActionKind::BuyHome, errand_s, met, 0.0)
            }
            request @ (TimedActionRequest::DocumentArrears
            | TimedActionRequest::EvictTenant { .. }) => {
                let homes = super::town::HOMES.to_string();
                // The accountant writes it up; the housing manager acts on it.
                let whose_job = match request {
                    TimedActionRequest::EvictTenant { .. } => self.housing_managers(),
                    _ => self.payroll_processors(&homes),
                };
                if !whose_job.iter().any(|id| id == inhabitant_id) {
                    return Err(TimedActionError::NotPayrollProcessor {
                        enterprise: homes,
                        inhabitant_id: inhabitant_id.to_string(),
                    });
                }
                let kind = match request {
                    TimedActionRequest::EvictTenant { house_label } => {
                        if !self.may_be_evicted(&house_label) {
                            return Err(TimedActionError::NoArrears(house_label));
                        }
                        ActiveTimedActionKind::EvictTenant { house_label }
                    }
                    _ => {
                        if self.actions.arrears_in_hand() || self.arrears_to_document().is_empty() {
                            return Err(TimedActionError::NoArrears(homes));
                        }
                        ActiveTimedActionKind::DocumentArrears
                    }
                };
                // Nobody has timed this: it is taken to be as long as a small
                // business's other round of bookkeeping, a pay run by hand.
                let pay = PayReference::from_reference(self.labour.library())
                    .map_err(|e| TimedActionError::Audit(e.to_string()))?;
                let met = self.labour.met(AWAKE_AT_HOME_ACTIVITY)?;
                (kind, pay.pay_run_hours * 3_600.0, met, 0.0)
            }
        };

        let label = kind.label().to_string();
        self.actions.active.insert(
            inhabitant_id.to_string(),
            ActiveTimedAction {
                inhabitant_id: inhabitant_id.to_string(),
                provider,
                started_tick: self.tick,
                kind,
                duration_s,
                worked_s: 0.0,
                met,
                carried_kg: action_carried_kg,
            },
        );
        Ok(TimedActionStarted {
            inhabitant_id: inhabitant_id.to_string(),
            provider,
            kind_label: label,
            duration_s,
        })
    }

    /// The job `to` is at, beside `helper`, if it is one two can share, and
    /// how much of it `helper` does for each second of theirs: as much, for
    /// two equally good at it.
    pub(super) fn job_to_share(&self, helper: &str, to: &str) -> Option<(&ActiveTimedAction, f64)> {
        let job = self.actions.active.get(to).filter(|_| to != helper)?;
        let task = job.kind.shared_task()?;
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        if self.standing_cell(helper, rows, cols) != self.standing_cell(to, rows, cols) {
            return None;
        }
        let now_s = self.sim_time_s as f64;
        let slowness = |id| self.skills.time_factor(&self.learning, id, task, now_s);
        Some((job, slowness(to) / slowness(helper)))
    }

    /// Advance all active timed actions by `dt_s` and execute completions
    /// atomically against the canonical engine ledgers.
    pub(super) fn step_timed_actions(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        if self.actions.active.is_empty() || dt_s <= 0.0 {
            return Ok(());
        }
        let awake_met = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let ids: Vec<String> = self.actions.active.keys().cloned().collect();
        let mut finished: Vec<ActiveTimedAction> = Vec::new();

        for id in ids {
            let Some(human) = self.humans.registry.get_human(&id) else {
                self.actions.cancel_for(&id);
                continue;
            };
            if !matches!(human.profile.status, HumanStatus::Alive) {
                self.actions.cancel_for(&id);
                continue;
            }
            // A swimmer's work is counted as they swim (`IslandLife::swim`).
            if let Some(action) = self.actions.active.get_mut(&id) {
                if let ActiveTimedActionKind::Swim { arrived, .. }
                | ActiveTimedActionKind::SwimToVessel { arrived, .. } = action.kind
                {
                    action.worked_s = (action.worked_s + dt_s).min(action.duration_s);
                    if arrived {
                        finished.extend(self.actions.active.remove(&id));
                    }
                    continue;
                }
            }
            // Out for food or water, they are not at the task.
            if !self.is_at_task(&id) {
                continue;
            }
            let body = LabourBody::from_human(human);
            // Somebody helping does their share of the other's job, and is
            // done when there is none left.
            let helping = match self.actions.active.get(&id).map(|a| &a.kind) {
                Some(ActiveTimedActionKind::LendAHand { to }) => Some(to.clone()),
                _ => None,
            };
            let mut shared_trade = None;
            if let Some(to) = helping {
                let Some((job, share)) = self.job_to_share(&id, &to) else {
                    finished.extend(self.actions.active.remove(&id));
                    continue;
                };
                shared_trade = super::accidents::Trade::of_action(&job.kind);
                if let Some(job) = self.actions.active.get_mut(&to) {
                    job.worked_s = (job.worked_s + dt_s * share).min(job.duration_s);
                }
            }
            let (met, carried_kg, done, trade) = {
                let action = self.actions.active.get_mut(&id).expect("listed");
                action.worked_s += dt_s;
                // A boat gets there when wind and water let it.
                let there = match action.kind {
                    ActiveTimedActionKind::TravelSea { arrived, .. } => Some(arrived),
                    ActiveTimedActionKind::TravelLand {
                        disembark_vessel_id: Some(_),
                        ashore: false,
                        ..
                    } => Some(false),
                    _ => None,
                };
                if there.is_some() {
                    action.worked_s = action.worked_s.min(action.duration_s);
                }
                let helping = matches!(action.kind, ActiveTimedActionKind::LendAHand { .. });
                (
                    action.met,
                    action.carried_kg,
                    !helping && there.unwrap_or(action.worked_s + 1e-9 >= action.duration_s),
                    shared_trade.or(super::accidents::Trade::of_action(&action.kind)),
                )
            };
            if let Some(trade) = trade {
                self.at_work(&id, trade, dt_s);
            }
            let extra = self
                .labour
                .energy_kcal(&body, met, dt_s)
                .map_err(IslandLifeError::Labour)?
                - self
                    .labour
                    .energy_kcal(&body, awake_met, dt_s)
                    .map_err(IslandLifeError::Labour)?;
            *self.labour_kcal.entry(id.clone()).or_insert(0.0) += extra.max(0.0);
            self.physiques
                .record(&self.physique_models, &id, met, dt_s, carried_kg);
            if let Some(h) = self.humans.registry.get_human_mut(&id) {
                h.labour_met = Some(met);
            }
            if done {
                if let Some(action) = self.actions.active.remove(&id) {
                    finished.push(action);
                }
            }
        }

        if finished.is_empty() {
            return Ok(());
        }

        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        let now_s = self.sim_time_s as f64;
        let patch = &self.placed.layout.patch;
        let cell_m = self.domain.cell_size_m(DomainLevel::Medium);
        let (estate_r0, estate_c0) = (
            (patch.origin_y_m / cell_m).round() as i32,
            (patch.origin_x_m / cell_m).round() as i32,
        );

        // Who worked on whose job, for what they learn when it is finished.
        let mut helpers: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for action in self.actions.active.values().chain(&finished) {
            if let ActiveTimedActionKind::LendAHand { to } = &action.kind {
                if action.worked_s > 0.0 {
                    let of = helpers.entry(to.clone()).or_default();
                    of.push(action.inhabitant_id.clone());
                }
            }
        }

        for action in finished {
            let id = action.inhabitant_id.clone();
            let label = action.kind.label().to_string();
            let mut amount = 0.0;

            // A job finished is one of experience for each who worked on it.
            if let Some(task) = action.kind.shared_task() {
                let work = match task {
                    Task::Building => Work::Build,
                    _ => Work::Fell,
                };
                for helper in helpers.remove(&id).unwrap_or_default() {
                    self.skills
                        .practise(&self.learning, &helper, task, 1.0, now_s);
                    self.came_of(&helper, work, WORK_DONE);
                }
            }

            match action.kind {
                ActiveTimedActionKind::LendAHand { .. } => {
                    amount = action.worked_s / 3_600.0;
                }
                ActiveTimedActionKind::TravelLand {
                    dest_row,
                    dest_col,
                    disembark_vessel_id,
                    ..
                } => {
                    if let Some(h) = self.humans.registry.get_human_mut(&id) {
                        h.set_runtime_position(GridPosition::new(dest_row as i32, dest_col as i32));
                    }
                    let in_block = (estate_r0..estate_r0 + 2).contains(&(dest_row as i32))
                        && (estate_c0..estate_c0 + 2).contains(&(dest_col as i32));
                    if in_block {
                        let center =
                            self.domain
                                .cell_center_m(DomainLevel::Medium, dest_row, dest_col);
                        self.positions.0.insert(
                            id.clone(),
                            EstatePosition {
                                space: Space::Outdoors,
                                position_m: center,
                            },
                        );
                    } else {
                        self.positions.0.remove(&id);
                    }
                    if let Some(vid) = disembark_vessel_id {
                        if let Some(v) = self.actions.vessels.get_mut(&vid) {
                            if v.operator.as_deref() == Some(&id) {
                                v.operator = None;
                            }
                        }
                    }
                    amount = 1.0;
                }
                ActiveTimedActionKind::BuildVessel {
                    dock_row,
                    dock_col,
                    structure_id,
                    wood_kg,
                } => {
                    let vid = self.actions.next_vessel_id.saturating_add(1).max(1);
                    // Made fast to the shore its builder stands on.
                    let ashore = self.standing_cell(&id, rows, cols);
                    let at_m = self.nearest_in_cell(
                        (dock_row, dock_col),
                        self.domain
                            .cell_center_m(DomainLevel::Medium, ashore.0, ashore.1),
                    );
                    self.actions.next_vessel_id = vid;
                    self.actions.vessels.insert(
                        vid,
                        Vessel {
                            id: vid,
                            structure_id,
                            owner_id: id.clone(),
                            position: (dock_row, dock_col),
                            wood_kg,
                            capacity_kg: VESSEL_CAPACITY_KG,
                            operator: None,
                            at_m: Some(at_m),
                            mooring: Mooring::Tied,
                            aboard: BTreeSet::new(),
                            swamped: false,
                        },
                    );
                    self.skills
                        .practise(&self.learning, &id, Task::Building, 1.0, now_s);
                    self.came_of(&id, Work::Build, WORK_DONE);
                    amount = wood_kg;
                }
                // The boat and its people are where they got to already.
                ActiveTimedActionKind::TravelSea { vessel_id, .. } => {
                    if let Some(v) = self.actions.vessels.get_mut(&vessel_id) {
                        if v.operator.as_deref() == Some(&id) {
                            v.operator = None;
                        }
                    }
                    amount = 1.0;
                }
                ActiveTimedActionKind::Swim { .. } | ActiveTimedActionKind::SwimToVessel { .. } => {
                    amount = 1.0
                }
                ActiveTimedActionKind::DropAnchor { vessel_id }
                | ActiveTimedActionKind::RaiseAnchor { vessel_id } => {
                    let holds = matches!(action.kind, ActiveTimedActionKind::DropAnchor { .. })
                        && self.actions.vessels.get(&vessel_id).is_some_and(|v| {
                            self.sea_depth_m(v.position) <= self.water.deepest_anchorage_m()
                        });
                    if let Some(v) = self.actions.vessels.get_mut(&vessel_id) {
                        v.operator = None;
                        // Drifted into deep water meanwhile, it finds no
                        // bottom.
                        v.mooring = if holds {
                            Mooring::Anchored
                        } else {
                            Mooring::Adrift
                        };
                        amount = 1.0;
                    }
                }
                ActiveTimedActionKind::Fish {
                    vessel_id,
                    wanted_kg,
                } => {
                    if let Some(v) = self.actions.vessels.get_mut(&vessel_id) {
                        if v.operator.as_deref() == Some(&id) {
                            v.operator = None;
                        }
                    }
                    amount = self.land_catch(&id, wanted_kg)?;
                }
                ActiveTimedActionKind::HarvestForest { kg_wanted } => {
                    let cell = self.standing_cell(&id, rows, cols);
                    let mut harvested = 0.0;
                    self.audited(|life, ledger| {
                        if let Ok(kg) = life.materials.gather_biotic(
                            Material::Wood,
                            kg_wanted,
                            &mut life.ecology,
                            cell,
                            area,
                            ledger,
                        ) {
                            harvested = kg;
                        }
                    })?;
                    if harvested > 0.0 {
                        self.society.credit_holding(&id, Material::Wood, harvested);
                        self.skills
                            .practise(&self.learning, &id, Task::Felling, 1.0, now_s);
                        self.came_of(&id, Work::Fell, WORK_DONE);
                    }
                    amount = harvested;
                }
                ActiveTimedActionKind::MinePlacer { site_id } => {
                    let models =
                        SecondaryModels::from_reference(self.labour.library()).map_err(|e| {
                            IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
                        })?;
                    if let Some(resources) = self.resources.as_mut() {
                        if let Ok(work) = resources.work_day(
                            site_id,
                            LabourTool::GoldPan,
                            false,
                            &self.labour,
                            &models,
                        ) {
                            let _ = self.materials.bank_mined(Material::Gold, work.product_kg);
                            self.society
                                .credit_holding(&id, Material::Gold, work.product_kg);
                            amount = work.product_kg;
                        }
                    }
                    self.skills
                        .practise(&self.learning, &id, Task::Panning, 1.0, now_s);
                    let outcome = if amount > 0.0 { WORK_DONE } else { -WORK_DONE };
                    self.came_of(&id, Work::Pan, outcome);
                }
                ActiveTimedActionKind::QuarryStone { kg_wanted } => {
                    if self
                        .materials
                        .bank_mined(Material::Stone, kg_wanted)
                        .is_ok()
                    {
                        self.actions.quarried_kg += kg_wanted;
                        self.society.credit_holding(&id, Material::Stone, kg_wanted);
                        amount = kg_wanted;
                    }
                    self.skills.practise(
                        &self.learning,
                        &id,
                        Task::Quarrying,
                        kg_wanted / MAX_QUARRY_STONE_KG,
                        now_s,
                    );
                }
                ActiveTimedActionKind::ProcessCharcoal { wood_kg } => {
                    self.actions.release_wood_for(&id, wood_kg);
                    let mut produced = 0.0;
                    self.audited(|life, ledger| {
                        if let Ok(char_kg) = life.materials.make_charcoal(wood_kg, ledger) {
                            produced = char_kg;
                        }
                    })?;
                    if produced > 0.0 {
                        self.society
                            .credit_holding(&id, Material::Charcoal, produced);
                    }
                    amount = produced;
                }
                ActiveTimedActionKind::ConstructStructure {
                    recipe: recipe_id,
                    row,
                    col,
                    structure_id: _,
                    wood_kg,
                } => {
                    if let Ok(placed_id) = self.economy.place_structure(
                        &id,
                        recipe_id,
                        GridPosition::new(row as i32, col as i32),
                        self.tick,
                    ) {
                        self.builders.insert(placed_id, id.clone());
                        if let Some(parcel) = self.society.parcels.get_mut(&(row, col)) {
                            parcel.structure_ids.push(placed_id);
                        }
                    }
                    self.skills
                        .practise(&self.learning, &id, Task::Building, 1.0, now_s);
                    self.came_of(&id, Work::Build, WORK_DONE);
                    amount = wood_kg;
                }
                ActiveTimedActionKind::ConsumeFood {
                    material,
                    kg_wanted,
                } => {
                    let avail = self.available_material_for(&id, material);
                    let kg = kg_wanted.min(avail);
                    let mut eaten = 0.0;
                    if kg > 0.0 {
                        self.audited(|life, ledger| {
                            if life.materials.eat(&id, material, kg, ledger).is_ok() {
                                eaten = kg;
                            }
                        })?;
                    }
                    if eaten > 0.0 {
                        self.consume_actor_material_attribution(&id, material, eaten);
                        let kgc = eaten * composition(material).carbon_per_kg;
                        let owed = self.respired_since_meal.get(&id).copied().unwrap_or(0.0);
                        self.feed_body(&id, kgc, owed);
                        self.water_from_food(&id, material, eaten);
                        self.respired_since_meal
                            .insert(id.clone(), (owed - kgc).max(0.0));
                    }
                    amount = eaten;
                }
                ActiveTimedActionKind::ConsumeWater { kg_wanted } => {
                    let stands = self.standing_cell(&id, rows, cols);
                    let mut drunk = 0.0;
                    self.audited(|life, ledger| {
                        let mut remaining = kg_wanted;
                        if life.is_at_home(&id, stands) && life.materials.is_registered(&id) {
                            if let Some(tank) = life.household_water.as_mut() {
                                let from_tank = tank.draw(remaining);
                                if from_tank > 0.0 && life.materials.drink(&id, from_tank).is_ok() {
                                    let _ = life.materials.lose_water(
                                        &id,
                                        from_tank,
                                        EXCRETION_TO_SOIL_FRACTION,
                                        &mut life.physical.hydrology,
                                        stands,
                                        area,
                                        ledger,
                                    );
                                    drunk += from_tank;
                                    remaining = (remaining - from_tank).max(0.0);
                                }
                            }
                        }
                        if remaining > 0.0 && life.materials.is_registered(&id) {
                            let gathered = life
                                .materials
                                .gather_water(
                                    remaining,
                                    &mut life.physical.hydrology,
                                    stands,
                                    area,
                                    ledger,
                                )
                                .or_else(|_| {
                                    life.materials.gather_soil_water(
                                        remaining,
                                        &mut life.physical.hydrology,
                                        stands,
                                        area,
                                        ledger,
                                    )
                                })
                                .unwrap_or_else(|_| {
                                    life.materials.stock_kg(Material::Water).min(remaining)
                                });
                            if gathered > 0.0 && life.materials.drink(&id, gathered).is_ok() {
                                let _ = life.materials.lose_water(
                                    &id,
                                    gathered,
                                    EXCRETION_TO_SOIL_FRACTION,
                                    &mut life.physical.hydrology,
                                    stands,
                                    area,
                                    ledger,
                                );
                                drunk += gathered;
                            }
                        }
                    })?;
                    if drunk > 0.0 {
                        *self.water_drunk_kg.entry(id.clone()).or_insert(0.0) += drunk;
                        let owed = self.lost_since_drink.get(&id).copied().unwrap_or(0.0);
                        self.water_body(&id, drunk, owed);
                        self.lost_since_drink
                            .insert(id.clone(), (owed - drunk).max(0.0));
                    }
                    amount = drunk;
                }
                ActiveTimedActionKind::WorkEnterpriseShift { enterprise, hours } => {
                    let pay = PayReference::from_reference(self.labour.library()).map_err(|e| {
                        IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
                    })?;
                    if let Some(economy) = self.money.as_mut() {
                        if let Some(ent) = economy
                            .enterprises
                            .iter_mut()
                            .find(|e| e.name == enterprise)
                        {
                            let _ = ent.record_hours(&pay, &id, hours);
                        }
                    }
                    amount = hours;
                }
                ActiveTimedActionKind::ProcessPayroll { enterprise } => {
                    amount = self.pay_staff(&enterprise, &id, action.duration_s)? as f64;
                }
                ActiveTimedActionKind::SeeDoctor => {
                    amount = self.finish_consultation(&id)? as f64;
                }
                ActiveTimedActionKind::BuyGas => {
                    amount = self.buy_gas(&id)? as f64;
                }
                ActiveTimedActionKind::BuyHome => {
                    amount = self.buy_home(&id)? as f64;
                }
                ActiveTimedActionKind::DocumentArrears => {
                    amount = self.document_arrears(&id) as f64;
                }
                ActiveTimedActionKind::EvictTenant { house_label } => {
                    amount = f64::from(u8::from(self.evict(&id, &house_label)));
                }
            }

            self.actions.record_completed(CompletedTimedAction {
                tick: self.tick,
                inhabitant_id: id,
                provider: action.provider,
                kind_label: label,
                amount,
            });
        }

        // Reconcile estate position if a human was moved onto the estate block.
        let _ = (WATER_KG_PER_KCAL, medium_cell_of);
        Ok(())
    }

    /// Advance coastal fishery Schaefer regeneration on the 6-hourly ecology cadence.
    pub(super) fn regenerate_coastal_fishery(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let Some(fishery) = self.actions.fishery.as_mut() else {
            return Ok(());
        };
        if dt_s <= 0.0 {
            return Ok(());
        }
        let model = FisheryModel::from_reference(self.labour.library())
            .map_err(|e| IslandLifeError::Audit(format!("fishery model: {e:?}")))?;
        let total_dt = fishery.pending_regen_dt_s + dt_s;
        match fishery.stock.fish(&model, 0.0, total_dt) {
            Ok(_) => {
                fishery.pending_regen_dt_s = 0.0;
                Ok(())
            }
            Err(
                FisheryError::BiomassIncrementUnrepresentable
                | FisheryError::BiomassRemainderUnrepresentable
                | FisheryError::UnrepresentableGrowth,
            ) => {
                fishery.pending_regen_dt_s = total_dt;
                Ok(())
            }
            Err(e) => Err(IslandLifeError::Audit(e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timed_action_state_is_empty_by_default() {
        let state = TimedActionState::default();
        assert!(state.is_empty());
        assert!(!state.has_active("Gem-D"));
    }
}
