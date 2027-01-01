//! The island's living world, integrated (Phase 3 Task 9).
//!
//! One struct bundles every Phase 1-3 system and steps them together at the
//! plan's cadences, calling the step functions directly (Phase 4's scheduler
//! will replace the loop):
//!
//! - every **60 s**: the founders (`step_regional_humans`);
//! - every **hour**: the physical world (`RegionalPhysicalState::step`), each
//!   founder's respiration, and the estate's electricity;
//! - every **6 hours**: the ecology and the estate patch's vegetation, and
//!   the households' food and water (gathered from the cell, eaten and
//!   drunk through the material ledger).
//!
//! Every household step is audited: the ledger's net flow into
//! `MaterialCarbon`, `HumanCarbon` and `MaterialWater` must equal the change
//! in those stocks, or the step fails.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use mk_core::canon::CanonLocked;
use mk_core::flux::{FluxKind, Ledger, Reservoir};
use mk_core::rng::RngRegistry;
use mk_island::{
    DomainLevel, IslandDomain, IslandDomainError, IslandScenario, IslandScenarioError,
};

use super::accidents::{Accident, AccidentModel, Trade};
use super::apprentices::Apprentices;
use super::ecology::{RegionalEcologyError, RegionalEcologyState};
use super::economy::enterprise::{Enterprise, PayReference};
use super::economy::island::{IslandEconomy, IslandEconomyError, PETROLEUM};
use super::economy::market::Tariffs;
use super::economy::money::FinanceReference;
use super::energy::{solar_output_kw, EstateEnergy, FuelKind, ROOM_LIGHT_LUX};
use super::estate_layout::{Space, SpaceId};
use super::feeding::FeedingModel;
use super::household_water::{
    installed_capacity_kg, storage_needed_kg, HouseholdWater, HouseholdWaterSpec,
};
use super::human_store::{open_run, HumanStore, HumanStoreError, RunId};
use super::humans::{
    bootstrap_regional_humans, settle_in_town, HumanEstatePositions, Newcomer,
    RegionalHumanContext, RegionalHumanError,
};
use super::hydrology::discharge_m3_s;
use super::illness::{Illness, IllnessModel};
use super::industry::chain::{ChainModels, IndustryChain};
use super::industry::refinery::Product;
use super::labour::{LabourBody, LabourError, LabourTable, LabourTool};
use super::local_vegetation::{seed_local_vegetation, LocalVegetationError, LocalVegetationPatch};
use super::materials::{
    cells_around, composition, water_search_cells, Material, MaterialError, MaterialLedger,
};
use super::physical::{RegionalPhysicalError, RegionalPhysicalState};
use super::property::{place_regional_estate, town_site, PlaceEstateError, PlacedEstate};
use super::scheduler::IslandScheduler;
use super::skills::{LearningRates, Skills, Task};
use super::timber::{self, HaulJob, HaulTask};
use super::town;
use super::wildfire::{WildfireModel, Wildfires};
use super::wood_burner::{WoodBurner, WoodBurnerSpec};
use crate::humans::feelings;
use crate::humans::lifecycle::WALKING_MET;

/// What a finished job teaches the one who did it: it went as planned.
/// R14's structure, not a measured rate.
pub(super) const WORK_DONE: f64 = 0.5;
use crate::humans::HumanSystem;
use crate::resource_economy::ResourceEconomyState;
use crate::topology::GridTopology;

/// What a founder at home is doing, as the reference packs' activity names.
/// A sleeping body burns measurably less than a waking one (Compendium of
/// Physical Activities: sleeping 0.9-1.0 MET against 1.0-1.3 sitting
/// quietly), and the circadian clock already knows which of the two this
/// human is doing, so the tick asks it rather than assuming one rate all
/// day. On a 36-hour day that difference is not academic: how long a person
/// sleeps depends on whether they are in a house they can darken (D23), and
/// expenditure has to follow it.
const ASLEEP_ACTIVITY: &str = "sleeping";
pub(super) const AWAKE_AT_HOME_ACTIVITY: &str = "sitting_quietly";
/// The Compendium activity a forager works at (R3).
const FORAGING_ACTIVITY: &str = "foraging_with_pack";

/// Water an adult turns over per kcal they spend: 1 mL/kcal under average
/// conditions (National Research Council 1989, *Recommended Dietary
/// Allowances*, 10th ed., ch. 11). It is taken of what they burn at rest;
/// what they sweat is counted by itself ([`crate::humans::heat`]). Together
/// they are what the next drink has to put back.
pub const WATER_KG_PER_KCAL: f64 = 0.001;
/// Sitting still, by the definition of the MET.
const RESTING_MET: f64 = 1.0;
/// Children younger than this stay with their mother: they do not choose
/// where to go (they are carried, then toddle behind her).
const DEPENDENT_AGE_YEARS: f64 = crate::humans::lifecycle::FED_BY_HAND_YEARS;
/// How far from where they stand a person looks for plants to eat (cells).
const FORAGE_RADIUS_CELLS: usize = 1;
/// Somebody's id, cell and, on the estate, room.
type StandsAt = (
    String,
    crate::humans::GridPosition,
    Option<super::humans::EstatePosition>,
);
/// How far from where they stand a person looks for liquid water (cells).
const WATER_RADIUS_CELLS: usize = 2;
/// Within this many cells of the household's stream a person also uses it (cells).
const HOME_RANGE_CELLS: usize = 3;
/// The random stream for which way someone goes to look for food ("LOOK").
const LOOKING_EPOCH: u32 = 0x4C4F_4F4B;
/// Hunger at which someone gathering eats of what they have picked, and
/// someone at home stops waiting for whoever is out: a third of their
/// glycogen is gone, about eight hours of an ordinary day. A choice, not a
/// measurement.
pub(super) const HUNGRY: f64 = 1.0 / 3.0;

/// Meals in a day's food, for counting what a forager has practised.
pub(super) const MEALS_A_DAY: f64 = 3.0;

/// More growers than this and something is wrong with the figures.
const MOST_GROWERS: u32 = 100;

/// Days of the household's food left in its store at which whoever has just
/// eaten goes out for more: a gathering trip for a day's food takes most of
/// a day's waking hours, and the others eat meanwhile. A choice, not a
/// measurement.
const STORE_LOW_DAYS: f64 = 0.5;

/// Ignore sub-nanogram carbon remainders after a completed meal. Below this
/// scale, binary64 subtraction can leave a positive balance that cannot
/// produce a representable body/material transfer or a meaningful shortfall.
const FOOD_NEED_ROUNDING_EPSILON_KGC: f64 = 1.0e-12;

/// A pot with no more than this in it is empty (kg, or kg C): rounding can
/// leave less than the material ledger can hand out, and whoever waited to
/// eat it would sit there until they starved. A choice.
pub(super) const EMPTY_POT_KG: f64 = 1.0e-9;

/// Wall-clock time spent in each major part of the island step. Runtime-only
/// instrumentation: never hashed, saved or read by the simulation.
#[derive(Debug, Clone, Copy, Default)]
pub struct SubsystemTimings {
    /// Human substeps run.
    pub substeps: u64,
    /// The people: movement, needs, cognition, estate interaction (every substep).
    pub humans: std::time::Duration,
    /// Burying the dead, children following mothers and newborn adoption
    /// (every substep).
    pub households: std::time::Duration,
    /// Weather, ocean, tides, insolation, hydrology step and the estate energy and respiration (hourly).
    pub physics_hourly: std::time::Duration,
    /// Ecology, vegetation and grazers (six-hourly).
    pub ecology_six_hourly: std::time::Duration,
    /// Per-human folder writes (store cadence).
    pub human_store: std::time::Duration,
}

/// A child's mother, from its birth record.
/// The father the runtime recorded at `human`'s birth, if it recorded one.
fn father_of(human: &crate::humans::HumanBeing) -> Option<String> {
    human
        .profile
        .canonical_schema
        .as_ref()
        .and_then(|s| {
            s.reproductive_systems
                .genetics_system
                .birth_records
                .last()
                .map(|r| r.father_id.clone())
        })
        .filter(|f| !f.is_empty())
}

/// How `human` came to be, as their birth record names it.
fn birth_id_of(human: &crate::humans::HumanBeing) -> Option<String> {
    human.profile.canonical_schema.as_ref().and_then(|s| {
        s.reproductive_systems
            .genetics_system
            .birth_records
            .last()
            .map(|r| r.birth_id.clone())
    })
}

pub(super) fn mother_of(human: &crate::humans::HumanBeing) -> Option<String> {
    human
        .profile
        .canonical_schema
        .as_ref()
        .and_then(|s| {
            s.reproductive_systems
                .genetics_system
                .birth_records
                .last()
                .map(|r| r.mother_id.clone())
        })
        .filter(|m| !m.is_empty())
}

/// Share of the body's water loss that is excretion to the soil.
pub(super) const EXCRETION_TO_SOIL_FRACTION: f64 = 0.6;

#[derive(Debug)]
pub enum IslandLifeError {
    Physical(RegionalPhysicalError),
    Ecology(RegionalEcologyError),
    Estate(PlaceEstateError),
    Vegetation(LocalVegetationError),
    Human(RegionalHumanError),
    Labour(LabourError),
    /// A household step's carbon, oxygen or water stocks did not close.
    Audit(String),
    /// A snapshot written by a format this build does not know. Guessing at
    /// an unknown layout would quietly restore the wrong island.
    SnapshotVersion(u32),
    /// A snapshot's scenario profile no longer describes a valid domain.
    Domain(IslandDomainError),
    /// A snapshot's scenario is not one this build can run: a format version
    /// it does not know, or cadences and estate settings outside their
    /// bounds.
    Scenario(IslandScenarioError),
    /// The deep-time spin-up could not run or its cache could not be used.
    DeepTime(super::deep_time::DeepTimeError),
    /// The money did not balance, or a business could not pay out.
    Economy(IslandEconomyError),
    /// The learning pack is missing or out of bounds (R11).
    Skills(super::skills::SkillsError),
    /// The food/timber estate failed to step or check conservation.
    FoodTimber(super::industry::food_timber_estate::EstateError),
    /// A required reference pack entry was missing.
    MissingReference(String),
    /// An external embodiment binding or snapshot invariant failed.
    Embodiment(super::embodiment::EmbodimentError),
    /// A shared timed action or snapshot invariant failed.
    TimedAction(super::actions::TimedActionError),
    /// A shared society ledger or snapshot invariant failed.
    Society(super::society::SocietyError),
    /// A social lifecycle, consent, or estate settlement invariant failed.
    SocialLifecycle(super::social_lifecycle::SocialLifecycleError),
}

impl std::fmt::Display for IslandLifeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for IslandLifeError {}

/// Shortfalls the households met: nothing to harvest, a dry cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortfalls {
    pub food: u64,
    pub water: u64,
    /// Trips to the town's stall that found it sold out. Whoever made one
    /// looks for food elsewhere, and is counted in `food` if there is none.
    #[serde(default)]
    pub sold_out: u64,
}

/// A walk to water (realism programme R1b): out to `source` at the packs'
/// pace, a drink there, and, from home with the house's jerrycans, back
/// carrying `carry_kg` for the tank. Someone who sets out for water keeps
/// going until they get there and back: the upstream needs model counts a
/// person hydrated as soon as they choose to drink, so waiting for that
/// choice to persist would strand them halfway (D42).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaterTrip {
    pub source: (usize, usize),
    /// Seconds out to the source, and back home (0 for a trip that ends
    /// at the water).
    pub out_s: f64,
    pub back_s: f64,
    pub worked_s: f64,
    /// Water to bring home for the tank (kg); 0 when not going home.
    pub carry_kg: f64,
    pub reached: bool,
    /// The empty jerrycans' own mass (kg), carried both ways when water
    /// is fetched for the tank. 0 in a trip saved before it was kept.
    #[serde(default)]
    pub cans_kg: f64,
}

/// The longest anyone picks for on one trip away from home: a day's light.
/// A choice.
const LONGEST_PICKING_S: f64 = 43_200.0;

/// A meal being gathered (realism programme R3): the walk to `cell`, the
/// hours of picking and preparing there at the pack's return rate for the
/// food energy owed when they set out, and, for someone who set out from
/// home, the walk back. The meal is eaten when the work is done, or as they
/// pick once they are hungry ([`HUNGRY`]). Nobody walks or picks asleep.
/// Someone away from home keeps moving as they gather, so their
/// meal comes from the plants around wherever they are when it is done.
/// Like a water trip, it is seen through once begun.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForageTrip {
    pub cell: (usize, usize),
    /// Plant carbon to bring in (kg C): the meal owed at the start.
    pub kgc: f64,
    /// Seconds walking to the cell, gathering, and walking home (0 for a
    /// trip that ends at the food).
    pub out_s: f64,
    pub forage_s: f64,
    pub back_s: f64,
    pub worked_s: f64,
    /// A trip from home gathers for the household and carries it back to
    /// the store (R3, R2): the food's mass (kg) on the way home.
    #[serde(default)]
    pub from_home: bool,
    #[serde(default)]
    pub load_kg: f64,
    /// Plant carbon they have picked and already eaten (kg C).
    #[serde(default)]
    pub eaten_kgc: f64,
    /// They have stopped picking to eat.
    #[serde(default)]
    pub eating: bool,
    /// They are going to the stall for `load_kg` of food, not gathering
    /// (`regional::stall`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub buying: bool,
    /// They know of no food in reach and are going to look for some.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub looking: bool,
}

/// A tree a founder is felling: which, and the seconds of work put in.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FellingJob {
    pub tree_id: u64,
    pub worked_s: f64,
}

/// A placer a founder is panning (D9): the walk there and back and the
/// packs' working day at the pan, as one job that resumes where it was
/// left if the founder stops to do something else.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MiningJob {
    pub site_id: u32,
    /// Seconds of walking each way, set when the job was planned.
    pub walk_s: f64,
    pub worked_s: f64,
}

/// The shed tool a founder pans with.
pub const PANNING_TOOL: &str = "Gold Pan";

/// The firewood shed the founders build beside the house (D9 and R5; the
/// owner's choice of first building, 2026-10-14). The estate itself stood
/// before the scenario began (D60); this is the first thing built in it.
/// Its timber leaves the store when work begins and stands as a structure;
/// the job is done when the builders' hours reach the packs' labour for its
/// floor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShedBuild {
    pub structure_id: u64,
    pub floor_m2: f64,
    /// Air-dry wood in its frame (kg).
    pub wood_kg: f64,
    /// Person-seconds the frame takes, and those worked so far.
    pub labour_s: f64,
    pub worked_s: f64,
}

impl ShedBuild {
    pub fn is_finished(&self) -> bool {
        self.worked_s >= self.labour_s
    }
}

/// The power tool the shed is framed with: the estate's circular saw,
/// which draws on the estate's electricity (D13) while anyone builds.
pub const BUILDING_SAW: &str = "Circular Saw";

/// The shed tool a founder fells with alone: the estate's axe, at the
/// felling pack's steel-axe times.
pub const FELLING_TOOL: &str = "Felling Axe";
/// The shed tool two founders fell with together, one at each end: the
/// estate's crosscut saw, at the felling pack's two-person times.
pub const FELLING_SAW: &str = "Crosscut Saw";
/// The estate's road vehicle that carries cut timber: the ute.
pub const HAUL_UTE: &str = "Ford Raptor 4x4 Ute";
/// The estate's machine that lifts whole logs: the excavator.
pub const HAUL_EXCAVATOR: &str = "30-Ton Excavator (CAT 330)";

/// The snapshot format. A snapshot written by another version is refused
/// rather than guessed at.
// Version 1 predates the household heating-state replacement. Reject it
// rather than silently treating old heating data as the current model.
pub const ISLAND_SNAPSHOT_VERSION: u32 = 2;

/// An island's whole persisted state. See [`IslandLife::snapshot`] for what
/// is deliberately absent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IslandLifeSnapshot {
    pub version: u32,
    pub scenario: IslandScenario,
    pub physical: RegionalPhysicalState,
    pub ecology: RegionalEcologyState,
    pub placed: PlacedEstate,
    pub vegetation: LocalVegetationPatch,
    pub humans: HumanSystem,
    pub positions: HumanEstatePositions,
    pub energy: EstateEnergy,
    pub materials: MaterialLedger,
    pub economy: ResourceEconomyState,
    pub scheduler: IslandScheduler,
    pub rng: RngRegistry,
    pub sim_time_s: u64,
    pub tick: u64,
    pub audits_closed: u64,
    pub shortfalls: Shortfalls,
    pub respired_since_meal: BTreeMap<String, f64>,
    #[serde(default)]
    pub lost_since_drink: BTreeMap<String, f64>,
    #[serde(default)]
    pub felling: BTreeMap<String, FellingJob>,
    #[serde(default)]
    pub resources: Option<super::resources::IslandResources>,
    #[serde(default)]
    pub mining: BTreeMap<String, MiningJob>,
    #[serde(default)]
    pub firewood_shed: Option<ShedBuild>,
    /// Everybody hurt at work so far.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accidents: Vec<Accident>,
    #[serde(default, skip_serializing_if = "Illness::is_none")]
    pub illness: Illness,
    #[serde(default, skip_serializing_if = "Wildfires::is_none")]
    pub wildfires: Wildfires,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub milk_from_s: BTreeMap<String, f64>,
    #[serde(default)]
    pub split_wood_kg: f64,
    #[serde(default)]
    pub hauling: BTreeMap<String, HaulJob>,
    #[serde(default)]
    pub labour_kcal: BTreeMap<String, f64>,
    #[serde(default)]
    pub skills: Skills,
    #[serde(default)]
    pub physiques: super::physique::Physiques,
    #[serde(default)]
    pub wills: super::choice::Wills,
    #[serde(default)]
    pub water_drunk_kg: BTreeMap<String, f64>,
    pub sleep_seconds: BTreeMap<String, (f64, f64)>,
    pub food_cell: (usize, usize),
    pub water_cell: Option<(usize, usize)>,
    /// The house's roof and rainwater tank. `None` in an island saved
    /// before the house had one; restoring installs it.
    #[serde(default)]
    pub household_water: Option<HouseholdWater>,
    #[serde(default)]
    pub water_trips: BTreeMap<String, WaterTrip>,
    #[serde(default)]
    pub wood_burner: Option<WoodBurner>,
    #[serde(default)]
    pub foraging: BTreeMap<String, ForageTrip>,
    /// Who has sat down at home to a meal they have not finished.
    #[serde(default)]
    pub at_table: BTreeSet<String>,
    /// Who built which structure. Absent from older islands, where a
    /// structure shelters anybody.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub builders: BTreeMap<u64, String>,
    /// Who is learning to doctor, nurse or teach.
    #[serde(default, skip_serializing_if = "Apprentices::is_empty")]
    pub apprentices: Apprentices,
    /// Where each person knows of food and water (R6). Empty in an island
    /// saved before anyone remembered places: they learn by looking.
    #[serde(default)]
    pub known_places: super::place_memory::PlaceMemory,
    #[serde(default)]
    pub industry: Option<IndustryChain>,
    /// The town's medium cell (Task 8); none on an island without one yet.
    #[serde(default)]
    pub town_cell: Option<(usize, usize)>,
    /// Who lives in the town rather than the founders' house.
    #[serde(default)]
    pub townsfolk: std::collections::BTreeSet<String>,
    #[serde(default)]
    pub money: Option<IslandEconomy>,
    /// Opt-in food and timber enterprise chain (Task 7b).
    #[serde(default)]
    pub food_timber: Option<super::industry::food_timber_estate::FoodTimberEstate>,
    /// The potato garden behind the town's stall; none on an island whose
    /// town was founded before it had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stall: Option<super::stall::Stall>,
    /// The town's homes and its power; none on an island saved before it had
    /// them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub housing: Option<super::housing::TownHousing>,
    /// Opt-in mass-based personal inventories per human (R2).
    #[serde(default)]
    pub inventories: BTreeMap<String, super::inventory::PersonalInventory>,
    /// Opt-in wetback hot-water cylinder (R4).
    #[serde(default)]
    pub hot_water: Option<super::wood_burner::HotWaterCylinder>,
    /// Opt-in D31 soil-nutrient limitation baseline.
    #[serde(default)]
    pub soil_nutrients: Option<super::soil::SoilNutrientState>,
    /// Opt-in detached staff cottages placed on the estate.
    #[serde(default)]
    pub staff_cottages: Vec<super::estate_layout::StaffCottage>,
    /// Opt-in hydro plant wear/overhaul/flood states matching `energy.hydro`.
    #[serde(default)]
    pub hydro_plant_states: Vec<super::industry::hydro::HydroPlantState>,
    /// Opt-in D3 diurnal sea/land breeze and katabatic wind configuration.
    #[serde(default)]
    pub diurnal_wind: Option<super::weather::DiurnalWindConfig>,
    /// External cognition-provider embodiment bindings (Hybrid Gate 2).
    #[serde(default)]
    pub embodiments: super::embodiment::EmbodimentRegistry,
    /// Shared timed actions, vessels, and coastal fishery (Hybrid Gate 3).
    #[serde(default)]
    pub actions: super::actions::TimedActionState,
    /// Shared society ledger, contracts, parcels, and enterprises (Hybrid Gate 4).
    #[serde(default)]
    pub society: super::society::SocietyState,
    /// Shared adult courtship, consent, lineage & estate settlement (Hybrid Gate 5).
    #[serde(default)]
    pub social_lifecycle: super::social_lifecycle::SocialLifecycleState,
    /// Which of the commands recorded at `tick` this state already holds.
    /// `None` in an island saved before the save said so. See
    /// [`IslandLife::recover_commands`].
    #[serde(default)]
    pub commands_at_tick: Option<CommandsAtTick>,
}

/// How far through one tick's commands a save was taken. Every command of
/// an earlier tick is in the save and none of a later tick is; at the saved
/// tick itself only this can say, because a paused island takes commands
/// without its clock moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandsAtTick {
    /// Sequence of the last command applied at the saved tick, if any was.
    pub last_sequence: Option<u64>,
}

pub struct IslandLife {
    pub canon: Arc<CanonLocked>,
    pub domain: IslandDomain,
    pub scenario: IslandScenario,
    pub physical: RegionalPhysicalState,
    pub ecology: RegionalEcologyState,
    pub placed: PlacedEstate,
    pub vegetation: LocalVegetationPatch,
    pub humans: HumanSystem,
    pub positions: HumanEstatePositions,
    pub energy: EstateEnergy,
    pub materials: MaterialLedger,
    pub economy: ResourceEconomyState,
    pub sim_time_s: u64,
    pub tick: u64,
    pub audits_closed: u64,
    /// Hourly audits of the island's soil and standing water (D29), and
    /// what they are measured against: the stocks when the last one closed
    /// and every water flow booked since. Neither is kept in a snapshot: a
    /// restored island opens a new window at its first hour.
    pub water_audits_closed: u64,
    water_window: WaterWindow,
    pub shortfalls: Shortfalls,
    /// Carbon each founder has respired since their last meal (kg), which is
    /// what the next meal has to put back.
    pub(super) respired_since_meal: BTreeMap<String, f64>,
    /// Water each founder has lost since their last drink (kg), which is
    /// what the next drink has to put back.
    pub(super) lost_since_drink: BTreeMap<String, f64>,
    /// The tree each founder is felling and how long they have worked at
    /// it: felling a stem takes the felling pack's time, across as many
    /// steps as that is, and a founder who stops comes back to the same
    /// tree.
    felling: BTreeMap<String, FellingJob>,
    /// The island's mineral sites, as surveyed and as worked since
    /// (`regional::resources`).
    pub resources: Option<super::resources::IslandResources>,
    /// The placer each founder is panning and how long they have been at
    /// it, walks included (D9).
    mining: BTreeMap<String, MiningJob>,
    /// Everybody hurt at work so far.
    pub accidents: Vec<Accident>,
    pub(super) accident_model: AccidentModel,
    /// Who is ill, and what medicine is gone.
    pub illness: Illness,
    pub illness_model: IllnessModel,
    /// The fires burning in the wild, and what fire has done.
    pub wildfires: Wildfires,
    pub(super) wildfire_model: WildfireModel,
    /// When each nursing mother began to make the milk she has now (s).
    pub(super) milk_from_s: BTreeMap<String, f64>,
    pub(super) feeding_model: FeedingModel,
    /// Who worked at what for how long (s) this step, until
    /// `accidents_step` reads it.
    pub(super) work_done: Vec<(String, Trade, f64)>,
    /// The firewood shed, once its building has begun (D9, R5).
    pub firewood_shed: Option<ShedBuild>,
    /// How much of the store's air-dry wood has been split into firewood
    /// (kg, D63): the cooking fire burns only this.
    pub split_wood_kg: f64,
    /// The log each founder is moving to the store and the tasks they
    /// still have to do (`regional::timber`).
    hauling: BTreeMap<String, HaulJob>,
    /// Energy (kcal) each founder's labour has cost since their respiration
    /// was last charged, above what the same time awake at home costs.
    pub(super) labour_kcal: BTreeMap<String, f64>,
    /// What every person has learnt by doing (R11): each task they have
    /// done, how much, and when they last did it.
    pub skills: Skills,
    /// Every living person's genome and trained body (R12, R13).
    pub physiques: super::physique::Physiques,
    pub(super) physique_models: super::physique::PhysiqueModels,
    pub(super) water: super::at_sea::WaterModel,
    /// Each person's own mind about work (R14).
    pub wills: super::choice::Wills,
    /// Water each founder has drunk since the island began (kg): the record
    /// the intake checks read.
    pub water_drunk_kg: BTreeMap<String, f64>,
    /// Seconds each founder has spent asleep and awake since their
    /// respiration was last charged. The sleep state can turn over at any
    /// human substep, so sampling it once an hour would charge a whole hour
    /// at whichever state happened to be current at the end of it.
    sleep_seconds: BTreeMap<String, (f64, f64)>,
    pub scheduler: IslandScheduler,
    pub(super) labour: LabourTable,
    /// How fast people learn a task and forget it (R11).
    pub(super) learning: LearningRates,
    /// The world's keyed streams. Readable because creating a person in the
    /// world draws from them (`create_human`), and a creation keyed on
    /// anything else would not replay.
    pub(crate) rng: RngRegistry,
    /// A real bridge to the outside, when an operator attached one.
    ///
    /// Like the folders and the replay log, it is not in the snapshot and
    /// not in the state digest -- but unlike them it is not merely a
    /// record, and the difference matters. With one attached, a human may
    /// reach the real internet, and what comes back is not reproducible.
    /// That is the whole point of the feature and the whole reason it is
    /// opt-in: an island that did it would stop being an island two runs
    /// of which agree.
    ///
    /// `replay` and `inspect` never attach one, so a log replays the same
    /// way whether or not a live human sent real email in the run that
    /// produced it. A search's *results* enter only through this bridge;
    /// nothing else in the island can see out.
    computer_bridge: Option<crate::humans::computer_bridge::ComputerBridgeHandle>,
    /// This run's folder tree, once somebody asks for one. Records rather
    /// than state: it is absent from the snapshot and from the state digest,
    /// and an island with one behaves exactly like an island without.
    human_store: Option<HumanStore>,
    /// Everything that has reached this island from outside, in order.
    ///
    /// A record rather than state, like the folders: it is not hashed and
    /// not snapshotted, because it describes how the island got here rather
    /// than where it is. The runner writes it beside a snapshot, and
    /// `replay::replay_island` turns it back into this island.
    pub(super) replay_log: super::replay::IslandReplayLog,
    /// Highest applied replay sequence for each tick. Runtime-only: the log is
    /// exposed read-only, so this index stays in sync without rescanning history.
    /// Absent from the canonical state digest; a snapshot keeps only the saved
    /// tick's entry ([`CommandsAtTick`]).
    pub(super) replay_sequence_by_tick: BTreeMap<u64, u64>,
    /// The tick this island was restored at, when its save could not say
    /// which of that tick's commands it holds.
    pub(super) commands_unknown_at: Option<u64>,
    /// Where the step time goes (runtime-only; not hashed or saved).
    pub timings: SubsystemTimings,
    food_cell: (usize, usize),
    pub water_cell: Option<(usize, usize)>,
    /// The house's roof and rainwater tank (realism programme R1).
    pub household_water: Option<HouseholdWater>,
    /// Who is walking to water, or home with it (realism programme R1b).
    pub water_trips: BTreeMap<String, WaterTrip>,
    /// External cognition-provider embodiment bindings (Hybrid Gate 2).
    pub embodiments: super::embodiment::EmbodimentRegistry,
    /// Shared timed actions, vessels, and coastal fishery (Hybrid Gate 3).
    pub actions: super::actions::TimedActionState,
    /// Shared society ledger, contracts, parcels, and enterprises (Hybrid Gate 4).
    pub society: super::society::SocietyState,
    /// Shared adult courtship, consent, lineage & estate settlement (Hybrid Gate 5).
    pub social_lifecycle: super::social_lifecycle::SocialLifecycleState,
    /// The house's log burner with its wetback (realism programme R4, D59).
    pub wood_burner: Option<WoodBurner>,
    /// Who is out gathering their next meal (realism programme R3).
    pub foraging: BTreeMap<String, ForageTrip>,
    pub at_table: BTreeSet<String>,
    /// Who built which structure (D92).
    pub builders: BTreeMap<u64, String>,
    /// Who is learning to doctor, nurse or teach.
    pub apprentices: Apprentices,
    /// Who has eaten this step and has yet to drink with it: empty between
    /// steps, so it is not saved.
    pub(super) ate: BTreeSet<String>,
    /// Where each person knows of food and water (realism programme R6).
    pub known_places: super::place_memory::PlaceMemory,
    /// The oil fields and the refinery, run as one plant (Phase 4b Task 4,
    /// D58), and the models they run on (read from the reference packs, so
    /// not saved).
    pub industry: Option<IndustryChain>,
    chain_models: Option<ChainModels>,
    /// Where the town stands (Task 8), once founded.
    pub town_cell: Option<(usize, usize)>,
    /// Who lives in the town rather than the founders' house.
    pub townsfolk: std::collections::BTreeSet<String>,
    /// The founders' money, the bank and the businesses (Phase 4b Task 7,
    /// D61, D62).
    pub money: Option<IslandEconomy>,
    /// Opt-in food and timber enterprise chain (Task 7b).
    pub food_timber: Option<super::industry::food_timber_estate::FoodTimberEstate>,
    /// Cached reference models for `food_timber`.
    enterprise_models: Option<super::industry::food_timber_estate::EnterpriseModels>,
    /// The potato garden behind the town's stall.
    pub stall: Option<super::stall::Stall>,
    /// The town's homes, their bills and the plant that powers them.
    pub housing: Option<super::housing::TownHousing>,
    /// The stall's reference models and prices (read from the packs, not saved).
    pub(super) stall_models: Option<super::stall::StallModels>,
    /// Opt-in mass-based personal inventories per human (R2).
    pub inventories: BTreeMap<String, super::inventory::PersonalInventory>,
    /// Opt-in wetback hot-water cylinder (R4).
    pub hot_water: Option<super::wood_burner::HotWaterCylinder>,
    /// Opt-in D31 soil-nutrient limitation baseline.
    pub soil_nutrients: Option<super::soil::SoilNutrientState>,
    /// Opt-in detached staff cottages placed on the estate.
    pub staff_cottages: Vec<super::estate_layout::StaffCottage>,
    /// Opt-in hydro plant wear/overhaul/flood states matching `energy.hydro`.
    pub hydro_plant_states: Vec<super::industry::hydro::HydroPlantState>,
    /// Opt-in D3 diurnal sea/land breeze and katabatic wind configuration.
    pub diurnal_wind: Option<super::weather::DiurnalWindConfig>,
    /// Sourced prices, loaded with the books.
    pub(super) tariffs: Option<Tariffs>,
    topology: GridTopology,
    /// How the living world was spun up before the founders arrived, when
    /// this island was bootstrapped rather than restored (a record, not
    /// state: not hashed and not snapshotted).
    pub spin_up: Option<super::deep_time::SpinUpReport>,
}

/// RothC's parameters and every cell's year-average temperature modifier
/// `a`, from the reference packs and the cell's climatology.
fn soil_for(
    domain: &IslandDomain,
    physical: &RegionalPhysicalState,
    ecology: &RegionalEcologyState,
    labour: &LabourTable,
) -> Result<(super::soil::RothC, Vec<f64>), IslandLifeError> {
    let params = super::soil::RothC::from_reference(labour.library())
        .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?;
    let (rows, cols) = (
        domain.rows(DomainLevel::Medium),
        domain.cols(DomainLevel::Medium),
    );
    let mut factor = vec![0.0; rows * cols];
    for (i, f) in factor.iter_mut().enumerate() {
        if params
            .plant_dpm_share(ecology.biome_grid.data()[i])
            .is_none()
        {
            continue;
        }
        let year = super::ecology::cell_year(domain, physical, i / cols, i % cols);
        let months = year.temperature_k.len() as f64;
        *f = year
            .temperature_k
            .iter()
            .map(|k| params.temperature_factor(k - 273.15))
            .sum::<f64>()
            / months;
    }
    Ok((params, factor))
}

/// Spin the living world up for the scenario's years, from the cache under
/// `save_root` when one is there and whole.
fn spin_up_cached(
    canon: &CanonLocked,
    scenario: &IslandScenario,
    domain: &IslandDomain,
    ecology: &mut RegionalEcologyState,
    save_root: Option<&Path>,
) -> Result<super::deep_time::SpinUpReport, IslandLifeError> {
    use super::deep_time as dt;
    let settings = dt::SpinUpSettings::new(canon, scenario.spin_up_years);
    let key = dt::cache_key(canon, scenario, settings, ecology);
    let path = save_root.map(|root| dt::cache_path(root, &key));
    if let Some(path) = &path {
        match dt::load_cached(path, &key) {
            Ok(Some((report, cached))) => {
                *ecology = cached;
                return Ok(report);
            }
            Ok(None) => {}
            // A damaged file is not the island: spin up again and replace it.
            Err(e) => tracing::warn!("ignoring spin-up cache {}: {e}", path.display()),
        }
    }
    let report = dt::spin_up(ecology, domain.cell_area_m2(DomainLevel::Medium), settings)
        .map_err(IslandLifeError::DeepTime)?;
    if let Some(path) = &path {
        // A cache that cannot be written costs the next run time, not this
        // run its island.
        if let Err(e) = dt::save_cached(path, &key, &report, ecology) {
            tracing::warn!("could not save spin-up cache {}: {e}", path.display());
        }
    }
    Ok(report)
}

/// The island's soil and standing water (mm on each medium cell) when the
/// last hourly water audit closed, and the water flows booked since (D29).
#[derive(Debug, Clone, Default)]
struct WaterWindow {
    soil_mm: Vec<f64>,
    standing_mm: Vec<f64>,
    ledger: Ledger,
}

impl WaterWindow {
    fn open(hydrology: &crate::hydrology::HydrologyState) -> Self {
        Self {
            soil_mm: hydrology
                .soil_water
                .data()
                .iter()
                .map(|s| s.storage_mm)
                .collect(),
            standing_mm: hydrology.surface_water.data().to_vec(),
            ledger: Ledger::new(),
        }
    }

    /// How much the soil water and the standing water changed since the
    /// window opened (kg), each summed cell by cell with Neumaier's
    /// compensation.
    fn changes_kg(&self, hydrology: &crate::hydrology::HydrologyState, area_m2: f64) -> (f64, f64) {
        let sum = |deltas: &mut dyn Iterator<Item = f64>| {
            let (mut total, mut carry) = (0.0_f64, 0.0_f64);
            for d in deltas {
                let t = total + d;
                carry += if total.abs() >= d.abs() {
                    (total - t) + d
                } else {
                    (d - t) + total
                };
                total = t;
            }
            (total + carry) * area_m2
        };
        let soil = sum(&mut hydrology
            .soil_water
            .data()
            .iter()
            .zip(&self.soil_mm)
            .map(|(now, was)| now.storage_mm - was));
        let standing = sum(&mut hydrology
            .surface_water
            .data()
            .iter()
            .zip(&self.standing_mm)
            .map(|(now, was)| now - was));
        (soil, standing)
    }
}

fn net(ledger: &Ledger, reservoir: Reservoir, kind: FluxKind) -> f64 {
    ledger
        .entries()
        .iter()
        .filter(|e| e.kind == kind)
        .map(|e| {
            (if e.sink == reservoir { e.amount } else { 0.0 })
                - (if e.source == reservoir { e.amount } else { 0.0 })
        })
        .sum()
}

/// An environment variable naming a directory where [`IslandLife::bootstrap`]
/// keeps deep-time spin-ups, as [`IslandLife::bootstrap_cached`] does under
/// a save root. The workspace's `.cargo/config.toml` points it into
/// `target/` for everything cargo runs, so the many test binaries that
/// bootstrap the default island pay for its thousand years once rather than
/// each (CI's fast tier went from 24 to 40 minutes without it). Unset, as
/// it is for an installed binary, nothing is cached. Safe to share because
/// the cache key covers the model's source and the ecology it starts from
/// (`deep_time::cache_key`).
pub const SPIN_UP_CACHE_ENV: &str = "MK_SPINUP_CACHE";

impl IslandLife {
    /// Bootstrap the whole island from a scenario: physics, ecology, the
    /// estate and its trees, and the founders at home. The spin-up is
    /// cached under [`SPIN_UP_CACHE_ENV`] when that names a directory.
    pub fn bootstrap(
        scenario: IslandScenario,
        canon: Arc<CanonLocked>,
    ) -> Result<Self, IslandLifeError> {
        let shared = std::env::var_os(SPIN_UP_CACHE_ENV)
            .filter(|dir| !dir.is_empty())
            .map(std::path::PathBuf::from);
        Self::bootstrap_cached(scenario, canon, shared.as_deref())
    }

    /// [`Self::bootstrap`], keeping the deep-time spin-up under
    /// `save_root/spinup/` so a later run of the same canon, scenario and
    /// settings loads it instead of repeating it. A damaged cache file is
    /// spun up again and replaced.
    ///
    /// Bootstrap order: geophysics, physical state, ecology and soil, the
    /// deep-time spin-up, then the estate, its trees and the founders.
    pub fn bootstrap_cached(
        scenario: IslandScenario,
        canon: Arc<CanonLocked>,
        save_root: Option<&Path>,
    ) -> Result<Self, IslandLifeError> {
        let domain =
            IslandDomain::from_profile(scenario.profile.clone()).expect("a validated scenario");
        let physical = RegionalPhysicalState::bootstrap(&canon, &domain, scenario.seed)
            .map_err(IslandLifeError::Physical)?;
        let mut ecology = RegionalEcologyState::bootstrap(&domain, &physical)
            .map_err(IslandLifeError::Ecology)?;
        let labour = LabourTable::load_default().map_err(IslandLifeError::Labour)?;
        let learning =
            LearningRates::from_library(labour.library()).map_err(IslandLifeError::Skills)?;
        let (params, factor) = soil_for(&domain, &physical, &ecology, &labour)?;
        ecology.install_soil(params, factor);
        let spin_up = if scenario.spin_up_years > 0 {
            Some(spin_up_cached(
                &canon,
                &scenario,
                &domain,
                &mut ecology,
                save_root,
            )?)
        } else {
            None
        };
        // The fruit and seed people eat, laid down on the spun-up forest.
        let shares = super::edible::ReproductiveShares::from_reference(labour.library())
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?;
        ecology.install_edible(&shares);
        let placed = place_regional_estate(
            &canon,
            &physical,
            &ecology,
            &domain,
            &scenario.estate_patch,
            scenario.seed,
        )
        .map_err(IslandLifeError::Estate)?;
        let vegetation = seed_local_vegetation(
            &ecology,
            &placed.layout,
            &domain,
            &scenario.estate_patch,
            scenario.seed,
        )
        .map_err(IslandLifeError::Vegetation)?;
        let (humans, positions) = if scenario.founders_enabled {
            bootstrap_regional_humans(&placed.property, &placed.layout, &domain)
                .map_err(IslandLifeError::Human)?
        } else {
            (HumanSystem::new(), HumanEstatePositions::default())
        };
        let estate = placed
            .property
            .properties
            .iter()
            .find(|p| p.owner_agent_ids.iter().any(|i| i == "Gem-D"))
            .expect("the estate was placed");
        let mut energy = EstateEnergy::from_config(&scenario.estate_energy, estate);
        energy.wire_lighting(&placed.layout, estate);
        attach_estate_hydro(&mut energy, &placed, &domain);

        let mut materials = MaterialLedger::new();
        for h in humans.registry.iter() {
            materials.register_human(h.agent_id(), h.body.weight_kg);
        }
        let (row, col) = placed.location;
        let medium = DomainLevel::Medium;
        let block = [
            (row, col),
            (row, col + 1),
            (row + 1, col),
            (row + 1, col + 1),
        ];
        let food_cell = block
            .iter()
            .copied()
            .max_by(|a, b| {
                ecology
                    .biomass_kgc_m2
                    .get(a.0, a.1)
                    .total_cmp(ecology.biomass_kgc_m2.get(b.0, b.1))
            })
            .expect("a four-cell block");
        let (rows, cols) = (domain.rows(medium), domain.cols(medium));
        let water_cell =
            (row.saturating_sub(2)..=(row + 3).min(rows - 1))
                .flat_map(|r| {
                    (col.saturating_sub(2)..=(col + 3).min(cols - 1)).map(move |c| (r, c))
                })
                .filter(|&(r, c)| discharge_m3_s(&physical.hydrology, &domain, r, c) >= 1.0)
                .max_by(|a, b| {
                    discharge_m3_s(&physical.hydrology, &domain, a.0, a.1)
                        .total_cmp(&discharge_m3_s(&physical.hydrology, &domain, b.0, b.1))
                });
        let topology = GridTopology::regional(&domain, medium);
        let scenario_cadences = scenario.cadences;
        let mut life = Self {
            rng: RngRegistry::new(scenario.seed),
            canon,
            domain,
            scenario,
            physical,
            ecology,
            placed,
            vegetation,
            humans,
            positions,
            energy,
            materials,
            economy: ResourceEconomyState::new(),
            sim_time_s: 0,
            tick: 0,
            audits_closed: 0,
            water_audits_closed: 0,
            water_window: WaterWindow::default(),
            shortfalls: Shortfalls::default(),
            respired_since_meal: BTreeMap::new(),
            lost_since_drink: BTreeMap::new(),
            felling: BTreeMap::new(),
            resources: None,
            mining: BTreeMap::new(),
            accidents: Vec::new(),
            illness: Illness::default(),
            wildfires: Wildfires::default(),
            milk_from_s: BTreeMap::new(),
            firewood_shed: None,
            split_wood_kg: 0.0,
            hauling: BTreeMap::new(),
            labour_kcal: BTreeMap::new(),
            skills: Skills::default(),
            physiques: super::physique::Physiques::default(),
            physique_models: super::physique::PhysiqueModels::load_default()
                .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?,
            illness_model: Self::illness_model_from(labour.library())?,
            wildfire_model: Self::wildfire_model_from(labour.library())?,
            feeding_model: FeedingModel::from_reference(labour.library())
                .map_err(IslandLifeError::Labour)?,
            accident_model: AccidentModel::from_reference(labour.library())
                .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?,
            work_done: Vec::new(),
            water: super::at_sea::WaterModel::from_reference(labour.library())
                .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?,
            wills: Default::default(),
            water_drunk_kg: BTreeMap::new(),
            sleep_seconds: BTreeMap::new(),
            scheduler: IslandScheduler::new(scenario_cadences),
            labour,
            learning,
            computer_bridge: None,
            human_store: None,
            // Filled in below: the digest needs the built island.
            replay_log: super::replay::IslandReplayLog::new(String::new()),
            replay_sequence_by_tick: BTreeMap::new(),
            commands_unknown_at: None,
            timings: SubsystemTimings::default(),
            food_cell,
            water_cell,
            household_water: None,
            water_trips: BTreeMap::new(),
            embodiments: super::embodiment::EmbodimentRegistry::default(),
            actions: super::actions::TimedActionState::default(),
            society: super::society::SocietyState::default(),
            social_lifecycle: super::social_lifecycle::SocialLifecycleState::default(),
            wood_burner: None,
            foraging: BTreeMap::new(),
            at_table: BTreeSet::new(),
            builders: BTreeMap::new(),
            apprentices: Apprentices::default(),
            ate: BTreeSet::new(),
            known_places: Default::default(),
            industry: None,
            town_cell: None,
            townsfolk: Default::default(),
            chain_models: None,
            money: None,
            food_timber: None,
            stall: None,
            housing: None,
            stall_models: None,
            enterprise_models: None,
            inventories: BTreeMap::new(),
            hot_water: None,
            soil_nutrients: None,
            staff_cottages: Vec::new(),
            hydro_plant_states: Vec::new(),
            diurnal_wind: None,
            tariffs: None,
            topology,
            spin_up,
        };
        // A log says which scenario it belongs to, so replaying it against
        // a different island refuses rather than reproducing nothing and
        // looking like it had.
        if life.energy.lighting.is_empty() {
            // Saved before the house was wired for lamps: wire it now, from
            // the layout the snapshot carries, so a reload is not an island
            // in the dark.
            if let Some(estate) = life
                .placed
                .property
                .properties
                .iter()
                .find(|p| p.owner_agent_ids.iter().any(|i| i == "Gem-D"))
            {
                life.energy.wire_lighting(&life.placed.layout, estate);
            }
        }
        if life.energy.hydro.is_empty() {
            // Saved before the river's plant was connected.
            attach_estate_hydro(&mut life.energy, &life.placed, &life.domain);
        }
        if life.resources.is_none() {
            // Saved before the island's mineral sites were surveyed, or
            // newly built.
            life.install_resources()?;
        }
        if life.household_water.is_none() {
            life.install_household_water()?;
        }
        // New, saved before the house had it, or before it heated a room.
        life.install_wood_burner()?;
        life.stock_the_sea()?;
        // Saved before the island ran its oil fields, or newly built.
        life.install_industry()?;
        // Saved before the island kept money, or newly built.
        life.install_economy()?;
        let needs_physique_migration = life.physiques.genomes.is_empty();
        let townsfolk_before = life.townsfolk.len();
        life.install_estate_land()?;
        // Saved before the island had a town, or newly built.
        life.install_town()?;
        // Admit everyone only when migrating a pre-physique snapshot or when
        // `install_town()` just founded a town on a legacy snapshot; modern
        // snapshots must restore losslessly without mutating `state_digest()`.
        if needs_physique_migration || life.townsfolk.len() > townsfolk_before {
            life.admit_physiques();
        }
        if life.ecology.soil.is_none() {
            life.install_soil()?;
        }
        if life.ecology.edible.is_none() {
            life.install_edible()?;
        }
        life.install_housing()?;
        life.stock_the_first_woodstores()?;
        life.install_wear()?;
        life.replay_log = super::replay::IslandReplayLog::new(life.scenario_digest_hex());
        Ok(life)
    }

    /// Everything an island carries that cannot be derived again.
    ///
    /// What is left out is left out deliberately: the canon is supplied by
    /// whoever loads the snapshot, the domain follows from the scenario's
    /// profile, the grid topology follows from the domain, and the labour
    /// table is read from the reference packs. Storing those would let a
    /// snapshot disagree with the canon it is loaded against, which is the
    /// one thing a saved world must not be able to do.
    ///
    /// This clones the state, which on a full island is a few hundred MB
    /// held twice for as long as the save takes. A borrowing twin of
    /// `IslandLifeSnapshot` would avoid it, at the cost of two field lists
    /// that have to stay in step — and a field missing from the writing half
    /// would silently write an incomplete island. The copy is the safer
    /// price until a measurement says otherwise.
    pub fn snapshot(&self) -> IslandLifeSnapshot {
        IslandLifeSnapshot {
            version: ISLAND_SNAPSHOT_VERSION,
            scenario: self.scenario.clone(),
            physical: self.physical.clone(),
            ecology: self.ecology.clone(),
            placed: self.placed.clone(),
            vegetation: self.vegetation.clone(),
            humans: self.humans.clone(),
            positions: self.positions.clone(),
            energy: self.energy.clone(),
            materials: self.materials.clone(),
            economy: self.economy.clone(),
            scheduler: self.scheduler.clone(),
            rng: self.rng.clone(),
            sim_time_s: self.sim_time_s,
            tick: self.tick,
            audits_closed: self.audits_closed,
            shortfalls: self.shortfalls,
            respired_since_meal: self.respired_since_meal.clone(),
            lost_since_drink: self.lost_since_drink.clone(),
            felling: self.felling.clone(),
            resources: self.resources.clone(),
            mining: self.mining.clone(),
            accidents: self.accidents.clone(),
            illness: self.illness.clone(),
            wildfires: self.wildfires.clone(),
            milk_from_s: self.milk_from_s.clone(),
            firewood_shed: self.firewood_shed,
            split_wood_kg: self.split_wood_kg,
            hauling: self.hauling.clone(),
            labour_kcal: self.labour_kcal.clone(),
            skills: self.skills.clone(),
            physiques: self.physiques.clone(),
            wills: self.wills.clone(),
            water_drunk_kg: self.water_drunk_kg.clone(),
            sleep_seconds: self.sleep_seconds.clone(),
            food_cell: self.food_cell,
            water_cell: self.water_cell,
            household_water: self.household_water.clone(),
            water_trips: self.water_trips.clone(),
            embodiments: self.embodiments.clone(),
            actions: self.actions.clone(),
            society: self.society.clone(),
            social_lifecycle: self.social_lifecycle.clone(),
            wood_burner: self.wood_burner.clone(),
            foraging: self.foraging.clone(),
            at_table: self.at_table.clone(),
            builders: self.builders.clone(),
            apprentices: self.apprentices.clone(),
            known_places: self.known_places.clone(),
            industry: self.industry.clone(),
            town_cell: self.town_cell,
            townsfolk: self.townsfolk.clone(),
            money: self.money.clone(),
            food_timber: self.food_timber.clone(),
            stall: self.stall.clone(),
            housing: self.housing.clone(),
            inventories: self.inventories.clone(),
            hot_water: self.hot_water.clone(),
            soil_nutrients: self.soil_nutrients.clone(),
            staff_cottages: self.staff_cottages.clone(),
            hydro_plant_states: self.hydro_plant_states.clone(),
            diurnal_wind: self.diurnal_wind,
            commands_at_tick: (self.commands_unknown_at != Some(self.tick)).then(|| {
                CommandsAtTick {
                    last_sequence: self.replay_sequence_by_tick.get(&self.tick).copied(),
                }
            }),
        }
    }

    /// Rebuild an island from a snapshot and the canon it must agree with.
    ///
    /// The derived parts are rebuilt here rather than trusted from the file,
    /// so a snapshot cannot smuggle in a domain or a topology that does not
    /// follow from its own scenario.
    pub fn restore(
        canon: Arc<CanonLocked>,
        snapshot: IslandLifeSnapshot,
    ) -> Result<Self, IslandLifeError> {
        if snapshot.version != ISLAND_SNAPSHOT_VERSION {
            return Err(IslandLifeError::SnapshotVersion(snapshot.version));
        }
        // The scenario came out of a file, so it is checked exactly as one
        // read from disk would be before anything is built from it.
        snapshot
            .scenario
            .validate()
            .map_err(IslandLifeError::Scenario)?;
        // A founder may own only one active haul for a given log, and the
        // island has one ute and one excavator. Planning enforces these rules
        // for new work; restore must enforce them too or a malformed snapshot
        // could make two founders mutate the same material or vehicle.
        // Restore pending cross-cut reservations while the source log and
        // allocator are still available. A malformed active task must fail
        // here, not panic later when its timed task reaches materialisation.
        let mut materials = snapshot.materials;
        let active_haul_owners: std::collections::BTreeSet<String> =
            snapshot.hauling.keys().cloned().collect();
        let mut claimed_log_ids = std::collections::BTreeSet::new();
        let mut claimed_saw_partners = std::collections::BTreeSet::new();
        // Track exclusive destination ranges so separate restored jobs cannot
        // consume one another's reserved pieces, even when the ledger already
        // considers both ranges pending.
        let mut claimed_cross_cut_ranges = std::collections::BTreeMap::<u64, u64>::new();
        let mut ute_claimed = false;
        let mut excavator_claimed = false;
        for (owner_id, job) in &snapshot.hauling {
            if !job.has_valid_persisted_state() || !claimed_log_ids.insert(job.log_id) {
                return Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState));
            }
            // Rebuild/validate every pending cross-cut range before accepting
            // the snapshot. The task's source must be the job's owned log, the
            // source must still exist, and the reserved range must be intact.
            // This also migrates older snapshots whose allocator watermark was
            // persisted before the pending-id set existed.
            //
            // A persisted saw assistant is a real labour participant, not a
            // second material-owning HaulJob. Reject snapshots that assign the
            // same founder to two crews, or let a founder assist while also
            // owning another active haul. Live planning enforces this per tick;
            // restore must preserve the same single-writer invariant.
            for task in &job.tasks {
                match &task.action {
                    timber::HaulAction::CrossCut {
                        log_id,
                        pieces,
                        first_id,
                    }
                    | timber::HaulAction::CrossCutCrew {
                        log_id,
                        pieces,
                        first_id,
                        ..
                    } => {
                        let Some(end_exclusive) = first_id.checked_add(u64::from(*pieces)) else {
                            return Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState));
                        };
                        // Check predecessor and successor intervals without allocating
                        // one entry per piece. Overlapping/repeated claims are invalid.
                        let overlaps_predecessor = claimed_cross_cut_ranges
                            .range(..=*first_id)
                            .next_back()
                            .is_some_and(|(_, prior_end)| *prior_end > *first_id);
                        let overlaps_successor = claimed_cross_cut_ranges
                            .range(*first_id..end_exclusive)
                            .next()
                            .is_some();
                        if *log_id != job.log_id
                            || overlaps_predecessor
                            || overlaps_successor
                            || !materials.restore_pending_cross_cut_ids(*log_id, *pieces, *first_id)
                        {
                            return Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState));
                        }
                        claimed_cross_cut_ranges.insert(*first_id, end_exclusive);
                    }
                    _ => {}
                }
                if let timber::HaulAction::CrossCutCrew { partner_id, .. } = &task.action {
                    if snapshot.humans.registry.get_human(partner_id).is_none()
                        || active_haul_owners.contains(partner_id)
                        || !claimed_saw_partners.insert(partner_id.clone())
                        || partner_id == owner_id
                    {
                        return Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState));
                    }
                }
            }
            match job.method {
                timber::HaulMethod::Ute => {
                    if ute_claimed {
                        return Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState));
                    }
                    ute_claimed = true;
                }
                timber::HaulMethod::Excavator => {
                    if excavator_claimed {
                        return Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState));
                    }
                    excavator_claimed = true;
                }
                timber::HaulMethod::OnFoot => {}
            }
        }
        snapshot
            .embodiments
            .validate_against_humans(&snapshot.humans)
            .map_err(IslandLifeError::Embodiment)?;
        let domain = IslandDomain::from_profile(snapshot.scenario.profile.clone())
            .map_err(IslandLifeError::Domain)?;
        snapshot
            .actions
            .validate(&snapshot.humans, &domain, &snapshot.physical.geophysics)
            .map_err(IslandLifeError::TimedAction)?;
        snapshot
            .society
            .validate(
                &snapshot.humans,
                &materials,
                snapshot.money.as_ref(),
                snapshot.housing.as_ref(),
                &domain,
                &snapshot.physical.geophysics,
            )
            .map_err(IslandLifeError::Society)?;
        snapshot
            .social_lifecycle
            .validate_against_humans(&snapshot.humans)
            .map_err(IslandLifeError::SocialLifecycle)?;
        let topology = GridTopology::regional(&domain, DomainLevel::Medium);
        let labour = LabourTable::load_default().map_err(IslandLifeError::Labour)?;
        let learning =
            LearningRates::from_library(labour.library()).map_err(IslandLifeError::Skills)?;
        let mut life = Self {
            canon,
            domain,
            scenario: snapshot.scenario,
            physical: snapshot.physical,
            ecology: snapshot.ecology,
            placed: snapshot.placed,
            vegetation: snapshot.vegetation,
            humans: snapshot.humans,
            positions: snapshot.positions,
            energy: snapshot.energy,
            materials,
            economy: snapshot.economy,
            scheduler: snapshot.scheduler,
            rng: snapshot.rng,
            sim_time_s: snapshot.sim_time_s,
            tick: snapshot.tick,
            audits_closed: snapshot.audits_closed,
            water_audits_closed: 0,
            water_window: WaterWindow::default(),
            shortfalls: snapshot.shortfalls,
            respired_since_meal: snapshot.respired_since_meal,
            lost_since_drink: snapshot.lost_since_drink,
            felling: snapshot.felling,
            resources: snapshot.resources,
            mining: snapshot.mining,
            accidents: snapshot.accidents,
            illness: snapshot.illness,
            wildfires: snapshot.wildfires,
            milk_from_s: snapshot.milk_from_s,
            firewood_shed: snapshot.firewood_shed,
            split_wood_kg: snapshot.split_wood_kg,
            hauling: snapshot.hauling,
            labour_kcal: snapshot.labour_kcal,
            skills: snapshot.skills,
            physiques: snapshot.physiques,
            physique_models: super::physique::PhysiqueModels::load_default()
                .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?,
            illness_model: Self::illness_model_from(labour.library())?,
            wildfire_model: Self::wildfire_model_from(labour.library())?,
            feeding_model: FeedingModel::from_reference(labour.library())
                .map_err(IslandLifeError::Labour)?,
            accident_model: AccidentModel::from_reference(labour.library())
                .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?,
            work_done: Vec::new(),
            water: super::at_sea::WaterModel::from_reference(labour.library())
                .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?,
            wills: snapshot.wills,
            water_drunk_kg: snapshot.water_drunk_kg,
            sleep_seconds: snapshot.sleep_seconds,
            labour,
            learning,
            // A restored island keeps no records until someone attaches
            // some: the folders belong to the run that wrote them, and a
            // reload is a new run.
            computer_bridge: None,
            human_store: None,
            // A restored island starts a fresh log: the commands that got
            // it here are in the log beside the snapshot, not in the file.
            // `recover_commands` reads them back.
            // Its scenario is filled in below, as at bootstrap.
            replay_log: super::replay::IslandReplayLog::new(String::new()),
            replay_sequence_by_tick: snapshot
                .commands_at_tick
                .and_then(|commands| commands.last_sequence)
                .map(|last| (snapshot.tick, last))
                .into_iter()
                .collect(),
            commands_unknown_at: snapshot.commands_at_tick.is_none().then_some(snapshot.tick),
            timings: SubsystemTimings::default(),
            food_cell: snapshot.food_cell,
            water_cell: snapshot.water_cell,
            household_water: snapshot.household_water,
            water_trips: snapshot.water_trips,
            embodiments: snapshot.embodiments,
            actions: snapshot.actions,
            society: snapshot.society,
            social_lifecycle: snapshot.social_lifecycle,
            wood_burner: snapshot.wood_burner,
            foraging: snapshot.foraging,
            at_table: snapshot.at_table,
            builders: snapshot.builders,
            apprentices: snapshot.apprentices,
            ate: BTreeSet::new(),
            known_places: snapshot.known_places,
            industry: snapshot.industry,
            town_cell: snapshot.town_cell,
            townsfolk: snapshot.townsfolk,
            chain_models: None,
            money: snapshot.money,
            food_timber: snapshot.food_timber,
            stall: snapshot.stall,
            housing: snapshot.housing,
            stall_models: None,
            enterprise_models: None,
            inventories: snapshot.inventories,
            hot_water: snapshot.hot_water,
            soil_nutrients: snapshot.soil_nutrients,
            staff_cottages: snapshot.staff_cottages,
            hydro_plant_states: snapshot.hydro_plant_states,
            diurnal_wind: snapshot.diurnal_wind,
            tariffs: None,
            topology,
            spin_up: None,
        };
        if life.resources.is_none() {
            // Saved before the island's mineral sites were surveyed, or
            // newly built.
            life.install_resources()?;
        }
        if life.household_water.is_none() {
            // Saved before the house had a tank.
            life.install_household_water()?;
        }
        // New, saved before the house had it, or before it heated a room.
        life.install_wood_burner()?;
        // Saved before the island ran its oil fields, or newly built.
        life.install_industry()?;
        // Saved before the island kept money, or newly built.
        life.install_economy()?;
        let needs_physique_migration = life.physiques.genomes.is_empty();
        let townsfolk_before = life.townsfolk.len();
        life.install_estate_land()?;
        // Saved before the island had a town, or newly built.
        life.install_town()?;
        // Admit everyone only when migrating a pre-physique snapshot or when
        // `install_town()` just founded a town on a legacy snapshot; modern
        // snapshots must restore losslessly without mutating `state_digest()`.
        if needs_physique_migration || life.townsfolk.len() > townsfolk_before {
            life.admit_physiques();
        }
        if life.ecology.soil.is_none() {
            // Saved before the island had soil carbon.
            life.install_soil()?;
        }
        life.load_stall_models()?;
        // Saved before the town had homes, or newly built.
        life.install_housing()?;
        life.install_wear()?;
        if life.food_timber.is_some() {
            let models = super::industry::food_timber_estate::EnterpriseModels::from_reference(
                life.labour.library(),
            )
            .map_err(|e| IslandLifeError::MissingReference(e.to_string()))?;
            life.enterprise_models = Some(models);
        }
        if life.ecology.edible.is_none() {
            // Saved before people ate only what is edible.
            life.install_edible()?;
        }
        life.replay_log = super::replay::IslandReplayLog::new(life.scenario_digest_hex());
        Ok(life)
    }

    /// Start keeping a folder for every human, under a run of this
    /// island's own.
    ///
    /// Returns the run's id, which is also the name of its directory under
    /// `save_root`. Calling this twice starts a second run with its own
    /// folders rather than writing into the first one's.
    ///
    /// The island's behaviour does not change: with the store attached, the
    /// state digest after any number of steps is the same as without it, and
    /// the same again if every write fails. The folders are a record of the
    /// run, not an input to it.
    /// Attach a real bridge to the outside, so a human at their own
    /// machine in a powered computer room can search the web or send an
    /// email for real.
    ///
    /// **This makes the island irreproducible, on purpose.** Nothing else
    /// in it can see out; what comes back through here is whatever the
    /// internet said at that moment, and two runs of the same seed will
    /// not agree once a human has used it. That is the feature, and it is
    /// why nothing attaches this unless an operator sets
    /// `COMPUTER_ACTIONS_ENABLED=1`, and why `replay` and `inspect` never
    /// attach it at all: a log replays identically whether or not a live
    /// human sent real email in the run that produced it.
    ///
    /// Attaching it alone changes nothing. Until a human actually
    /// succeeds at one of the two actions, the state digest is the same as
    /// an island with no bridge -- including when the service is
    /// unreachable, because the costs are charged on success only.
    /// `tests/island_computer_service.rs` holds all three cases.
    pub fn attach_computer_bridge(
        &mut self,
        bridge: crate::humans::computer_bridge::ComputerBridgeHandle,
    ) {
        self.computer_bridge = Some(bridge);
    }

    /// Whether a bridge is attached, for a dashboard saying what this
    /// island can do.
    pub fn has_computer_bridge(&self) -> bool {
        self.computer_bridge.is_some()
    }

    pub fn enable_human_store(&mut self, save_root: &Path) -> Result<RunId, HumanStoreError> {
        let (mut store, storage) =
            open_run(save_root, &self.scenario_digest(), &self.scenario.seed)?;
        // Storage first, and only then the policy that depends on it. The
        // other order leaves a state nobody can see: if `set_storage` fails,
        // `auto_sync` is already off and `human_store` is still `None`, so
        // the island runs with nothing syncing it and no counter to say so.
        self.humans
            .registry
            .set_storage(storage)
            .map_err(HumanStoreError::Storage)?;
        // Upstream rewrites every human's files on every step. At a
        // 60-second human step that is 1,440 full rewrites per simulated
        // day, so the island syncs on `human_store_seconds` instead — and
        // immediately when somebody dies, which is the one moment a stale
        // file would be a lie rather than a lag.
        self.humans.set_auto_sync(false);
        for human in self.humans.registry.iter() {
            if matches!(human.profile.status, mk_core::human::HumanStatus::Alive) {
                store.note_status(human.agent_id(), true, &mut Vec::new());
            }
        }
        let id = store.run_id().clone();
        self.human_store = Some(store);
        Ok(id)
    }

    /// This run's records, if any are being kept.
    pub fn human_store(&self) -> Option<&HumanStore> {
        self.human_store.as_ref()
    }

    pub(super) fn human_store_mut(&mut self) -> Option<&mut HumanStore> {
        self.human_store.as_mut()
    }

    /// Identifies the scenario this island is running, so two runs of the
    /// same one share a prefix and two different ones do not.
    pub(crate) fn scenario_digest(&self) -> [u8; 32] {
        let canonical = serde_json::to_vec(&self.scenario).unwrap_or_default();
        *blake3::hash(&canonical).as_bytes()
    }

    /// Write every human's full state to their folder now.
    ///
    /// Failures are counted on the store and logged, never returned: a disk
    /// that will not take a record is not a reason for the island to stop
    /// having a history.
    pub fn sync_humans(&mut self) {
        let Some(mut store) = self.human_store.take() else {
            return;
        };
        store.note_failures(&self.humans.registry.sync_to_storage());
        self.human_store = Some(store);
    }

    /// Write one human's final state the moment they die.
    fn sync_one_human(&mut self, agent_id: &str) {
        let Some(mut store) = self.human_store.take() else {
            return;
        };
        if let Err(e) = self.humans.registry.sync_human_to_storage(agent_id) {
            store.note_failure(&e);
        }
        self.human_store = Some(store);
    }

    /// Run `f` as one audited household step: the ledger's net flows must
    /// equal the change in each material stock.
    pub(super) fn audited(
        &mut self,
        f: impl FnOnce(&mut Self, &mut Ledger),
    ) -> Result<(), IslandLifeError> {
        // Material carbon is also held outside the store: in the oil
        // chain's tanks and products, and in island-refined fuel. Each
        // stock's change is taken on its own before they are added, so a
        // large refinery inventory cannot drown a household's small flows;
        // the industrial stocks' own rounding is allowed for.
        let stocks = |life: &Self| {
            let chain_kgc = match (&life.industry, &life.chain_models) {
                (Some(chain), Some(models)) => chain.material_kgc(models),
                _ => 0.0,
            } + life.housing.as_ref().map_or(0.0, |h| h.gas_kgc());
            [
                life.materials.stock_of(Reservoir::MaterialCarbon),
                chain_kgc,
                life.energy.island_fuel_kgc(),
                life.materials.stock_of(Reservoir::HumanCarbon),
                life.materials.stock_of(Reservoir::MaterialWater),
            ]
        };
        let before = stocks(self);
        let mut ledger = Ledger::new();
        f(self, &mut ledger);
        let after = stocks(self);
        let change = |i: usize| after[i] - before[i];
        let industrial = before[1].abs() + before[2].abs() + after[1].abs() + after[2].abs();
        for (reservoir, kind, delta, slack) in [
            (
                Reservoir::MaterialCarbon,
                FluxKind::Carbon,
                change(0) + change(1) + change(2),
                4.0 * f64::EPSILON * industrial,
            ),
            (Reservoir::HumanCarbon, FluxKind::Carbon, change(3), 0.0),
            (Reservoir::MaterialWater, FluxKind::Water, change(4), 0.0),
        ] {
            let flow = net(&ledger, reservoir, kind);
            if (delta - flow).abs() > 1e-9 * (1.0 + delta.abs()) + slack {
                return Err(IslandLifeError::Audit(format!(
                    "{reservoir:?} at t={} s: stock changed {delta}, ledger says {flow}",
                    self.sim_time_s
                )));
            }
        }
        self.audits_closed += 1;
        self.water_window.ledger.entries.extend(
            ledger
                .entries
                .into_iter()
                .filter(|e| e.kind == FluxKind::Water),
        );
        Ok(())
    }

    /// Close the hour's water audit (D29): the change in the island's soil
    /// water and standing water since the last one must be what the ledger
    /// booked for them, the hydrology's own budget and every household flow
    /// together. The change is summed cell by cell, so the island's whole
    /// store does not drown the rounding. A window not yet opened (a new or
    /// restored island) is opened instead.
    fn audit_water(&mut self) -> Result<(), IslandLifeError> {
        self.water_window.ledger.entries.extend(
            self.physical
                .ledger
                .entries
                .iter()
                .filter(|e| e.kind == FluxKind::Water)
                .cloned(),
        );
        let hydrology = &self.physical.hydrology;
        let window = std::mem::replace(&mut self.water_window, WaterWindow::open(hydrology));
        if window.soil_mm.len() != hydrology.soil_water.data().len() {
            return Ok(());
        }
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        let (soil, standing) = window.changes_kg(hydrology, area);
        let gross: f64 = window.ledger.entries.iter().map(|e| e.amount.abs()).sum();
        for (reservoir, changed) in [
            (Reservoir::SoilWater, soil),
            (Reservoir::SurfaceWater, standing),
        ] {
            let booked = net(&window.ledger, reservoir, FluxKind::Water);
            if (changed - booked).abs() > 1e-9 * gross + 1e-6 {
                return Err(IslandLifeError::Audit(format!(
                    "{reservoir:?} over the hour to t={} s: the island's water changed \
                     {changed} kg, the ledger booked {booked} kg",
                    self.sim_time_s
                )));
            }
        }
        self.water_audits_closed += 1;
        Ok(())
    }

    /// Drop every per-person accumulator for `id`.
    ///
    /// All of them are hashed into the state digest, so a person who
    /// has left the world has to leave these too or two islands that agree
    /// about who is alive will disagree about their digest. `advance`
    /// already does this for the dead; a removal needs the same.
    pub(super) fn forget_accumulators(&mut self, id: &str) {
        self.respired_since_meal.remove(id);
        self.lost_since_drink.remove(id);
        self.felling.remove(id);
        self.drop_haul(id);
        self.water_trips.remove(id);
        self.foraging.remove(id);
        self.labour_kcal.remove(id);
        self.water_drunk_kg.remove(id);
        self.sleep_seconds.remove(id);
        self.skills.0.remove(id);
        self.known_places.0.remove(id);
        self.physiques.forget(id);
        self.wills.0.remove(id);
        self.actions.cancel_for(id);
    }

    fn hourly(&mut self) -> Result<(), IslandLifeError> {
        self.mend_old_town_children();
        // The estate's plants take their water this hour at the flow they
        // last measured, returning it at their tailraces.
        let cols = self.domain.cols(DomainLevel::Medium);
        self.physical.diversions = self
            .energy
            .hydro
            .iter()
            .map(|plant| {
                let (ir, ic) = plant.site.intake_cell;
                let (tr, tc) = plant.site.powerhouse_cell;
                super::hydrology::Diversion {
                    intake: (ir * cols + ic) as u32,
                    tailrace: (tr * cols + tc) as u32,
                    flow_m3_s: plant.diverted_m3_s(),
                }
            })
            .chain(
                self.housing
                    .iter()
                    .filter_map(|h| h.power.as_ref())
                    .map(|power| power.diversion(cols)),
            )
            .collect();
        self.physical
            .step(
                &self.canon,
                &self.domain,
                self.scenario.seed,
                self.sim_time_s as f64,
                self.tick,
                self.scenario.cadences.weather_ocean_seconds,
            )
            .map_err(IslandLifeError::Physical)?;
        if let Some(cfg) = self.diurnal_wind {
            let elev = self.physical.elevation_coarse_m().clone();
            let temp = self.physical.climate.surface_temperature.clone();
            let (mut sum_t, mut count) = (0.0, 0usize);
            for (z, t) in elev.data().iter().zip(temp.data().iter()) {
                if *z > 0.0 && t.is_finite() {
                    sum_t += *t;
                    count += 1;
                }
            }
            let ambient_land_temp_k = if count > 0 {
                sum_t / count as f64
            } else {
                288.0
            };
            super::weather::apply_diurnal_breeze_and_katabatic_winds(
                &mut self.physical.weather,
                &temp,
                &elev,
                &self.domain,
                ambient_land_temp_k,
                &cfg,
            );
        }
        let size = self.domain.cell_size_m(DomainLevel::Medium);
        let coarse = self.domain.cell_size_m(DomainLevel::Coarse);
        let (row, col) = self.placed.location;
        let (cr, cc) = (
            ((row as f64 + 1.0) * size / coarse) as usize,
            ((col as f64 + 1.0) * size / coarse) as usize,
        );
        let (cr, cc) = (
            cr.min(self.domain.rows(DomainLevel::Coarse) - 1),
            cc.min(self.domain.cols(DomainLevel::Coarse) - 1),
        );
        self.dry_logs(cr, cc)?;
        let toa = *self.physical.insolation.toa_w_m2.get(cr, cc);
        let cloud = (self.physical.weather.precipitation.get(cr, cc) / 5.0).clamp(0.0, 1.0);
        let solar_kw: f64 = self
            .energy
            .solar
            .iter()
            .map(|s| solar_output_kw(s.rated_kw, toa, cloud))
            .sum();
        // Lamps: a room is lit while someone in it wants light -- awake and
        // not yet at bedtime -- and less daylight comes through its windows
        // than the lamps give. Nobody deliberates over it; it is what people
        // do with a switch by the door.
        let daylight_lux = crate::perception::daylight_fraction(&self.physical.insolation, cr, cc)
            * crate::humans::circadian::OUTDOOR_DAYLIGHT_LUX;
        let wanted: std::collections::BTreeSet<SpaceId> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| h.circadian.wants_lamp(h.needs.fatigue))
            .filter_map(|h| match self.positions.0.get(h.agent_id())?.space {
                Space::Inside(space) => Some(space),
                Space::Outdoors => None,
            })
            .filter(|space| {
                self.placed
                    .layout
                    .spaces
                    .iter()
                    .find(|s| s.id == *space)
                    .is_some_and(|room| {
                        daylight_lux * super::humans::room_daylight_factor(&room.label)
                            < ROOM_LIGHT_LUX
                    })
            })
            .collect();
        let rooms: Vec<SpaceId> = self.energy.lighting.iter().map(|l| l.space).collect();
        for space in rooms {
            self.energy.set_lit(space, wanted.contains(&space));
        }
        let dt_physical = self.scenario.cadences.weather_ocean_seconds;
        let asleep_met = self
            .labour
            .met(ASLEEP_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let awake_met = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        // Each plant runs on the river's present flow at its intake.
        let cols = self.domain.cols(DomainLevel::Medium);
        for (i, plant) in self.energy.hydro.iter_mut().enumerate() {
            let (r, c) = plant.site.intake_cell;
            let river = if r * cols + c < self.physical.hydrology.runoff.data().len() {
                super::hydrology::discharge_m3_s(&self.physical.hydrology, &self.domain, r, c)
            } else {
                0.0
            };
            if let Some(state) = self.hydro_plant_states.get_mut(i) {
                state.step(
                    dt_physical as f64 / 3_600.0,
                    river,
                    &plant.site.design,
                    plant.site.environmental_flow_m3_s,
                );
                plant.river_m3_s = if state.intake_closed || !state.available {
                    0.0
                } else {
                    river
                };
            } else {
                plant.river_m3_s = river;
            }
        }
        self.town_power_step(dt_physical as f64)?;
        self.home_gas_step(dt_physical as f64)?;
        self.home_fires_step(dt_physical as f64)?;
        self.illness_step(dt_physical as f64)?;
        self.town_care_step(dt_physical as f64)?;
        self.home_buying_step()?;
        // Everybody burns food and loses water, wherever they live.
        let everyone: Vec<(String, LabourBody)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .map(|h| (h.agent_id().to_string(), LabourBody::from_human(h)))
            .collect();
        self.audited(|life, ledger| {
            life.energy.step(dt_physical as f64, solar_kw, ledger);
            for (id, body) in &everyone {
                // Every second is charged at the MET of the state it was
                // actually spent in, not at whichever state the clock
                // happened to be in when this hour's accounting ran.
                let (mut asleep_s, mut awake_s) =
                    life.sleep_seconds.remove(id).unwrap_or((0.0, 0.0));
                // In saves from before the town's people were counted here,
                // their hours had piled up since they arrived. They are
                // charged for one hour, not for all of them at once.
                let kept_s = asleep_s + awake_s;
                if kept_s > dt_physical as f64 {
                    asleep_s *= dt_physical as f64 / kept_s;
                    awake_s *= dt_physical as f64 / kept_s;
                }
                let kcal = life
                    .labour
                    .energy_kcal(body, asleep_met, asleep_s)
                    .unwrap_or(0.0)
                    + life
                        .labour
                        .energy_kcal(body, awake_met, awake_s)
                        .unwrap_or(0.0);
                // Water for what a body burns at rest. What moving about and
                // heat take besides is counted as it is sweated and breathed
                // out (`sweat_and_shiver`).
                let resting_kcal = life
                    .labour
                    .energy_kcal(body, asleep_met, asleep_s)
                    .unwrap_or(0.0)
                    + life
                        .labour
                        .energy_kcal(body, RESTING_MET, awake_s)
                        .unwrap_or(0.0);
                *life.lost_since_drink.entry(id.clone()).or_insert(0.0) +=
                    resting_kcal * WATER_KG_PER_KCAL;
                let kcal = kcal + life.labour_kcal.remove(id).unwrap_or(0.0);
                if let Ok(kgc) = life.materials.respire(id, kcal, ledger) {
                    *life.respired_since_meal.entry(id.clone()).or_insert(0.0) += kgc;
                }
                life.grow(id, body, dt_physical as f64);
            }
        })?;
        self.audit_water()
    }

    /// Run the labour founders have chosen. A founder who chooses to gather
    /// while outdoors on the estate, with the shed's axe to hand, works the
    /// estate's wood:
    ///
    /// - a log lying on the ground that nobody else is moving is hauled to
    ///   the store, the founder's quickest way the estate allows
    ///   (`regional::timber`: the excavator, the ute, or on foot), task by
    ///   task across steps;
    /// - otherwise they fell the tree nearest them: the work carries across
    ///   steps until the felling pack's time for that trunk is met
    ///   (`LabourTable::fell_tree`), and the stem comes down as a green log
    ///   lying where it fell, its carbon and water booked through the
    ///   ledger. With the shed's crosscut saw, a founder with no tree of
    ///   their own takes the other end of the saw at a tree one other
    ///   founder is felling, and while two work one tree it comes down at
    ///   the pack's two-person crosscut time rather than the axe's. Time
    ///   already worked carries over when the second sawyer arrives.
    ///
    /// While they work their needs drain at the MET of what they are doing
    /// (`HumanBeing::labour_met`, read by the next step's lifecycle) and
    /// their respiration is charged for it.
    fn work(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let has_axe = self.estate_has_tool(FELLING_TOOL);
        let has_saw = self.estate_has_tool(FELLING_SAW);
        let awake_met = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let mut ids: Vec<String> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| !self.actions.has_active(h.agent_id()))
            .map(|h| h.agent_id().to_string())
            .collect();
        ids.sort();

        // A saw partner is not a second haul job: the primary's persisted
        // CrossCutCrew task owns the single material mutation, while this map
        // charges the partner's own body for the same elapsed work.
        let mut saw_assistants: BTreeMap<String, (String, f64, f64)> = self
            .hauling
            .iter()
            .filter_map(|(primary_id, job)| {
                let task = job.tasks.front()?;
                match &task.action {
                    timber::HaulAction::CrossCutCrew {
                        partner_id,
                        partner_met,
                        ..
                    } => {
                        let work_s = dt_s.min((task.duration_s - job.worked_s).max(0.0));
                        Some((
                            partner_id.clone(),
                            (primary_id.clone(), *partner_met, work_s),
                        ))
                    }
                    _ => None,
                }
            })
            .collect();

        let mut felled: Vec<(String, u64)> = Vec::new();
        let mut done_tasks: Vec<(String, HaulTask)> = Vec::new();
        for id in ids {
            let outdoors_at = self.positions.0.get(&id).and_then(|p| match p.space {
                Space::Outdoors => Some(p.position_m),
                Space::Inside(_) => None,
            });
            let human = self
                .humans
                .registry
                .get_human(&id)
                .expect("a listed human exists");
            let gathering = human.economy_action.kind == crate::humans::ActionKind::Gather;
            let body = LabourBody::from_human(human);
            // The estate's trees, tools and woodpile are the household's.
            let theirs = !self.townsfolk.contains(&id);
            let Some(at) = outdoors_at.filter(|_| has_axe && gathering && theirs) else {
                if let Some(h) = self.humans.registry.get_human_mut(&id) {
                    h.labour_met = None;
                }
                continue;
            };

            // The partner works the primary's one persisted crew task. Charge
            // their own body and do not let them start a competing haul/felling job.
            if let Some((primary_id, partner_met, work_s)) = saw_assistants.get(&id).cloned() {
                if self.is_gathering_outdoors(&primary_id) {
                    let work_s = work_s.min(dt_s).max(0.0);
                    let idle_s = (dt_s - work_s).max(0.0);
                    let spent = self
                        .labour
                        .energy_kcal(&body, partner_met, work_s)
                        .map_err(IslandLifeError::Labour)?
                        + self
                            .labour
                            .energy_kcal(&body, awake_met, idle_s)
                            .map_err(IslandLifeError::Labour)?;
                    let baseline = self
                        .labour
                        .energy_kcal(&body, awake_met, dt_s)
                        .map_err(IslandLifeError::Labour)?;
                    *self.labour_kcal.entry(id.clone()).or_insert(0.0) +=
                        (spent - baseline).max(0.0);
                    let effective_met = if dt_s > 0.0 {
                        (partner_met * work_s + awake_met * idle_s) / dt_s
                    } else {
                        awake_met
                    };
                    self.physiques
                        .record(&self.physique_models, &id, effective_met, dt_s, 0.0);
                    self.at_work(&id, Trade::Forestry, work_s);
                    if let Some(h) = self.humans.registry.get_human_mut(&id) {
                        h.labour_met = Some(effective_met);
                    }
                } else if let Some(h) = self.humans.registry.get_human_mut(&id) {
                    h.labour_met = None;
                }
                continue;
            }

            // A crew cut can fall back to the axe if its partner leaves work.
            // Time already spent walking/waiting at the log remains credited.
            let saw_partner = self
                .hauling
                .get(&id)
                .and_then(|job| job.tasks.front())
                .and_then(|task| match &task.action {
                    timber::HaulAction::CrossCutCrew {
                        log_id,
                        pieces,
                        partner_id,
                        ..
                    } => Some((*log_id, *pieces, partner_id.clone())),
                    _ => None,
                });
            if let Some((log_id, pieces, partner_id)) = saw_partner {
                if !self.is_gathering_outdoors(&partner_id) {
                    saw_assistants.remove(&partner_id);
                    if let Some(log) = self.materials.log(log_id).cloned() {
                        let axe = self
                            .labour
                            .fell_tree(LabourTool::SteelAxe, log.diameter_m * 100.0)
                            .map_err(IslandLifeError::Labour)?;
                        let butt = log.butt_m();
                        let (distance_m, climb_m) = self.way_m(at, butt);
                        let walk_s = self
                            .labour
                            .walking_time_s(&body, distance_m, climb_m, 0.0)
                            .map_err(IslandLifeError::Labour)?;
                        let cut_s = f64::from(pieces - 1) * axe.duration_s;
                        let fallback_s = walk_s + cut_s;
                        let fallback_met = if fallback_s > 0.0 {
                            (walk_s * WALKING_MET + cut_s * axe.met) / fallback_s
                        } else {
                            WALKING_MET
                        };
                        if let Some(job) = self.hauling.get_mut(&id) {
                            let progress_s = job.worked_s;
                            if let Some(task) = job.tasks.front_mut() {
                                task.duration_s = progress_s.max(fallback_s);
                                task.met = fallback_met;
                                let solo_cross_cut = match &task.action {
                                    timber::HaulAction::CrossCutCrew {
                                        log_id,
                                        pieces,
                                        first_id,
                                        ..
                                    } => Some((*log_id, *pieces, *first_id)),
                                    _ => None,
                                };
                                if let Some((log_id, pieces, first_id)) = solo_cross_cut {
                                    task.action = timber::HaulAction::CrossCut {
                                        log_id,
                                        pieces,
                                        first_id,
                                    };
                                }
                            }
                        }
                    }
                }
            }

            // Between jobs, the person chooses for themselves whether to
            // haul a log lying on the ground or to fell a tree (R14).
            if !self.hauling.contains_key(&id) && !self.felling.contains_key(&id) {
                if let Some(job) = self.plan_haul(&id, at, &body, &saw_assistants)? {
                    if self.chooses_to_haul(&id, &job, at)? {
                        // Planning is only a preview. Reserve the exact piece-ID
                        // range after the founder accepts, never for a declined haul.
                        if let Some(task) = job.tasks.front() {
                            if let timber::HaulAction::CrossCutCrew {
                                partner_id,
                                partner_met,
                                ..
                            } = &task.action
                            {
                                let work_s = dt_s.min((task.duration_s - job.worked_s).max(0.0));
                                saw_assistants
                                    .insert(partner_id.clone(), (id.clone(), *partner_met, work_s));
                            }
                        }
                        self.reserve_haul_plan(&job);
                        self.hauling.insert(id.clone(), job);
                    }
                }
            }
            let met = if let Some(job) = self.hauling.get_mut(&id) {
                job.worked_s += dt_s;
                let met = job.tasks.front().map_or(WALKING_MET, |t| t.met);
                while let Some(task) = job.tasks.front() {
                    if job.worked_s + 1e-9 < task.duration_s {
                        break;
                    }
                    job.worked_s = (job.worked_s - task.duration_s).max(0.0);
                    let task = job.tasks.pop_front().expect("a front task");
                    done_tasks.push((id.clone(), task));
                }
                if job.tasks.is_empty() {
                    self.hauling.remove(&id);
                    self.came_of(&id, super::choice::Work::Haul, WORK_DONE);
                }
                met
            } else {
                // Fell: back to the tree already started, if it still
                // stands; otherwise, with the saw, the other end of it at
                // the nearest tree one founder is felling alone; otherwise
                // the nearest tree.
                let alone_at = |tree_id: u64| {
                    self.felling
                        .iter()
                        .filter(|(who, job)| **who != id && job.tree_id == tree_id)
                        .count()
                        == 1
                };
                let partner = || {
                    if !has_saw {
                        return None;
                    }
                    self.felling
                        .iter()
                        .filter(|(who, _)| **who != id)
                        .filter(|(_, job)| alone_at(job.tree_id))
                        .filter_map(|(_, job)| {
                            self.vegetation
                                .trees
                                .iter()
                                .find(|t| t.id == job.tree_id && t.alive)
                        })
                        .min_by(|a, b| {
                            let d = |t: &&super::local_vegetation::TreeInstance| {
                                (t.position_m.0 - at.0).powi(2) + (t.position_m.1 - at.1).powi(2)
                            };
                            d(a).total_cmp(&d(b)).then(a.id.cmp(&b.id))
                        })
                };
                let tree = self
                    .felling
                    .get(&id)
                    .and_then(|job| {
                        self.vegetation
                            .trees
                            .iter()
                            .find(|t| t.id == job.tree_id && t.alive)
                    })
                    .or_else(partner)
                    .or_else(|| self.vegetation.nearest_tree(at))
                    .map(|t| (t.id, t.stem_diameter_m, t.position_m));
                let Some((tree_id, diameter_m, tree_at)) = tree else {
                    if let Some(h) = self.humans.registry.get_human_mut(&id) {
                        h.labour_met = None;
                    }
                    continue;
                };
                // Two at one tree with the saw: the crosscut's time, else
                // the axe's.
                let sawyers = 1 + self
                    .felling
                    .iter()
                    .filter(|(who, job)| **who != id && job.tree_id == tree_id)
                    .count();
                let tool = if has_saw && sawyers >= 2 {
                    LabourTool::CrosscutSaw
                } else {
                    LabourTool::SteelAxe
                };
                let spec = self
                    .labour
                    .fell_tree(tool, diameter_m * 100.0)
                    .map_err(IslandLifeError::Labour)?;
                // The tree is where it stands: the job starts with the walk
                // to it from wherever the founder is, at the packs' pace.
                let distance_m = ((tree_at.0 - at.0).powi(2) + (tree_at.1 - at.1).powi(2)).sqrt();
                let walk_s = self
                    .labour
                    .walking_time_s(&body, distance_m, self.climb_m(at, tree_at), 0.0)
                    .map_err(IslandLifeError::Labour)?;
                let job = self.felling.entry(id.clone()).or_insert(FellingJob {
                    tree_id,
                    worked_s: 0.0,
                });
                if job.tree_id != tree_id {
                    *job = FellingJob {
                        tree_id,
                        worked_s: 0.0,
                    };
                }
                let met = if job.worked_s < walk_s {
                    WALKING_MET
                } else {
                    spec.met
                };
                job.worked_s += dt_s;
                // A beginner fells slower than the packs' practised hand
                // (R11).
                let felling_s = spec.duration_s
                    * self.skills.time_factor(
                        &self.learning,
                        &id,
                        Task::Felling,
                        self.sim_time_s as f64,
                    );
                let job = self.felling.get(&id).expect("inserted above");
                if job.worked_s >= walk_s + felling_s {
                    felled.push((id.clone(), tree_id));
                    self.came_of(&id, super::choice::Work::Fell, WORK_DONE);
                }
                met
            };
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
                .record(&self.physique_models, &id, met, dt_s, 0.0);
            self.at_work(&id, Trade::Forestry, dt_s);
            if let Some(h) = self.humans.registry.get_human_mut(&id) {
                h.labour_met = Some(met);
            }
        }
        if felled.is_empty() && done_tasks.is_empty() {
            return Ok(());
        }
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        self.audited(|life, ledger| {
            for (id, tree_id) in &felled {
                life.felling.remove(id);
                // Whoever was on the other end of the saw is done too, and
                // everyone at the tree has felled one more (R11).
                let mut fellers = vec![id.clone()];
                fellers.extend(
                    life.felling
                        .iter()
                        .filter(|(_, job)| job.tree_id == *tree_id)
                        .map(|(who, _)| who.clone()),
                );
                life.felling.retain(|_, job| job.tree_id != *tree_id);
                let now_s = life.sim_time_s as f64;
                for who in &fellers {
                    life.skills
                        .practise(&life.learning, who, Task::Felling, 1.0, now_s);
                }
                let Some(tree) = life
                    .vegetation
                    .trees
                    .iter()
                    .find(|t| t.id == *tree_id && t.alive)
                    .cloned()
                else {
                    continue;
                };
                // Conifer stands are softwood; every other forest here is
                // broadleaf.
                let group = match life.vegetation.biome_at(tree.position_m) {
                    Some(mk_core::biomes::BiomeType::BorealForest) => "softwoods",
                    _ => "hardwoods",
                };
                let (Ok(mc), Ok(sg)) = (
                    life.labour.green_moisture_content(group),
                    life.labour.basic_specific_gravity(group),
                ) else {
                    continue;
                };
                if let Ok(wood) = life
                    .vegetation
                    .fell_tree(*tree_id, &mut life.ecology, ledger)
                {
                    let log = timber::felled_log(
                        0,
                        tree.position_m,
                        timber::fall_heading_rad(*tree_id, &life.scenario.seed),
                        tree.stem_diameter_m,
                        tree.height_m,
                        wood.wood_kg,
                        wood.usable_carbon_kgc,
                        mc,
                        sg,
                    );
                    let at = super::humans::medium_cell_of(&life.domain, tree.position_m);
                    let cell = (
                        (at.row.max(0) as usize).min(rows - 1),
                        (at.col.max(0) as usize).min(cols - 1),
                    );
                    life.materials.receive_felled_log(
                        log,
                        &mut life.physical.hydrology,
                        cell,
                        area,
                        ledger,
                    );
                }
            }
            for (id, task) in &done_tasks {
                life.finish_haul_task(task, ledger);
                if let Some(p) = life.positions.0.get_mut(id) {
                    p.space = Space::Outdoors;
                    p.position_m = task.ends_at_m;
                }
                if let timber::HaulAction::CrossCutCrew { partner_id, .. } = &task.action {
                    if let Some(p) = life.positions.0.get_mut(partner_id) {
                        p.space = Space::Outdoors;
                        p.position_m = task.ends_at_m;
                    }
                    life.came_of(partner_id, super::choice::Work::Haul, WORK_DONE);
                }
            }
        })
    }

    /// The places a haul runs between: the garage's and the building
    /// workshop's outside doors (the workshop is where timber is kept and
    /// used), and how far it is from the workshop's door to the middle of
    /// its floor, where the wood is stacked.
    fn haul_site(&self) -> Option<timber::HaulSite> {
        use crate::organisms::property::PropertyBuildingKind as Kind;
        let layout = &self.placed.layout;
        let door_of = |kind: Kind| {
            let building = layout.buildings.iter().find(|b| b.kind == kind)?;
            let r = &building.rect_m;
            let centre = (0.5 * (r.x0 + r.x1), 0.5 * (r.y0 + r.y1));
            let door = layout
                .doors
                .iter()
                .find(|d| {
                    let inside = |s: &Space| match s {
                        Space::Inside(id) => layout
                            .spaces
                            .iter()
                            .any(|sp| sp.id == *id && sp.building_id == building.building_id),
                        Space::Outdoors => false,
                    };
                    (d.a == Space::Outdoors && inside(&d.b))
                        || (d.b == Space::Outdoors && inside(&d.a))
                })
                .map_or(centre, |d| d.position_m);
            Some((door, centre))
        };
        let (garage_m, _) = door_of(Kind::Garage)?;
        let (store_m, store_centre) = door_of(Kind::Workshop)?;
        // A vehicle stays where it was last left.
        let stands = |name: &str| {
            self.energy
                .vehicle_named(name)
                .and_then(|v| v.stands_at_m)
                .unwrap_or(garage_m)
        };
        Some(timber::HaulSite {
            garage_m,
            ute_m: stands(HAUL_UTE),
            excavator_m: stands(HAUL_EXCAVATOR),
            store_m,
            store_carry_m: (store_centre.0 - store_m.0).hypot(store_centre.1 - store_m.1),
        })
    }

    /// The climb (m) walking straight from `from` to `to` over the ground:
    /// the estate patch's terrain where the walk crosses it, the medium
    /// grid's elsewhere, sampled every patch cell (§1c routes).
    pub(super) fn climb_m(&self, from: (f64, f64), to: (f64, f64)) -> f64 {
        let layout = &self.placed.layout;
        let elevation = &self.physical.geophysics.elevation_m;
        let medium_m = self.domain.cell_size_m(DomainLevel::Medium);
        timber::ascent_m(
            |p| layout.ground_m(elevation, medium_m, p),
            from,
            to,
            layout.patch.cell_size_m,
        )
    }

    /// The distance and climb (m) of the way from `from` to `to`: straight
    /// where nothing is in the way, otherwise round the estate's buildings
    /// and the sea (D40). Where no way round is found the straight line
    /// stands.
    pub(super) fn way_m(&self, from: (f64, f64), to: (f64, f64)) -> (f64, f64) {
        let layout = &self.placed.layout;
        let elevation = &self.physical.geophysics.elevation_m;
        let medium_m = self.domain.cell_size_m(DomainLevel::Medium);
        let step_m = layout.patch.cell_size_m;
        let straight = ((from.0 - to.0).hypot(from.1 - to.1), self.climb_m(from, to));
        let dry = |p: (f64, f64)| {
            let h = layout.ground_m(elevation, medium_m, p);
            (h > 0.0).then_some(h)
        };
        let blocked = layout
            .buildings
            .iter()
            .any(|b| b.rect_m.crossed_by(from, to))
            || !timber::line_is_open(&dry, from, to, step_m);
        if !blocked {
            return straight;
        }
        let passable = |p: (f64, f64)| {
            // A door is in its building's wall: the way starts and ends there.
            if p != from && p != to && layout.buildings.iter().any(|b| b.rect_m.contains(p.0, p.1))
            {
                return None;
            }
            dry(p)
        };
        // No source gives the steepest ground these vehicles climb, so no
        // grade is refused; the search still prefers the gentler way.
        timber::terrain_route(passable, from, to, step_m, f64::MAX)
            .map_or(straight, |r| (r.distance_m.max(straight.0), r.ascent_m))
    }

    /// Whether `id`, free to choose, hauls the log `job` would move rather
    /// than fell the nearest tree. Both keep the house in wood, so the
    /// need is the same; what differs is the effort, as each job's MET
    /// against the harder of the two, and the person's own liking and
    /// calling (R14, D68).
    fn chooses_to_haul(
        &mut self,
        id: &str,
        job: &HaulJob,
        at: (f64, f64),
    ) -> Result<bool, IslandLifeError> {
        use super::choice::{draw, Candidate, Work};
        let Some(tree) = self.vegetation.nearest_tree(at) else {
            return Ok(true);
        };
        let fell_met = self
            .labour
            .fell_tree(LabourTool::SteelAxe, tree.stem_diameter_m * 100.0)
            .map_err(IslandLifeError::Labour)?
            .met;
        let (s, m) = job.tasks.iter().fold((0.0, 0.0), |(s, m), t| {
            (s + t.duration_s, m + t.met * t.duration_s)
        });
        let haul_met = if s > 0.0 { m / s } else { WALKING_MET };
        let hardest = fell_met.max(haul_met).max(f64::MIN_POSITIVE);
        let candidates = [
            Candidate {
                work: Work::Haul,
                need: 0.5,
                effort: haul_met / hardest,
            },
            Candidate {
                work: Work::Fell,
                need: 0.5,
                effort: fell_met / hardest,
            },
        ];
        let seed = self.scenario.seed;
        let noise = [0, 1].map(|k| draw(&seed, &format!("choice:{id}:{}:{k}", self.sim_time_s)));
        Ok(self.will_of(id).choose(&candidates, 0.0, &noise) != Some(Work::Fell))
    }

    fn openness(&self, id: &str) -> f64 {
        self.humans.registry.get_human(id).map_or(0.0, |h| {
            crate::humans::genetics::GeneticsSnapshot::from_profile(&h.profile).openness
        })
    }

    /// `id`'s own will, made on first use from their inherited openness.
    pub(super) fn will_of(&mut self, id: &str) -> &mut super::choice::Will {
        let openness = self.openness(id);
        self.wills.of(&self.scenario.seed, id, openness)
    }

    /// What came of a day's `work` for `id`: they like it more or less for
    /// it, and what went well is more what they want to be (R14).
    pub(super) fn came_of(&mut self, id: &str, work: super::choice::Work, outcome: f64) {
        let day = self.sim_time_s / 86_400;
        self.will_of(id).learn_on(day, work, outcome);
    }

    /// Which work draws each grown member of the founders' household, who
    /// have the estate's tools and so more than one kind to choose from.
    fn work_pulls(&self) -> BTreeMap<String, super::choice::WorkPull> {
        self.humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| !self.townsfolk.contains(h.agent_id()))
            .filter(|h| {
                h.development.age_years >= super::embodiment::MINIMUM_ADULT_CONSENT_AGE_YEARS
            })
            .map(|h| {
                let id = h.agent_id();
                (id.to_string(), self.what_they_want(id).work_pull())
            })
            .collect()
    }

    /// What `id` wants to become and has come to like, to look at.
    pub fn what_they_want(&self, id: &str) -> super::choice::Will {
        self.wills.view(&self.scenario.seed, id, self.openness(id))
    }

    /// The tasks `id` has done, and what share of a practised hand's pace
    /// they work at now.
    pub fn how_good_they_are(&self, id: &str) -> Vec<(Task, f64)> {
        let now_s = self.sim_time_s as f64;
        let tasks = self.skills.0.get(id).into_iter().flat_map(|s| s.keys());
        tasks
            .map(|task| {
                let slow = self.skills.time_factor(&self.learning, id, *task, now_s);
                (*task, 1.0 / slow)
            })
            .collect()
    }

    /// Whether a founder is gathering outdoors and can assist a saw crew.
    fn is_gathering_outdoors(&self, id: &str) -> bool {
        self.humans.registry.get_human(id).is_some_and(|human| {
            matches!(human.profile.status, mk_core::human::HumanStatus::Alive)
                && human.economy_action.kind == crate::humans::ActionKind::Gather
        }) && self
            .positions
            .0
            .get(id)
            .is_some_and(|position| position.space == Space::Outdoors)
    }

    /// The quickest haul of the log on the ground nearest at that no
    /// founder is already moving, or None if there is none.
    fn plan_haul(
        &self,
        primary_id: &str,
        at: (f64, f64),
        body: &LabourBody,
        assigned_saw_assistants: &BTreeMap<String, (String, f64, f64)>,
    ) -> Result<Option<timber::HaulJob>, IslandLifeError> {
        let mut claimed: std::collections::BTreeSet<u64> =
            self.hauling.values().map(|j| j.log_id).collect();
        // After a cross-cut the original source log is gone, but the primary
        // still owns every piece referenced by its outstanding haul tasks.
        // Keep an assistant from re-claiming those pieces on the next tick.
        for job in self.hauling.values() {
            for task in &job.tasks {
                match &task.action {
                    timber::HaulAction::Drive { logs, .. }
                    | timber::HaulAction::Load { logs, .. }
                    | timber::HaulAction::Unload { logs } => {
                        claimed.extend(logs.iter().copied());
                    }
                    timber::HaulAction::CrossCut { log_id, .. }
                    | timber::HaulAction::CrossCutCrew { log_id, .. }
                    | timber::HaulAction::CarryToStore { log_id }
                    | timber::HaulAction::Lift { log_id, .. }
                    | timber::HaulAction::SetDown { log_id } => {
                        claimed.insert(*log_id);
                    }
                    timber::HaulAction::Track {
                        log: Some(log_id), ..
                    } => {
                        claimed.insert(*log_id);
                    }
                    _ => {}
                }
            }
        }
        let Some(log) = self
            .materials
            .logs()
            .filter(|l| l.place == timber::LogPlace::Ground && !claimed.contains(&l.id))
            .min_by(|a, b| {
                let d = |l: &timber::Log| (l.position_m.0 - at.0).hypot(l.position_m.1 - at.1);
                d(a).total_cmp(&d(b)).then(a.id.cmp(&b.id))
            })
            .cloned()
        else {
            return Ok(None);
        };
        let Some(site) = self.haul_site() else {
            return Ok(None);
        };
        let road = |name: &str| {
            let v = self.energy.vehicle_named(name)?;
            Some(timber::RoadVehicle {
                item_id: v.item_id,
                litres: v.litres,
                litres_per_km: self
                    .energy
                    .litres_per_km(v.item_id, super::energy::Surface::OffRoadTrack)?,
            })
        };
        let tracked = |name: &str| {
            let v = self.energy.vehicle_named(name)?;
            Some(timber::TrackedMachine {
                item_id: v.item_id,
                litres: v.litres,
                litres_per_hour: self.energy.litres_per_hour(v.item_id)?,
            })
        };
        // A vehicle another founder is hauling with is not in the garage.
        let in_use = |method: timber::HaulMethod| self.hauling.values().any(|j| j.method == method);
        let fleet = timber::Fleet {
            ute: road(HAUL_UTE).filter(|_| !in_use(timber::HaulMethod::Ute)),
            excavator: tracked(HAUL_EXCAVATOR).filter(|_| !in_use(timber::HaulMethod::Excavator)),
        };
        // Preview from the next id without consuming it. The conserved
        // residual can make a haul plan cut more pieces than the average-based
        // estimate, so reserve the largest actual CrossCut range only after
        // every candidate plan has been built.
        let first = self.materials.next_log_id();
        // The plans ask for the same few ways over and over.
        let known = std::cell::RefCell::new(BTreeMap::new());
        let route = |from: (f64, f64), to: (f64, f64)| {
            let bits = |p: (f64, f64)| (p.0.to_bits(), p.1.to_bits());
            *known
                .borrow_mut()
                .entry((bits(from), bits(to)))
                .or_insert_with(|| self.way_m(from, to))
        };
        let plans =
            timber::haul_plans_routed(&log, at, body, &self.labour, &site, &fleet, first, &route)
                .map_err(IslandLifeError::Labour)?;
        let Some(mut selected) = timber::quickest(plans) else {
            return Ok(None);
        };

        // The Ute's first task can use the shed's two-person crosscut saw.
        // The lower-sorted founder owns the single persisted haul job; the
        // partner's body is charged separately by work() for the same task.
        if selected.method == timber::HaulMethod::Ute && self.estate_has_tool(FELLING_SAW) {
            let butt = log.butt_m();
            let partner = self
                .humans
                .registry
                .iter()
                .filter(|human| human.agent_id() > primary_id)
                .filter(|human| !self.townsfolk.contains(human.agent_id()))
                .filter(|human| matches!(human.profile.status, mk_core::human::HumanStatus::Alive))
                .filter(|human| human.economy_action.kind == crate::humans::ActionKind::Gather)
                .filter(|human| {
                    let id = human.agent_id();
                    !self.hauling.contains_key(id)
                        && !self.felling.contains_key(id)
                        && !self.mining.contains_key(id)
                        && !self.foraging.contains_key(id)
                        && !self.water_trips.contains_key(id)
                        && !assigned_saw_assistants.contains_key(id)
                })
                .filter_map(|human| {
                    let position = self.positions.0.get(human.agent_id())?;
                    (position.space == Space::Outdoors).then(|| {
                        (
                            human.agent_id().to_string(),
                            LabourBody::from_human(human),
                            position.position_m,
                        )
                    })
                })
                .min_by(|a, b| {
                    let da = (a.2 .0 - butt.0).hypot(a.2 .1 - butt.1);
                    let db = (b.2 .0 - butt.0).hypot(b.2 .1 - butt.1);
                    da.total_cmp(&db).then(a.0.cmp(&b.0))
                });

            if let Some((partner_id, partner_body, partner_at)) = partner {
                let cross_cut = selected.tasks.front().and_then(|task| match &task.action {
                    timber::HaulAction::CrossCut {
                        log_id: task_log_id,
                        pieces,
                        first_id,
                        ..
                    } if *task_log_id == log.id => Some((*pieces, *first_id, task.duration_s)),
                    _ => None,
                });
                if let Some((pieces, first_id, axe_task_s)) = cross_cut {
                    if pieces > 1 {
                        let saw = self
                            .labour
                            .fell_tree(LabourTool::CrosscutSaw, log.diameter_m * 100.0)
                            .map_err(IslandLifeError::Labour)?;
                        let (primary_distance, primary_climb) = route(at, butt);
                        let (partner_distance, partner_climb) = route(partner_at, butt);
                        let primary_walk_s = self
                            .labour
                            .walking_time_s(body, primary_distance, primary_climb, 0.0)
                            .map_err(IslandLifeError::Labour)?;
                        let partner_walk_s = self
                            .labour
                            .walking_time_s(&partner_body, partner_distance, partner_climb, 0.0)
                            .map_err(IslandLifeError::Labour)?;
                        let crew_walk_s = primary_walk_s.max(partner_walk_s);
                        let saw_cut_s = f64::from(pieces - 1) * saw.duration_s;
                        let crew_duration_s = crew_walk_s + saw_cut_s;
                        if crew_duration_s + 1e-9 < axe_task_s && crew_duration_s > 0.0 {
                            let awake_met = self
                                .labour
                                .met(AWAKE_AT_HOME_ACTIVITY)
                                .map_err(IslandLifeError::Labour)?;
                            let blended_met = |walk_s: f64| {
                                let wait_s = (crew_walk_s - walk_s).max(0.0);
                                (walk_s * WALKING_MET + wait_s * awake_met + saw_cut_s * saw.met)
                                    / crew_duration_s
                            };
                            if let Some(task) = selected.tasks.front_mut() {
                                task.duration_s = crew_duration_s;
                                task.met = blended_met(primary_walk_s);
                                task.action = timber::HaulAction::CrossCutCrew {
                                    log_id: log.id,
                                    pieces,
                                    first_id,
                                    partner_id,
                                    partner_met: blended_met(partner_walk_s),
                                };
                            }
                        }
                    }
                }
            }
        }

        // Planning only previews the current allocator range. The range is
        // reserved later, after the founder chooses this haul over felling.
        for task in &selected.tasks {
            if let timber::HaulAction::CrossCut { first_id, .. }
            | timber::HaulAction::CrossCutCrew { first_id, .. } = &task.action
            {
                assert_eq!(
                    *first_id, first,
                    "selected haul must use the previewed piece-id range"
                );
            }
        }
        Ok(Some(selected))
    }

    /// Reserve only the exact CrossCut range in a plan the founder accepted.
    /// Called by the work loop after chooses_to_haul returns true.
    fn reserve_haul_plan(&mut self, job: &timber::HaulJob) {
        let mut planned_first_id = None;
        let piece_count = job
            .tasks
            .iter()
            .filter_map(|task| match &task.action {
                timber::HaulAction::CrossCut {
                    pieces, first_id, ..
                }
                | timber::HaulAction::CrossCutCrew {
                    pieces, first_id, ..
                } => {
                    if let Some(expected) = planned_first_id {
                        assert_eq!(
                            *first_id, expected,
                            "one haul must use a single contiguous piece-id range"
                        );
                    } else {
                        planned_first_id = Some(*first_id);
                    }
                    Some(u64::from(*pieces))
                }
                _ => None,
            })
            .max()
            .unwrap_or(0);
        if piece_count == 0 {
            return;
        }

        let first = planned_first_id.expect("a CrossCut range has a first piece id");
        assert_eq!(
            self.materials.next_log_id(),
            first,
            "single-writer haul acceptance must still own the previewed id range"
        );
        let reserved_first = self.materials.reserve_log_ids(piece_count);
        assert_eq!(
            reserved_first, first,
            "accepted haul must reserve the range it previewed"
        );
    }

    /// `id` will never finish their haul. The vehicle stays where they left
    /// it, and what was on it is a log on the ground there again, for
    /// somebody else to move.
    fn drop_haul(&mut self, id: &str) {
        let Some(job) = self.hauling.remove(id) else {
            return;
        };
        let vehicle = match job.method {
            timber::HaulMethod::Ute => self.energy.vehicle_named(HAUL_UTE),
            timber::HaulMethod::Excavator => self.energy.vehicle_named(HAUL_EXCAVATOR),
            timber::HaulMethod::OnFoot => None,
        }
        .map(|v| v.item_id);
        let Some(vehicle) = vehicle else {
            return;
        };
        let aboard: Vec<u64> = self
            .materials
            .logs()
            .filter(|l| l.place == timber::LogPlace::Vehicle(vehicle))
            .map(|l| l.id)
            .collect();
        for log_id in aboard {
            if let Some(log) = self.materials.log_mut(log_id) {
                log.place = timber::LogPlace::Ground;
            }
        }
    }

    /// What a finished haul task does to the world.
    fn finish_haul_task(&mut self, task: &HaulTask, ledger: &mut Ledger) {
        use timber::{HaulAction, LogPlace};
        let mut put = |ids: &[u64], place: LogPlace, at: Option<(f64, f64)>| {
            for id in ids {
                if let Some(log) = self.materials.log_mut(*id) {
                    log.place = place;
                    if let Some(at) = at {
                        log.position_m = at;
                    }
                }
            }
        };
        match &task.action {
            HaulAction::Walk => {}
            HaulAction::CrossCut {
                log_id,
                pieces,
                first_id,
            }
            | HaulAction::CrossCutCrew {
                log_id,
                pieces,
                first_id,
                ..
            } => {
                assert!(
                    self.materials.restore_pending_cross_cut_ids(*log_id, *pieces, *first_id),
                    "an active persisted cross-cut must reference a live source and an allocated, unconsumed piece-id range"
                );
                assert!(
                    self.materials.cross_cut_log(*log_id, *pieces, *first_id),
                    "a planned cross-cut must have its source log and a collision-free reserved piece-id range"
                );
            }
            HaulAction::Load { vehicle_id, logs } => {
                put(logs, LogPlace::Vehicle(*vehicle_id), None);
            }
            HaulAction::Drive {
                vehicle_id,
                km,
                logs,
            } => {
                put(logs, LogPlace::Vehicle(*vehicle_id), Some(task.ends_at_m));
                self.energy.drive_km(
                    *vehicle_id,
                    super::energy::Surface::OffRoadTrack,
                    *km,
                    ledger,
                );
                self.energy.leave_vehicle(*vehicle_id, task.ends_at_m);
            }
            HaulAction::Unload { logs } => put(logs, LogPlace::Stored, Some(task.ends_at_m)),
            HaulAction::CarryToStore { log_id } => {
                put(&[*log_id], LogPlace::Stored, Some(task.ends_at_m));
            }
            HaulAction::Track {
                vehicle_id,
                hours,
                log,
            } => {
                if let Some(log) = log {
                    put(
                        &[*log],
                        LogPlace::Vehicle(*vehicle_id),
                        Some(task.ends_at_m),
                    );
                }
                self.energy.run_engine_hours(*vehicle_id, *hours, ledger);
                self.energy.leave_vehicle(*vehicle_id, task.ends_at_m);
            }
            HaulAction::Lift { vehicle_id, log_id } => {
                put(&[*log_id], LogPlace::Vehicle(*vehicle_id), None);
                self.energy
                    .run_engine_hours(*vehicle_id, task.duration_s / 3_600.0, ledger);
            }
            HaulAction::SetDown { log_id } => {
                put(&[*log_id], LogPlace::Stored, Some(task.ends_at_m));
                if let Some(id) = self.energy.vehicle_named(HAUL_EXCAVATOR).map(|v| v.item_id) {
                    self.energy
                        .run_engine_hours(id, task.duration_s / 3_600.0, ledger);
                }
            }
        }
    }

    /// Whether the founders' estate holds a tool of this name.
    fn estate_has_tool(&self, name: &str) -> bool {
        self.placed
            .property
            .properties
            .iter()
            .filter(|p| p.owner_agent_ids.iter().any(|i| i == "Gem-D"))
            .flat_map(|p| p.items.iter())
            .any(|item| item.name == name)
    }

    /// Feed and water every living founder who is eating or drinking right
    /// now — the ones whose own choice this substep was to go and eat
    /// (`humans::lifecycle::is_eating`) or drink (`is_drinking`), the same
    /// choice that lets their needs take in food or water.
    ///
    /// A meal is what its eater has actually burned since the last one, not
    /// a fixed portion: the hourly tick records the carbon each of them
    /// respires, and the harvest asks the food cell for exactly the plant
    /// matter that carbon takes to replace. That harvest is a trip (R3,
    /// [`ForageTrip`]): it is eaten when the gathering is done, not here.
    /// Intake and expenditure come from
    /// one model, so an adult who eats holds steady by construction, and one
    /// who does not carries the debt until they do. A drink is the same for
    /// water, at [`WATER_KG_PER_KCAL`] of what was burned.
    fn meals(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let drinkers: Vec<(String, f64)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            // Out on the sea there is nothing to pick, and salt water is no drink.
            .filter(|h| !self.actions.afloat(h.agent_id()))
            .filter(|h| crate::humans::lifecycle::is_drinking(h.economy_action.kind))
            .filter_map(|h| {
                let owed = self.lost_since_drink.get(h.agent_id()).copied()?;
                (owed > 0.0).then(|| (h.agent_id().to_string(), owed))
            })
            .collect();
        // Small children do not feed themselves.
        let sent_out = self.feed_small_children(dt_s)?;
        let eaters: Vec<(String, f64)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| !self.actions.afloat(h.agent_id()))
            .filter(|h| !self.foraging.contains_key(h.agent_id()))
            .filter(|h| h.development.age_years >= DEPENDENT_AGE_YEARS)
            .filter(|h| {
                crate::humans::lifecycle::is_eating(h.economy_action.kind)
                    || h.economy_action.kind == crate::humans::ActionKind::Buy
                    || sent_out.contains(h.agent_id())
                    || (self.at_table.contains(h.agent_id())
                        && !h.circadian.asleep
                        && !self.water_trips.contains_key(h.agent_id()))
            })
            .filter_map(|h| {
                let owed = self
                    .respired_since_meal
                    .get(h.agent_id())
                    .copied()
                    .unwrap_or(0.0);
                (owed > 0.0 || sent_out.contains(h.agent_id()))
                    .then(|| (h.agent_id().to_string(), owed))
            })
            .collect();
        if eaters.is_empty() && drinkers.is_empty() {
            return Ok(());
        }
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        // A meal has to be gathered first (R3): a trip to the nearest cell
        // with food in reach, the hours its picking takes, and the meal at
        // the end of it (`foraging_step`).
        //
        // At home the household eats from its store first, and when the
        // store is empty one of them goes out for everyone at home: foragers
        // "collect food for their family each day" (Kelly 2013, p.96), so
        // the trip gathers what the household owes and a day's food besides,
        // carries it back and puts it in the store. Whoever finishes a
        // meal and leaves less than `STORE_LOW_DAYS` goes out for more.
        // While a trip is out, the others at home eat what is there or wait.
        let carbon_per_kg = composition(Material::PlantFood).carbon_per_kg;
        for (id, owed_kgc) in &eaters {
            let stands = self.standing_cell(id, rows, cols);
            let mut owed_kgc = *owed_kgc;
            let at_home = self.is_at_home(id, stands);
            let chose_to_eat = self
                .humans
                .registry
                .get_human(id)
                .is_some_and(|h| crate::humans::lifecycle::is_eating(h.economy_action.kind));
            // An external agent's person can go shopping without being asked
            // whether they are hungry.
            let shopping_only = self
                .humans
                .registry
                .get_human(id)
                .is_some_and(|h| h.economy_action.kind == crate::humans::ActionKind::Buy);
            let was_at_table = self.at_table.remove(id);
            // The townspeople's own larders are at their homes in the town.
            let townsperson = self.townsfolk.contains(id);
            let in_town = townsperson && self.home_cell(id) == Some(stands);
            let larder = if townsperson {
                self.larder_for(id)
            } else {
                None
            };
            let store_kg = match &larder {
                _ if at_home => self.pantry_kg(),
                Some((owner, food)) if in_town => self
                    .society
                    .holding(owner, *food)
                    .min(self.materials.stock_kg(*food)),
                _ => 0.0,
            };
            let food = match &larder {
                Some((_, food)) if !at_home => *food,
                _ => Material::PlantFood,
            };
            let store_kg = if (at_home || in_town) && store_kg > 0.0 && !shopping_only {
                let ready_kg = if at_home {
                    self.cook_or_serve(id, dt_s)?
                } else {
                    let ready_kgc = self.cook_or_serve_in_town(id, dt_s)?;
                    store_kg.min(ready_kgc / composition(food).carbon_per_kg)
                };
                if ready_kg <= 0.0 {
                    // Dinner is on the stove.
                    self.at_table.insert(id.clone());
                    continue;
                }
                ready_kg
            } else {
                store_kg
            };
            if store_kg > 0.0 && !shopping_only {
                let owner = larder.as_ref().map(|(owner, _)| owner.as_str());
                owed_kgc = self.eat_from_store(id, owner, food, store_kg, dt_s)?;
                // Whoever sits down to a meal finishes it, whatever else
                // crosses their mind meanwhile.
                if owed_kgc > 0.0 {
                    self.at_table.insert(id.clone());
                }
                let left_kgc = self.pantry_kg() * carbon_per_kg;
                if in_town
                    || owed_kgc > 0.0
                    || left_kgc >= STORE_LOW_DAYS * self.household_day_kgc(rows, cols)?
                    || self.actions.has_active(id)
                {
                    continue;
                }
            } else if was_at_table && !chose_to_eat && !shopping_only {
                // They got up, or the food ran out.
                continue;
            }
            let hungry = self
                .humans
                .registry
                .get_human(id)
                .is_some_and(|h| h.needs.hunger >= HUNGRY);
            let someone_out = self.foraging.values().any(|t| t.from_home);
            if at_home && someone_out && !hungry {
                continue;
            }
            // There is food at home, and home is near: they go and eat it.
            let home = self.placed.location;
            if !at_home
                && self.is_at_home(id, home)
                && self.pantry_kg() > 0.0
                && !self.actions.has_active(id)
                && self.within_a_days_walk(stands, home)
            {
                self.plan_forage(id, stands, home, 0.0)?;
                continue;
            }
            // So does someone from the town with food there, or the money for
            // it.
            let can_buy = self.can_buy_food(id);
            if let Some(town) = self.home_cell(id).filter(|town| {
                townsperson
                    && !in_town
                    && (larder.is_some() || can_buy)
                    && !self.actions.has_active(id)
                    && self.within_a_days_walk(stands, *town)
            }) {
                self.plan_forage(id, stands, town, 0.0)?;
                continue;
            }
            // Where there is a choice, they take the quicker way to a meal.
            let shop = if can_buy && (in_town || at_home) && !self.actions.has_active(id) {
                self.shopping_trip(id, stands)?
            } else {
                None
            };
            let trip_s = |t: &ForageTrip| t.out_s + t.forage_s + t.back_s;
            if shopping_only {
                if let Some(shop) = shop {
                    self.foraging.insert(id.clone(), shop);
                }
                continue;
            }
            self.look_around(id);
            let wanted = if !at_home {
                owed_kgc + self.small_children_owe_kgc(id)
            } else if someone_out {
                // Somebody is seeing to the others: theirs, and a day's.
                owed_kgc + self.quiet_day_kgc(id)?
            } else {
                self.household_owed_kgc(rows, cols) + self.household_day_kgc(rows, cols)?
            };
            let Some(cell) = self.quickest_known_food(id, stands, wanted)? else {
                match shop {
                    Some(shop) => {
                        self.foraging.insert(id.clone(), shop);
                    }
                    None => {
                        self.shortfalls.food += 1;
                        self.go_looking_for_food(id, stands)?;
                    }
                }
                continue;
            };
            self.plan_forage(id, stands, cell, wanted)?;
            if let (Some(shop), Some(gather)) = (shop, self.foraging.get(id)) {
                if trip_s(&shop) < trip_s(gather) {
                    self.foraging.insert(id.clone(), shop);
                }
            }
        }
        self.drink(&drinkers, false, dt_s)
    }

    /// `id` eats for `dt_s` from `store_kg` of `food` kept at home, or in the
    /// larder of `owner`: a meal takes the time a meal takes. Returns what
    /// they still owe (kg C).
    pub(super) fn eat_from_store(
        &mut self,
        id: &str,
        owner: Option<&str>,
        food: Material,
        store_kg: f64,
        dt_s: f64,
    ) -> Result<f64, IslandLifeError> {
        let owed_kgc = self.respired_since_meal.get(id).copied().unwrap_or(0.0);
        let carbon_per_kg = composition(food).carbon_per_kg;
        let kg = (owed_kgc.min(self.eats_kgc(id, dt_s)?) / carbon_per_kg).min(store_kg);
        let mut eaten = 0.0;
        self.audited(|life, ledger| {
            if life.materials.eat(id, food, kg, ledger).is_ok() {
                eaten = kg;
            }
        })?;
        if let Some(burner) = self.wood_burner.as_mut().filter(|_| owner.is_none()) {
            let kitchen = &mut burner.kitchen;
            kitchen.cooked_kg = (kitchen.cooked_kg - eaten).max(0.0);
        }
        if let Some(owner) = owner {
            self.society
                .debit_holding(owner, food, eaten)
                .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
            self.off_the_table(id, eaten * carbon_per_kg);
        }
        self.feed_body(id, eaten * carbon_per_kg, owed_kgc);
        self.water_from_food(id, food, eaten);
        let mut left_kgc = (owed_kgc - eaten * carbon_per_kg).max(0.0);
        if left_kgc <= FOOD_NEED_ROUNDING_EPSILON_KGC {
            left_kgc = 0.0;
        }
        self.respired_since_meal.insert(id.to_string(), left_kgc);
        Ok(left_kgc)
    }

    /// Whoever has eaten since this last ran drinks with their meal, if
    /// there is water where they eat: when and how much people drink is
    /// mostly decided by eating (de Castro 1988, Physiol Behav 43:705-714).
    pub(super) fn drink_with_meals(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let dining: Vec<(String, f64)> = std::mem::take(&mut self.ate)
            .into_iter()
            .filter(|id| {
                self.humans.registry.get_human(id).is_some_and(|h| {
                    matches!(h.profile.status, mk_core::human::HumanStatus::Alive)
                        && !crate::humans::lifecycle::is_drinking(h.economy_action.kind)
                })
            })
            .filter_map(|id| {
                let owed = self.lost_since_drink.get(&id).copied()?;
                (owed > 0.0).then_some((id, owed))
            })
            .collect();
        self.drink(&dining, true, dt_s)
    }

    /// Everyone in `drinkers` drinks towards the water they owe, no faster
    /// than they can swallow. Those `at_a_meal` do not leave it for water.
    fn drink(
        &mut self,
        drinkers: &[(String, f64)],
        at_a_meal: bool,
        dt_s: f64,
    ) -> Result<(), IslandLifeError> {
        if drinkers.is_empty() {
            return Ok(());
        }
        let mouthful_kg = crate::humans::needs::DRINKING_ML_PER_SECOND / 1_000.0 * dt_s;
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        self.audited(|life, ledger| {
            // The body's water in the ledger is what passes through it, not
            // its standing stock, so a drink is drawn, drunk and its owed
            // losses booked together: excretion to the soil, breath and
            // sweat to the air.
            for (id, all_owed_kg) in drinkers {
                let all_owed_kg = *all_owed_kg;
                let owed_kg = &all_owed_kg.min(mouthful_kg);
                // Someone out gathering is where they are picking.
                let picking = life.foraging.get(id).filter(|_| at_a_meal).map(|t| t.cell);
                let stands = picking.unwrap_or_else(|| life.standing_cell(id, rows, cols));
                let at_home = picking.is_none() && life.is_at_home(id, stands);
                // At home, the tap: the tank's water is already in the
                // stock, so drinking it moves it from the tank into the body.
                let mut from_tank = 0.0;
                if at_home && life.materials.is_registered(id) {
                    if let Some(tank) = life.household_water.as_mut() {
                        let kg = tank.draw(*owed_kg);
                        if kg > 0.0 && life.materials.drink(id, kg).is_ok() {
                            from_tank = kg;
                            let _ = life.materials.lose_water(
                                id,
                                kg,
                                EXCRETION_TO_SOIL_FRACTION,
                                &mut life.physical.hydrology,
                                stands,
                                area,
                                ledger,
                            );
                            *life.water_drunk_kg.entry(id.clone()).or_insert(0.0) += kg;
                            life.water_body(id, kg, all_owed_kg);
                            life.lost_since_drink
                                .insert(id.clone(), (all_owed_kg - kg).max(0.0));
                            if kg + 1e-9 >= *owed_kg {
                                continue;
                            }
                        }
                    }
                }
                // Away from home, or the tank is dry. Water where they stand
                // is drunk there; water within reach has to be walked to
                // (realism R1b): a trip that takes the packs' walking time and
                // ends in a drink at the source, so nothing is drunk here.
                let owed_kg = &(*owed_kg - from_tank);
                let still_owed_kg = all_owed_kg - from_tank;
                // At home the estate's own cell is not the tap: its water is
                // still a walk from the house.
                let tap = if picking.is_none() {
                    life.tap_of(id, stands)
                } else {
                    None
                };
                let mut drawn = if at_home {
                    Err(MaterialError::DryCell)
                } else {
                    life.materials.gather_water(
                        *owed_kg,
                        &mut life.physical.hydrology,
                        tap.unwrap_or(stands),
                        area,
                        ledger,
                    )
                };
                if let (Ok(kg), Some(_)) = (&drawn, tap) {
                    life.meter_water(id, *kg);
                }
                if drawn.is_ok() {
                    life.water_trips.remove(id);
                } else if life.water_trips.contains_key(id) || at_a_meal {
                    // Nobody leaves a meal to fetch water.
                    continue;
                } else if let Some(source) = life
                    .water_source_near(stands, rows, cols, area)
                    .or_else(|| life.nearest_known_water(id, stands))
                {
                    if life.plan_water_trip(id, stands, source).is_some() {
                        continue;
                    }
                }
                // Nothing wet in reach: dig for water where they stand (the
                // needs model counts soil moisture as water access too).
                if drawn.is_err() {
                    drawn = life.materials.gather_soil_water(
                        *owed_kg,
                        &mut life.physical.hydrology,
                        stands,
                        area,
                        ledger,
                    );
                }
                match drawn {
                    Ok(kg) => {
                        if life.materials.drink(id, kg).is_ok() {
                            let _ = life.materials.lose_water(
                                id,
                                kg,
                                EXCRETION_TO_SOIL_FRACTION,
                                &mut life.physical.hydrology,
                                stands,
                                area,
                                ledger,
                            );
                            *life.water_drunk_kg.entry(id.clone()).or_insert(0.0) += kg;
                            life.water_body(id, kg, still_owed_kg);
                            life.lost_since_drink
                                .insert(id.clone(), (still_owed_kg - kg).max(0.0));
                        }
                    }
                    Err(_) => life.shortfalls.water += 1,
                }
            }
        })
    }

    /// `id` has eaten `eaten_kgc` of carbon in food, of the `owed_kgc` they
    /// burned since their last full meal: their body gets that share back.
    /// Nothing else on the island feeds anyone who can feed themselves, so
    /// whoever finds no food lives on their stores and then starves.
    pub(super) fn feed_body(&mut self, id: &str, eaten_kgc: f64, owed_kgc: f64) {
        if eaten_kgc <= 0.0 || owed_kgc <= 0.0 {
            return;
        }
        if let Some(h) = self.humans.registry.get_human_mut(id) {
            h.needs.take_meal(eaten_kgc / owed_kgc);
            self.ate.insert(id.to_string());
        }
    }

    /// Everyone alive and awake takes in what is around them.
    fn everyone_looks_around(&mut self) {
        let awake: Vec<String> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| !h.circadian.asleep)
            .map(|h| h.agent_id().to_string())
            .collect();
        for id in awake {
            self.look_around(&id);
        }
    }

    /// Whoever has just talked for `dt_s` is that much closer, and has told
    /// the other of somewhere to eat and to drink, and shown them how to do
    /// something they do well. Children too young to go anywhere by
    /// themselves neither tell nor are told.
    fn talkers_grow_closer_and_tell(&mut self, dt_s: f64) {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        for (a, b) in self.humans.take_talking() {
            self.humans.spend_time_together(&a, &b, dt_s / 3600.0);
            self.talk_can_pass_chickenpox(&a, &b, dt_s);
            let old_enough = |id: &str| {
                self.humans
                    .registry
                    .get_human(id)
                    .is_some_and(|h| h.development.age_years >= DEPENDENT_AGE_YEARS)
            };
            if !old_enough(&a) || !old_enough(&b) {
                continue;
            }
            let here = self.standing_cell(&a, rows, cols);
            let distance =
                |cell: usize| (cell / cols).abs_diff(here.0) + (cell % cols).abs_diff(here.1);
            let mut knows = |id: &str| self.known_places.0.remove(id).unwrap_or_default();
            let (mut of_a, mut of_b) = (knows(&a), knows(&b));
            of_a.tell(&mut of_b, distance);
            of_b.tell(&mut of_a, distance);
            self.teach_each_other(&a, &b, dt_s);
            self.known_places.0.insert(a, of_a);
            self.known_places.0.insert(b, of_b);
        }
    }

    /// `id` sees the food and water around where they stand.
    fn look_around(&mut self, id: &str) {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        self.see_from(id, self.standing_cell(id, rows, cols));
    }

    /// `id` sees the food and water around `at`, as far as each can be
    /// noticed (`FORAGE_RADIUS_CELLS`, `WATER_RADIUS_CELLS`) by the light
    /// there is, and will remember it.
    pub(super) fn see_from(&mut self, id: &str, at: (usize, usize)) {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        let food_cells = self.sees_as_far_as(at, FORAGE_RADIUS_CELLS);
        let water_cells = self.sees_as_far_as(at, WATER_RADIUS_CELLS);
        let food: Vec<(usize, Option<f64>)> = cells_around(at, food_cells, rows, cols)
            .into_iter()
            .map(|c| (c.0 * cols + c.1, self.food_seen_at(c)))
            .collect();
        let water: Vec<(usize, bool)> = cells_around(at, water_cells, rows, cols)
            .into_iter()
            .map(|c| {
                let kg = super::materials::water_available_kg(&self.physical.hydrology, c, area);
                (c.0 * cols + c.1, kg > 0.0)
            })
            .collect();
        let known = self.known_places.0.entry(id.to_string()).or_default();
        for (cell, scarcity) in food {
            known.food.insert(cell, scarcity);
        }
        for (cell, wet) in water {
            known.see_water(cell, wet);
        }
    }

    /// How picked over `cell` looks to someone there, or `None` where there
    /// is nothing to eat.
    fn food_seen_at(&self, cell: (usize, usize)) -> Option<f64> {
        (self.ecology.edible_kgc_m2(cell) > 0.0).then(|| self.forage_scarcity(cell))
    }

    /// The places `id` knows with something to eat that they can walk to and
    /// back from in a day (half of `WALKING_KM_PER_DAY` away), or the next
    /// cell where cells are wider than that, with how picked over each was
    /// when they last saw it.
    fn known_food<'a>(
        &'a self,
        id: &str,
        stands: (usize, usize),
    ) -> impl Iterator<Item = ((usize, usize), f64)> + 'a {
        let cols = self.domain.cols(DomainLevel::Medium);
        self.known_places
            .0
            .get(id)
            .into_iter()
            .flat_map(|known| &known.food)
            .filter_map(move |(i, scarcity)| Some(((i / cols, i % cols), (*scarcity)?)))
            .filter(move |(cell, _)| self.within_a_days_walk(stands, *cell))
            // They see the smoke.
            .filter(move |(cell, _)| !self.wildfires.burns_at(*cell))
    }

    /// Of the places `id` knows, the one where they expect to be done
    /// soonest with gathering `owed_kgc`, the walk included.
    fn quickest_known_food(
        &self,
        id: &str,
        stands: (usize, usize),
        owed_kgc: f64,
    ) -> Result<Option<(usize, usize)>, IslandLifeError> {
        let mut best: Option<(f64, (usize, usize))> = None;
        for (cell, scarcity) in self.known_food(id, stands) {
            let Some(trip) = self.forage_trip(id, stands, cell, owed_kgc, scarcity)? else {
                continue;
            };
            let takes_s = trip.out_s + trip.forage_s + trip.back_s;
            if best.is_none_or(|(s, _)| takes_s < s) {
                best = Some((takes_s, cell));
            }
        }
        Ok(best.map(|(_, cell)| cell))
    }

    /// The land `id` has not seen that is nearest to `stands`, of what is
    /// within a day's walk there and back.
    fn nearest_unseen_land(&self, id: &str, stands: (usize, usize)) -> Vec<(usize, usize)> {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let known = self.known_places.0.get(id);
        let radius = (self.half_a_days_walk_cells() as usize).max(FORAGE_RADIUS_CELLS);
        let away2 =
            |c: &(usize, usize)| c.0.abs_diff(stands.0).pow(2) + c.1.abs_diff(stands.1).pow(2);
        let mut unseen: Vec<(usize, usize)> = cells_around(stands, radius, rows, cols)
            .into_iter()
            .filter(|c| self.within_a_days_walk(stands, *c))
            .filter(|c| *self.physical.geophysics.land_mask.get(c.0, c.1))
            .filter(|c| !self.wildfires.burns_at(*c))
            .filter(|c| known.is_none_or(|k| !k.food.contains_key(&(c.0 * cols + c.1))))
            .collect();
        let nearest = unseen.iter().map(away2).min();
        unseen.retain(|c| Some(away2(c)) == nearest);
        unseen
    }

    /// `id` knows of nothing to eat within reach: they walk to the nearest
    /// ground they have not seen, to look there. Of several as near, one at
    /// random. That people try the nearest new ground first is a choice, not
    /// a measurement.
    fn go_looking_for_food(
        &mut self,
        id: &str,
        stands: (usize, usize),
    ) -> Result<(), IslandLifeError> {
        let unseen = self.nearest_unseen_land(id, stands);
        let human = self.humans.registry.get_human(id);
        let (Some(human), false) = (human, unseen.is_empty()) else {
            return Ok(());
        };
        let pick = self.rng.gen_f64_01(mk_core::rng::RngKey::new(
            mk_core::rng::SubsystemId::Humans,
            human.profile.human_id.0 as u32,
            LOOKING_EPOCH,
            self.sim_time_s,
        ));
        let cell = unseen[((pick * unseen.len() as f64) as usize).min(unseen.len() - 1)];
        if let Some(mut trip) = self.forage_trip(id, stands, cell, 0.0, 1.0)? {
            // They are going there, whatever they left behind.
            (trip.from_home, trip.back_s) = (false, 0.0);
            trip.looking = true;
            self.foraging.insert(id.to_string(), trip);
        }
        Ok(())
    }

    /// The nearest water `id` remembers within a day's walk there and back,
    /// for when there is none in sight.
    fn nearest_known_water(&self, id: &str, stands: (usize, usize)) -> Option<(usize, usize)> {
        let cols = self.domain.cols(DomainLevel::Medium);
        let away = |c: &(usize, usize)| {
            (c.0.abs_diff(stands.0) as f64).hypot(c.1.abs_diff(stands.1) as f64)
        };
        self.known_places
            .0
            .get(id)?
            .water
            .iter()
            .map(|i| (i / cols, i % cols))
            .filter(|c| *c != stands && self.within_a_days_walk(stands, *c))
            .min_by(|a, b| away(a).total_cmp(&away(b)).then(a.cmp(b)))
    }

    fn half_a_days_walk_cells(&self) -> f64 {
        crate::humans::WALKING_KM_PER_DAY * 1_000.0
            / 2.0
            / self.domain.cell_size_m(DomainLevel::Medium)
    }

    /// Whether someone on foot can go from `a` to `b` and back in a day, or
    /// it is the next cell.
    pub(super) fn within_a_days_walk(&self, a: (usize, usize), b: (usize, usize)) -> bool {
        let (rows, cols) = (a.0.abs_diff(b.0), a.1.abs_diff(b.1));
        rows.max(cols) <= FORAGE_RADIUS_CELLS
            || (rows as f64).hypot(cols as f64) <= self.half_a_days_walk_cells()
    }

    /// `id` has drunk `drunk_kg` of the `owed_kg` of water they lost since
    /// they last drank: their body gets that share back. Nothing else on the
    /// island waters anyone who can drink for themselves.
    pub(super) fn water_body(&mut self, id: &str, drunk_kg: f64, owed_kg: f64) {
        if drunk_kg <= 0.0 || owed_kg <= 0.0 {
            return;
        }
        if let Some(h) = self.humans.registry.get_human_mut(id) {
            h.needs.take_drink(drunk_kg / owed_kg);
        }
    }

    /// The water in `kg` of `food` that `id` has eaten puts back what they
    /// lost, as a drink does. The ledger does not follow the water inside
    /// food, on its way in or out, so this books nothing.
    pub(super) fn water_from_food(&mut self, id: &str, food: Material, kg: f64) {
        let Some(owed_kg) = self.lost_since_drink.get(id).copied() else {
            return;
        };
        let had_kg = (kg * composition(food).water_per_kg).min(owed_kg);
        self.water_body(id, had_kg, owed_kg);
        self.lost_since_drink
            .insert(id.to_string(), (owed_kg - had_kg).max(0.0));
    }

    /// Where everyone in the middle of a timed task, or on a trip for food,
    /// stands: the trip moves them, not a passing whim.
    fn at_tasks(&self) -> Vec<StandsAt> {
        self.humans
            .registry
            .iter()
            .filter(|h| {
                self.actions.has_active(h.agent_id()) || self.foraging.contains_key(h.agent_id())
            })
            .map(|h| {
                let id = h.agent_id().to_string();
                let estate = self.positions.0.get(&id).copied();
                (id, h.position, estate)
            })
            .collect()
    }

    /// Whoever is in the middle of a timed task stays where it is, however
    /// their feet would have wandered: they go out for food and water from
    /// it and come back. Only someone with nothing to eat or drink within
    /// reach, and nowhere near left to look, walks off.
    fn stay_with_tasks(&mut self, stood: Vec<StandsAt>) {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        for (id, at, estate) in stood {
            let Some(h) = self.humans.registry.get_human(&id) else {
                continue;
            };
            let kind = h.economy_action.kind;
            let cell = |p: crate::humans::GridPosition| {
                (
                    p.row.clamp(0, rows as i32 - 1) as usize,
                    p.col.clamp(0, cols as i32 - 1) as usize,
                )
            };
            let (from, to) = (cell(at), cell(h.position));
            // From room to room is not leaving.
            if from == to || (self.at_home(from) && self.at_home(to)) {
                continue;
            }
            let stranded = (crate::humans::lifecycle::is_eating(kind)
                && self.known_food(&id, from).next().is_none()
                && self.nearest_unseen_land(&id, from).is_empty())
                || (crate::humans::lifecycle::is_drinking(kind)
                    && self.water_source_near(from, rows, cols, area).is_none()
                    && self.nearest_known_water(&id, from).is_none());
            if stranded {
                continue;
            }
            if let Some(h) = self.humans.registry.get_human_mut(&id) {
                h.position = at;
            }
            match estate {
                Some(estate) => {
                    self.positions.0.insert(id, estate);
                }
                None => {
                    self.positions.0.remove(&id);
                }
            }
        }
    }

    /// The nearest cell with liquid water within reach of `stands` (and,
    /// near home, the household's stream and the cells beside it), by the
    /// distance between cell centres.
    fn water_source_near(
        &self,
        stands: (usize, usize),
        rows: usize,
        cols: usize,
        area: f64,
    ) -> Option<(usize, usize)> {
        let mut candidates = cells_around(stands, WATER_RADIUS_CELLS, rows, cols);
        if let Some(home) = self.water_cell {
            if stands.0.abs_diff(home.0).max(stands.1.abs_diff(home.1)) <= HOME_RANGE_CELLS {
                candidates.extend(water_search_cells(home, rows, cols));
            }
        }
        let here = self.place_m(stands);
        candidates
            .into_iter()
            .filter(|&cell| {
                super::materials::water_available_kg(&self.physical.hydrology, cell, area) > 0.0
            })
            .min_by(|a, b| {
                let d = |c: &(usize, usize)| {
                    let at = self.domain.cell_center_m(DomainLevel::Medium, c.0, c.1);
                    (at.0 - here.0).hypot(at.1 - here.1)
                };
                d(a).total_cmp(&d(b)).then(a.cmp(b))
            })
    }

    /// How much longer than in a full crop it takes to find fruit on `cell`:
    /// a year's crop (its share of production, never more than stands
    /// there) over the stock left, 1 where the cell has no edible layer or
    /// is full.
    fn forage_scarcity(&self, cell: (usize, usize)) -> f64 {
        let Some(edible) = self.ecology.edible.as_ref() else {
            return 1.0;
        };
        let i = self
            .ecology
            .biomass_kgc_m2
            .grid_to_linear_index(cell.0, cell.1);
        let share = edible.share.get(i).copied().unwrap_or(0.0);
        let npp = *self.ecology.npp_kgc_m2_yr.get(cell.0, cell.1);
        let biomass = *self.ecology.biomass_kgc_m2.get(cell.0, cell.1);
        let full = (share * npp.max(0.0)).min(biomass.max(0.0));
        let left = self.ecology.edible_kgc_m2(cell);
        if full > 0.0 && left > 0.0 {
            (full / left).max(1.0)
        } else {
            1.0
        }
    }

    /// Plant carbon `id` burns in a quiet day (kg C): awake at home around
    /// the clock, which stands in for a day's sleep and a day's work.
    pub(super) fn quiet_day_kgc(&self, id: &str) -> Result<f64, IslandLifeError> {
        let Some(human) = self.humans.registry.get_human(id) else {
            return Ok(0.0);
        };
        let met = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let kcal = self
            .labour
            .energy_kcal(&LabourBody::from_human(human), met, 86_400.0)
            .map_err(IslandLifeError::Labour)?;
        Ok(kcal * super::materials::respired_carbon_kg_per_kcal())
    }

    /// A child has to eat what it grows by as well as what it burns: it owes
    /// the carbon `body` has gained in the last `dt_s`. That is what stays
    /// in it once eaten, so the ledger's body gains the weight too.
    fn grow(&mut self, id: &str, body: &LabourBody, dt_s: f64) {
        let before = (body.age_years - dt_s / (365.25 * 86_400.0)).max(0.0);
        let (_, ratio) = crate::humans::growth::growth_ratio(body.sex, before, body.age_years);
        let gained_kg = body.weight_kg * (1.0 - 1.0 / ratio);
        if gained_kg <= 0.0 {
            return;
        }
        let kgc = gained_kg * super::materials::BODY_CARBON_PER_KG;
        *self
            .respired_since_meal
            .entry(id.to_string())
            .or_insert(0.0) += kgc;
        let day_kgc = self.quiet_day_kgc(id).unwrap_or(0.0);
        if day_kgc > 0.0 {
            if let Some(human) = self.humans.registry.get_human_mut(id) {
                human.needs.spend(kgc / day_kgc, 0.0);
            }
        }
    }

    /// Plant carbon `id` gets through in `dt_s` of eating (kg C), at the
    /// pace people eat: a day's food in `EATING_MINUTES_PER_DAY`.
    pub(super) fn eats_kgc(&self, id: &str, dt_s: f64) -> Result<f64, IslandLifeError> {
        let day_s = crate::humans::needs::EATING_MINUTES_PER_DAY * 60.0;
        Ok(self.quiet_day_kgc(id)? * dt_s / day_s)
    }

    /// Plant carbon everyone who lives at home, and is there, burns in a
    /// quiet day (kg C).
    fn household_day_kgc(&self, rows: usize, cols: usize) -> Result<f64, IslandLifeError> {
        self.humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| self.is_at_home(h.agent_id(), self.standing_cell(h.agent_id(), rows, cols)))
            .map(|h| self.quiet_day_kgc(h.agent_id()))
            .sum()
    }

    /// Plant carbon everyone alive at home owes their next meal (kg C).
    fn household_owed_kgc(&self, rows: usize, cols: usize) -> f64 {
        self.humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| self.is_at_home(h.agent_id(), self.standing_cell(h.agent_id(), rows, cols)))
            .filter_map(|h| self.respired_since_meal.get(h.agent_id()))
            .sum()
    }

    /// Plan `id`'s trip from `stands` to gather `owed_kgc` of plant carbon
    /// (none is a walk home to the food there)
    /// on `cell`: the walk there and back at the packs' pace, and the food
    /// energy over Kelly's (2013) return rate for acorns, the nearest
    /// temperate tree seed with a measured rate, plus the time spent finding
    /// it: O'Connell and Hawkes's (1984) search per hour of handling fruit.
    fn plan_forage(
        &mut self,
        id: &str,
        stands: (usize, usize),
        cell: (usize, usize),
        owed_kgc: f64,
    ) -> Result<(), IslandLifeError> {
        let scarcity = self.forage_scarcity(cell);
        if let Some(trip) = self.forage_trip(id, stands, cell, owed_kgc, scarcity)? {
            self.foraging.insert(id.to_string(), trip);
        }
        Ok(())
    }

    /// Set `id` walking from `stands` to `cell`, to stay there.
    pub(super) fn walk_to(
        &mut self,
        id: &str,
        stands: (usize, usize),
        cell: (usize, usize),
    ) -> Result<(), IslandLifeError> {
        if let Some(trip) = self.forage_trip(id, stands, cell, 0.0, 0.0)? {
            self.foraging.insert(
                id.to_string(),
                ForageTrip {
                    from_home: false,
                    back_s: 0.0,
                    ..trip
                },
            );
        }
        Ok(())
    }

    /// The trip [`Self::plan_forage`] plans, were `cell` as picked over as
    /// `scarcity` says.
    fn forage_trip(
        &self,
        id: &str,
        stands: (usize, usize),
        cell: (usize, usize),
        owed_kgc: f64,
        scarcity: f64,
    ) -> Result<Option<ForageTrip>, IslandLifeError> {
        let Some(human) = self.humans.registry.get_human(id) else {
            return Ok(None);
        };
        let body = LabourBody::from_human(human);
        let from_home = self.is_at_home(id, stands);
        let here = self.place_m(stands);
        let there = if cell == stands {
            here
        } else {
            self.domain
                .cell_center_m(DomainLevel::Medium, cell.0, cell.1)
        };
        let distance_m = (there.0 - here.0).hypot(there.1 - here.1);
        // Someone in the middle of a task goes back to it afterwards.
        let comes_back = !from_home && self.actions.has_active(id);
        let out_s = self
            .labour
            .walking_time_s(&body, distance_m, self.climb_m(here, there), 0.0)
            .map_err(IslandLifeError::Labour)?;
        // From home the food comes back to the store, no more of it than the
        // forager can carry for a day (R2), at the pace that load allows.
        let carbon_per_kg = composition(Material::PlantFood).carbon_per_kg;
        let mut owed_kgc = owed_kgc;
        let (mut back_s, mut load_kg) = (0.0, 0.0);
        if from_home {
            load_kg = (owed_kgc / carbon_per_kg).min(
                self.labour
                    .sustainable_load_kg(&body)
                    .map_err(IslandLifeError::Labour)?,
            );
            owed_kgc = load_kg * carbon_per_kg;
            back_s = self
                .labour
                .walking_time_s(&body, distance_m, self.climb_m(there, here), load_kg)
                .map_err(IslandLifeError::Labour)?;
        } else if comes_back {
            back_s = self
                .labour
                .walking_time_s(&body, distance_m, self.climb_m(there, here), 0.0)
                .map_err(IslandLifeError::Labour)?;
        }
        let ecology = |key: &str| {
            self.labour
                .library()
                .item(crate::validation::ReferenceDomain::Ecology, key)
                .and_then(|i| i.central())
                .ok_or_else(|| IslandLifeError::Labour(LabourError::MissingReference(key.into())))
        };
        let rate_kcal_h = ecology("forage_return_rate_acorns")?;
        let search_per_handling = ecology("forage_search_per_handling_fruit")?;
        // The pack's search time was measured in a patch in fruit. Holling's
        // disc equation (1959, Can. Entomol. 91:385) finds food at a rate in
        // proportion to how much there is, so as the cell is picked over
        // each kilogram takes longer to find: search scales with a full
        // crop over what is left (R3).
        // Kelly's return rates are practised foragers'; a beginner takes
        // longer (R11).
        let skill =
            self.skills
                .time_factor(&self.learning, id, Task::Foraging, self.sim_time_s as f64);
        // A failing body walks and picks slower.
        let strength = human.strength();
        let kgc_per_kcal = super::materials::respired_carbon_kg_per_kcal();
        let pick_s_per_kgc = 3_600.0 / rate_kcal_h.max(f64::MIN_POSITIVE) / kgc_per_kcal
            * skill
            * (1.0 + search_per_handling * scarcity)
            / strength;
        let (out_s, back_s) = (out_s / strength, back_s / strength);
        // Whoever eats out there stays until they have had their fill, which
        // is what they owed when they left and what the trip itself burns.
        if !from_home && owed_kgc > 0.0 {
            let burns = |met: f64| {
                self.labour
                    .energy_kcal(&body, met, 1.0)
                    .map(|kcal| kcal * kgc_per_kcal)
                    .map_err(IslandLifeError::Labour)
            };
            let foraging_met = self
                .labour
                .met(FORAGING_ACTIVITY)
                .map_err(IslandLifeError::Labour)?;
            let walking_kgc = burns(WALKING_MET)? * (out_s + back_s);
            // Where picking burns nearly what it brings in, they give up
            // on being full rather than stay for ever.
            let kept = (1.0 - burns(foraging_met)? * pick_s_per_kgc).max(0.25);
            owed_kgc = (owed_kgc + walking_kgc) / kept;
            // However hungry they are, a day ends: what they still want is
            // for the next trip.
            let s_per_kgc = pick_s_per_kgc + 1.0 / self.eats_kgc(id, 1.0)?.max(f64::MIN_POSITIVE);
            owed_kgc = owed_kgc.min(LONGEST_PICKING_S / s_per_kgc);
        }
        // Away from home the meal is eaten where it was gathered, before
        // they move on.
        let meal_s = if from_home {
            0.0
        } else {
            owed_kgc / self.eats_kgc(id, 1.0)?.max(f64::MIN_POSITIVE)
        };
        Ok(Some(ForageTrip {
            cell,
            kgc: owed_kgc,
            out_s,
            forage_s: owed_kgc * pick_s_per_kgc + meal_s,
            back_s,
            worked_s: 0.0,
            from_home,
            load_kg,
            eaten_kgc: 0.0,
            eating: false,
            buying: false,
            looking: false,
        }))
    }

    /// Move everyone gathering food along by `dt_s`: walking out, picking
    /// at the foraging MET, walking back, and the meal when they are done.
    /// Each second costs its MET above sitting at home, as felling does.
    fn foraging_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        if self.foraging.is_empty() {
            return Ok(());
        }
        let awake_met = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let foraging_met = self
            .labour
            .met(FORAGING_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let ids: Vec<String> = self.foraging.keys().cloned().collect();
        let mut fed: Vec<(String, ForageTrip)> = Vec::new();
        // Who is hungry, and the carbon they have picked and not eaten.
        let mut hungry_pickers: Vec<(String, f64)> = Vec::new();
        // Who has walked to where they remembered food and found none.
        let mut found_bare: Vec<(String, (usize, usize))> = Vec::new();
        // Who has got to where they were going, and looks around there.
        let mut seen: Vec<(String, (usize, usize), bool)> = Vec::new();
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        for id in ids {
            let Some(human) = self.humans.registry.get_human(&id) else {
                self.foraging.remove(&id);
                continue;
            };
            if !matches!(human.profile.status, mk_core::human::HumanStatus::Alive) {
                self.foraging.remove(&id);
                continue;
            }
            if human.circadian.asleep {
                // Nobody gathers in their sleep; they go on when they wake.
                if let Some(h) = self.humans.registry.get_human_mut(&id) {
                    h.labour_met = None;
                }
                continue;
            }
            let hungry = human.needs.hunger >= HUNGRY;
            let on_task = self.actions.has_active(&id);
            let stands = self.standing_cell(&id, rows, cols);
            let body = LabourBody::from_human(human);
            let trip = self.foraging.get_mut(&id).expect("listed");
            let picking = (trip.out_s..trip.out_s + trip.forage_s).contains(&trip.worked_s);
            let return_start = trip.out_s + trip.forage_s;
            let return_end = return_start + trip.back_s;
            // Include a return leg that begins or finishes inside this
            // substep, but never count a zero-length leg as loaded travel.
            let carried_on_return = return_end > return_start
                && trip.worked_s < return_end
                && trip.worked_s + dt_s > return_start;
            let met = if picking && !trip.buying {
                foraging_met
            } else if carried_on_return && trip.load_kg > 0.0 {
                self.labour
                    .loaded_walking_met(&body, trip.load_kg, WALKING_MET)
                    .map_err(IslandLifeError::Labour)?
            } else {
                WALKING_MET
            };
            // A returning forager carries the gathered food; outbound travel
            // and gathering do not count as loaded strength training.
            let carried_kg = if carried_on_return { trip.load_kg } else { 0.0 };
            let trip = self.foraging.get_mut(&id).expect("listed");
            let set_out = trip.worked_s <= 0.0;
            let on_the_way = trip.worked_s < trip.out_s;
            trip.worked_s += dt_s;
            if !trip.buying && (set_out || on_the_way) && trip.worked_s >= trip.out_s {
                if trip.kgc > 0.0 && self.ecology.edible_kgc_m2(trip.cell) <= 0.0 {
                    found_bare.push((id.clone(), trip.cell));
                } else {
                    let looking = trip.looking;
                    seen.push((id.clone(), trip.cell, looking));
                }
                // Whoever took up a task since they set out goes back to it.
                if on_task && !trip.from_home && trip.back_s <= 0.0 {
                    trip.back_s = trip.out_s;
                    if trip.kgc <= 0.0 {
                        trip.cell = stands;
                    }
                }
            }
            // Someone away from home who is not coming back is where the
            // food is once they have walked there.
            let arrived = (!trip.from_home
                && !trip.buying
                && trip.back_s <= 0.0
                && trip.worked_s >= trip.out_s)
                .then_some(trip.cell);
            if picking && !trip.buying && (hungry || trip.eating) {
                let share = ((trip.worked_s - trip.out_s) / trip.forage_s).min(1.0);
                hungry_pickers.push((id.clone(), trip.kgc * share - trip.eaten_kgc));
            }
            if trip.worked_s >= trip.out_s + trip.forage_s + trip.back_s {
                fed.push((id.clone(), self.foraging.remove(&id).expect("listed")));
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
            if !picking {
                self.at_work(&id, Trade::OnFoot, dt_s);
            }
            if let Some(h) = self.humans.registry.get_human_mut(&id) {
                h.labour_met = Some(met);
                if let Some(cell) = arrived {
                    h.position.row = cell.0 as i32;
                    h.position.col = cell.1 as i32;
                }
            }
        }
        for (id, cell, looking) in seen {
            self.see_from(&id, cell);
            if looking && self.known_food(&id, cell).next().is_some() {
                self.moves(&id, feelings::FOUND_FOOD);
            }
        }
        for (id, cell) in found_bare {
            self.find_patch_bare(&id, cell);
        }
        for (id, picked_kgc) in hungry_pickers {
            self.eat_while_picking(&id, picked_kgc, dt_s)?;
        }
        let (shopped, fed): (Vec<_>, Vec<_>) = fed.into_iter().partition(|(_, t)| t.buying);
        for (id, trip) in shopped {
            self.buy_food(&id, trip.kgc)?;
        }
        if fed.is_empty() {
            return Ok(());
        }
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        let carbon_per_kg = composition(Material::PlantFood).carbon_per_kg;
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        // Where each meal is picked: the planned cell for a trip that ends
        // where it began (from home, or from a task they went back to);
        // for anyone else, the nearest food around where they now stand,
        // or, with none left there, the planned cell, where they now are.
        let fed: Vec<(String, ForageTrip)> = fed
            .into_iter()
            .map(|(id, mut trip)| {
                if trip.kgc <= 0.0 {
                    // Home, to eat.
                    if let Some(h) = self.humans.registry.get_human_mut(&id) {
                        h.position.row = trip.cell.0 as i32;
                        h.position.col = trip.cell.1 as i32;
                    }
                } else if !trip.from_home && trip.back_s <= 0.0 {
                    let stands = self.standing_cell(&id, rows, cols);
                    match cells_around(stands, FORAGE_RADIUS_CELLS, rows, cols)
                        .into_iter()
                        .find(|c| self.ecology.edible_kgc_m2(*c) > 0.0)
                    {
                        Some(cell) => trip.cell = cell,
                        None => {
                            if let Some(h) = self.humans.registry.get_human_mut(&id) {
                                h.position.row = trip.cell.0 as i32;
                                h.position.col = trip.cell.1 as i32;
                            }
                        }
                    }
                }
                (id, trip)
            })
            .collect();
        // A long day's picking teaches more than a handful does.
        let mut meals_gathered = Vec::with_capacity(fed.len());
        for (id, trip) in &fed {
            meals_gathered.push(trip.kgc / (self.quiet_day_kgc(id)? / MEALS_A_DAY));
        }
        self.audited(|life, ledger| {
            for ((id, trip), meals) in fed.iter().zip(&meals_gathered) {
                if trip.kgc <= 0.0 {
                    continue;
                }
                let mut left_kgc = (trip.kgc - trip.eaten_kgc).max(0.0);
                if !trip.from_home {
                    let owed = life.respired_since_meal.get(id).copied().unwrap_or(0.0);
                    if left_kgc.min(owed) > 0.0 {
                        let eaten = life.pick_and_eat(id, left_kgc.min(owed), trip.cell, ledger);
                        left_kgc -= eaten;
                    }
                    for child in life.small_children_of(id) {
                        let owed = life.respired_since_meal.get(&child).copied().unwrap_or(0.0);
                        let kgc = left_kgc.min(owed);
                        if kgc > 0.0 {
                            left_kgc -= life.pick_and_eat(&child, kgc, trip.cell, ledger);
                        }
                    }
                } else if left_kgc > 0.0
                    && life
                        .materials
                        .gather_edible(
                            left_kgc / carbon_per_kg,
                            &mut life.ecology,
                            trip.cell,
                            area,
                            ledger,
                        )
                        .is_err()
                {
                    // Eaten off the cell while they worked: simply not there.
                    life.shortfalls.food += 1;
                    continue;
                }
                // What came home goes into the store, for the household to
                // eat from.
                let now_s = life.sim_time_s as f64;
                life.skills
                    .practise(&life.learning, id, Task::Foraging, *meals, now_s);
                life.came_of(id, super::choice::Work::Forage, WORK_DONE);
            }
        })?;
        // They saw what they left behind them.
        for (id, trip) in fed.iter().filter(|(_, trip)| trip.kgc > 0.0) {
            self.see_from(id, trip.cell);
        }
        Ok(())
    }

    /// Something has happened to `id`, if they are alive to feel it.
    pub(super) fn moves(&mut self, id: &str, stirs: feelings::Stirs) {
        if let Some(h) = self.living_mut(id) {
            h.moved_by(stirs, 1.0);
        }
    }

    /// `by` has done `id` a wrong this bad (0-1), as `id` sees it.
    pub(super) fn wrongs(&mut self, by: &str, id: &str, wrong: f64) {
        if let Some(h) = self.living_mut(id) {
            h.wronged_by(by, wrong);
        }
    }

    fn living_mut(&mut self, id: &str) -> Option<&mut crate::humans::HumanBeing> {
        self.humans
            .registry
            .get_human_mut(id)
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
    }

    /// `id` has walked to `cell` for food and there is none left. They
    /// remember that, and whoever was to come back from there turns round
    /// with nothing; anyone else is there now, and looks again from there.
    fn find_patch_bare(&mut self, id: &str, cell: (usize, usize)) {
        self.shortfalls.food += 1;
        self.moves(id, feelings::FOOD_WAS_GONE);
        self.see_from(id, cell);
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let stands = self.standing_cell(id, rows, cols);
        let Some(trip) = self.foraging.get_mut(id) else {
            return;
        };
        if !trip.from_home && trip.back_s <= 0.0 {
            self.foraging.remove(id);
            return;
        }
        // A trip for nothing ends where they set out from.
        (trip.kgc, trip.load_kg, trip.forage_s) = (0.0, 0.0, 0.0);
        trip.cell = stands;
    }

    /// `id` eats `kgc` of plant carbon straight from `cell`, or what is left
    /// there; returns what they ate (kg C).
    pub(super) fn pick_and_eat(
        &mut self,
        id: &str,
        kgc: f64,
        cell: (usize, usize),
        ledger: &mut Ledger,
    ) -> f64 {
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        let carbon_per_kg = composition(Material::PlantFood).carbon_per_kg;
        let eaten = self
            .materials
            .gather_edible(kgc / carbon_per_kg, &mut self.ecology, cell, area, ledger)
            .and_then(|kg| {
                self.materials.eat(id, Material::PlantFood, kg, ledger)?;
                Ok(kg * carbon_per_kg)
            });
        let Ok(eaten_kgc) = eaten else {
            self.shortfalls.food += 1;
            return 0.0;
        };
        let owed = self.respired_since_meal.get(id).copied().unwrap_or(0.0);
        self.feed_body(id, eaten_kgc, owed);
        self.water_from_food(id, Material::PlantFood, eaten_kgc / carbon_per_kg);
        let left = owed - eaten_kgc;
        self.respired_since_meal.insert(
            id.to_string(),
            if left <= FOOD_NEED_ROUNDING_EPSILON_KGC {
                0.0
            } else {
                left
            },
        );
        eaten_kgc
    }

    /// Someone hungry in the middle of gathering stops to eat, once they
    /// have picked (`picked_kgc`, kg C, not yet eaten) what they owe or a
    /// tenth of a day's food, until they have had enough or eaten it all.
    /// They pick nothing meanwhile.
    fn eat_while_picking(
        &mut self,
        id: &str,
        picked_kgc: f64,
        dt_s: f64,
    ) -> Result<(), IslandLifeError> {
        let owed = self.respired_since_meal.get(id).copied().unwrap_or(0.0);
        let meal = owed.min(0.1 * self.quiet_day_kgc(id)?);
        let bite = owed.min(picked_kgc).min(self.eats_kgc(id, dt_s)?);
        let Some(trip) = self.foraging.get_mut(id) else {
            return Ok(());
        };
        trip.eating = bite > 0.0 && (trip.eating || picked_kgc >= meal);
        if !trip.eating {
            return Ok(());
        }
        // A trip that ends in the meal has the time to eat it already.
        if trip.from_home {
            trip.worked_s -= dt_s;
        }
        let trip = trip.clone();
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        // Someone away from home gathers as they go.
        let cell = if trip.from_home || trip.back_s > 0.0 {
            trip.cell
        } else {
            let stands = self.standing_cell(id, rows, cols);
            cells_around(stands, FORAGE_RADIUS_CELLS, rows, cols)
                .into_iter()
                .find(|c| self.ecology.edible_kgc_m2(*c) > 0.0)
                .unwrap_or(trip.cell)
        };
        let mut eaten = 0.0;
        self.audited(|life, ledger| eaten = life.pick_and_eat(id, bite, cell, ledger))?;
        let carbon_per_kg = composition(Material::PlantFood).carbon_per_kg;
        if let Some(trip) = self.foraging.get_mut(id) {
            trip.eaten_kgc += eaten;
            trip.load_kg = (trip.load_kg - eaten / carbon_per_kg).max(0.0);
            trip.eating = eaten > 0.0;
        }
        Ok(())
    }

    /// Plan `id`'s walk from `stands` to `source`. From home with the
    /// house's jerrycans and room in the tank, they bring back as much as
    /// the cans hold, the tank takes and their body can carry.
    fn plan_water_trip(
        &mut self,
        id: &str,
        stands: (usize, usize),
        source: (usize, usize),
    ) -> Option<()> {
        let human = self.humans.registry.get_human(id)?;
        let body = LabourBody::from_human(human);
        let here = self.place_m(stands);
        let there = self
            .domain
            .cell_center_m(DomainLevel::Medium, source.0, source.1);
        let distance_m = (there.0 - here.0).hypot(there.1 - here.1);
        let cans = self
            .placed
            .property
            .properties
            .iter()
            .filter(|p| p.owner_agent_ids.iter().any(|i| i == "Gem-D"))
            .flat_map(|p| p.items.iter())
            .filter(|item| item.name == crate::organisms::property::WATER_JERRYCAN)
            .count() as f64;
        let mut carry_kg = 0.0;
        let mut back_s = 0.0;
        let mut cans_kg = 0.0;
        if let (true, Some(tank)) = (self.is_at_home(id, stands), self.household_water.as_ref()) {
            let can = tank.spec.jerrycan_l;
            let empty_kg = cans * tank.spec.jerrycan_empty_kg;
            let max_kg = self.labour.max_load_kg(&body).ok()?;
            carry_kg = (cans * can)
                .min(tank.room_kg())
                .min((max_kg - empty_kg).max(0.0));
            if carry_kg > 0.0 {
                cans_kg = empty_kg;
                back_s = self
                    .labour
                    .walking_time_s(
                        &body,
                        distance_m,
                        self.climb_m(there, here),
                        carry_kg + empty_kg,
                    )
                    .ok()?;
            }
        }
        if carry_kg <= 0.0 && self.actions.has_active(id) {
            // Someone in the middle of a task goes back to it afterwards.
            back_s = self
                .labour
                .walking_time_s(&body, distance_m, self.climb_m(there, here), 0.0)
                .ok()?;
        }
        // The empty cans go out too, and a light body walks slower for them.
        let out_s = self
            .labour
            .walking_time_s(&body, distance_m, self.climb_m(here, there), cans_kg)
            .ok()?;
        // A failing body walks slower.
        let strength = human.strength();
        self.water_trips.insert(
            id.to_string(),
            WaterTrip {
                source,
                out_s: out_s / strength,
                back_s: back_s / strength,
                worked_s: 0.0,
                carry_kg,
                reached: false,
                cans_kg,
            },
        );
        Some(())
    }

    /// Move everyone on a water trip along by `dt_s`: out to the source, a
    /// drink there (and the jerrycans filled), then home, or back to the task
    /// they were in the middle of. Anyone else stays at the water. Walking costs the walking MET above sitting
    /// at home, as felling's walk does, raised by Pandolf's equation for
    /// the cans and the water they carry.
    fn water_trips_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        if self.water_trips.is_empty() {
            return Ok(());
        }
        let awake_met = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        let estate = self.placed.location;
        let ids: Vec<String> = self.water_trips.keys().cloned().collect();
        // Who walked, for how long, carrying what (kg).
        let mut walked: Vec<(String, f64, f64)> = Vec::new();
        self.audited(|life, ledger| {
            for id in ids {
                let Some(human) = life.humans.registry.get_human(&id) else {
                    life.water_trips.remove(&id);
                    continue;
                };
                if !matches!(human.profile.status, mk_core::human::HumanStatus::Alive) {
                    life.water_trips.remove(&id);
                    continue;
                }
                if human.circadian.asleep {
                    continue;
                }
                let trip = life.water_trips.get_mut(&id).expect("listed");
                trip.worked_s += dt_s;
                let load_kg = trip.cans_kg + if trip.reached { trip.carry_kg } else { 0.0 };
                walked.push((id.clone(), dt_s, load_kg));
                if !trip.reached && trip.worked_s >= trip.out_s {
                    trip.reached = true;
                    let (source, carry) = (trip.source, trip.carry_kg);
                    let owed = life.lost_since_drink.get(&id).copied().unwrap_or(0.0);
                    match life.materials.gather_water(
                        owed,
                        &mut life.physical.hydrology,
                        source,
                        area,
                        ledger,
                    ) {
                        Ok(kg) if life.materials.drink(&id, kg).is_ok() => {
                            let _ = life.materials.lose_water(
                                &id,
                                kg,
                                EXCRETION_TO_SOIL_FRACTION,
                                &mut life.physical.hydrology,
                                source,
                                area,
                                ledger,
                            );
                            *life.water_drunk_kg.entry(id.clone()).or_insert(0.0) += kg;
                            life.water_body(&id, kg, owed);
                            life.lost_since_drink
                                .insert(id.clone(), (owed - kg).max(0.0));
                        }
                        // The source dried while they walked to it (a
                        // rain pool, most often). Not a shortfall yet: they
                        // stand at it (below) still owing the drink, and
                        // the next drink looks for water from there, where
                        // finding none within reach is the shortfall.
                        Err(MaterialError::DryCell) => {}
                        _ => life.shortfalls.water += 1,
                    }
                    let filled = if carry > 0.0 {
                        life.materials
                            .gather_water(carry, &mut life.physical.hydrology, source, area, ledger)
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    let trip = life.water_trips.get_mut(&id).expect("listed");
                    trip.carry_kg = filled;
                    let going_back = carry <= 0.0 && trip.back_s > 0.0;
                    if filled <= 0.0 && !going_back {
                        // Not going home with water: they stay at the source.
                        life.water_trips.remove(&id);
                        if let Some(h) = life.humans.registry.get_human_mut(&id) {
                            h.position.row = source.0 as i32;
                            h.position.col = source.1 as i32;
                        }
                    }
                    continue;
                }
                if trip.reached && trip.worked_s >= trip.out_s + trip.back_s {
                    let carried = trip.carry_kg;
                    life.water_trips.remove(&id);
                    if let Some(tank) = life.household_water.as_mut() {
                        let poured = carried.min(tank.room_kg());
                        tank.stored_kg += poured;
                        tank.fetched_kg += poured;
                        let spilled = carried - poured;
                        if spilled > 0.0 {
                            let _ = life.materials.discharge_water(
                                spilled,
                                &mut life.physical.hydrology,
                                estate,
                                area,
                                ledger,
                            );
                        }
                    }
                }
            }
        })?;
        for (id, s, load_kg) in walked {
            self.at_work(&id, Trade::OnFoot, s);
            let Some(human) = self.humans.registry.get_human(&id) else {
                continue;
            };
            let body = LabourBody::from_human(human);
            let met = self
                .labour
                .loaded_walking_met(&body, load_kg, WALKING_MET)
                .map_err(IslandLifeError::Labour)?;
            let extra = self
                .labour
                .energy_kcal(&body, met, s)
                .map_err(IslandLifeError::Labour)?
                - self
                    .labour
                    .energy_kcal(&body, awake_met, s)
                    .map_err(IslandLifeError::Labour)?;
            self.physiques
                .record(&self.physique_models, &id, met, s, load_kg);
            *self.labour_kcal.entry(id).or_insert(0.0) += extra.max(0.0);
        }
        Ok(())
    }

    /// Where a walk from `stands` starts (island metres): the house, for
    /// someone at home; otherwise the cell's centre.
    pub(super) fn place_m(&self, stands: (usize, usize)) -> (f64, f64) {
        let house = self
            .placed
            .layout
            .buildings
            .iter()
            .find(|b| b.kind == crate::organisms::property::PropertyBuildingKind::House);
        match house {
            Some(h) if self.at_home(stands) => (
                0.5 * (h.rect_m.x0 + h.rect_m.x1),
                0.5 * (h.rect_m.y0 + h.rect_m.y1),
            ),
            _ => self
                .domain
                .cell_center_m(DomainLevel::Medium, stands.0, stands.1),
        }
    }

    /// Whether a medium cell is home: one of the four cells the estate's
    /// patch covers.
    pub(super) fn at_home(&self, cell: (usize, usize)) -> bool {
        let (row, col) = self.placed.location;
        (row..=row + 1).contains(&cell.0) && (col..=col + 1).contains(&cell.1)
    }

    /// Whether a medium cell is the founders' land.
    pub(super) fn on_estate_land(&self, cell: (usize, usize)) -> bool {
        self.at_home(cell) || self.placed.land.contains(&cell)
    }

    /// Whether `id`, standing on `cell`, is at home in the founders' house.
    /// Someone from the town who walks over the estate is not: its pantry
    /// and its tap are not theirs.
    pub(super) fn is_at_home(&self, id: &str, cell: (usize, usize)) -> bool {
        !self.townsfolk.contains(id) && self.at_home(cell)
    }

    /// The founders' house stands where four cells meet, so its household is
    /// together in any of them ([`crate::humans::Whereabouts`], D89).
    /// People from the town who walk over the estate are not in the house.
    pub(super) fn tell_the_household_where_home_is(&mut self) {
        let (row, col) = self.placed.location;
        let corner = crate::humans::GridPosition::new(row as i32, col as i32);
        for human in self.humans.registry.get_all_humans_mut() {
            let theirs = !self.townsfolk.contains(human.agent_id());
            human.house_ground = theirs.then_some(corner);
        }
    }

    /// Living members of the founders' household who are at home.
    /// Town residents do not draw on the estate house's water or heating,
    /// even if their map cell overlaps the estate patch.
    pub(super) fn people_at_home(&self) -> usize {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        self.humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| !self.townsfolk.contains(h.agent_id()))
            .filter(|h| self.at_home(self.standing_cell(h.agent_id(), rows, cols)))
            .count()
    }

    /// Light the house's log burner (the owner's rule, 2026-10-23).
    fn install_wood_burner(&mut self) -> Result<(), IslandLifeError> {
        let spec = WoodBurnerSpec::from_reference(self.labour.library())
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?;
        match self.wood_burner.as_mut() {
            Some(burner) => burner.spec = spec,
            None => self.wood_burner = Some(WoodBurner::new(spec)),
        }
        Ok(())
    }

    /// Opt into a wetback-heated hot-water cylinder (R4).
    pub fn enable_hot_water_cylinder(&mut self, cylinder: super::wood_burner::HotWaterCylinder) {
        self.hot_water = Some(cylinder);
    }

    /// Opt into D31 soil-nutrient baseline tracking from the island's soil
    /// carbon state.
    pub fn enable_soil_nutrients(&mut self, min_modifier: f64) -> Result<(), IslandLifeError> {
        let soil = self.ecology.soil.as_ref().ok_or_else(|| {
            IslandLifeError::MissingReference("soil state not initialized".into())
        })?;
        self.soil_nutrients = Some(super::soil::SoilNutrientState::with_min_modifier(
            soil,
            min_modifier,
        ));
        Ok(())
    }

    /// Place detached staff cottages on the estate using `specs` and record
    /// them on the island.
    pub fn place_staff_cottages(
        &mut self,
        specs: &[super::estate_layout::StaffCottageSpec],
        within: Option<super::estate_layout::Rect>,
    ) -> Result<(), IslandLifeError> {
        let placed = super::estate_layout::place_staff_cottages(
            &mut self.placed.layout,
            &self.physical,
            &self.domain,
            specs,
            within,
        )
        .map_err(|e| IslandLifeError::MissingReference(format!("{e:?}")))?;
        self.staff_cottages.extend(placed);
        Ok(())
    }

    /// Whether `space` is a room of one of the staff's cottages.
    pub fn is_somebodys_home(&self, space: super::estate_layout::SpaceId) -> bool {
        self.staff_cottages
            .iter()
            .any(|c| c.spaces.contains(&space))
    }

    /// Opt into wear, overhaul, and flood-intake tracking for each hydro plant
    /// currently installed on the island.
    pub fn enable_hydro_plant_states(
        &mut self,
        overhaul_interval_hours: f64,
        max_safe_flow_m3_s: f64,
        max_wear_derating: f64,
    ) {
        self.hydro_plant_states = (0..self.energy.hydro.len())
            .map(|_| {
                super::industry::hydro::HydroPlantState::new(
                    overhaul_interval_hours,
                    max_safe_flow_m3_s,
                    max_wear_derating,
                )
            })
            .collect();
    }

    /// Growth follows the soil's store, hydro plants wear and the refinery's
    /// tanks can fill, on every island. The soil of an island saved before this is taken as its
    /// healthy state, and its plants as new.
    fn install_wear(&mut self) -> Result<(), IslandLifeError> {
        if self.soil_nutrients.is_none() {
            self.soil_nutrients = self
                .ecology
                .soil
                .as_ref()
                .map(super::soil::SoilNutrientState::from_steady_state);
        }
        if self.hydro_plant_states.is_empty() && !self.energy.hydro.is_empty() {
            let state =
                super::industry::hydro::HydroPlantState::from_reference(self.labour.library())
                    .map_err(|e| {
                        IslandLifeError::Labour(super::labour::LabourError::MissingReference(e))
                    })?;
            self.hydro_plant_states = vec![state; self.energy.hydro.len()];
        }
        if let (Some(chain), Some(models)) = (self.industry.as_mut(), self.chain_models.as_ref()) {
            chain.build_tanks(models);
        }
        Ok(())
    }

    /// Opt into D3 diurnal sea/land breezes and katabatic slope winds during
    /// hourly weather updates.
    pub fn enable_diurnal_winds(&mut self, config: super::weather::DiurnalWindConfig) {
        self.diurnal_wind = Some(config);
    }

    /// Build and audit a per-module D29 [`EnergyLedger`] for one [`EnergyStep`]
    /// over `dt_s` seconds at `solar_kw`.
    pub fn audit_energy_step(
        &self,
        solar_kw: f64,
        step: &super::energy::EnergyStep,
        dt_s: f64,
    ) -> Result<super::energy::EnergyLedger, super::energy::EnergyAuditError> {
        const J_PER_KWH: f64 = 3_600_000.0;
        let mut ledger = super::energy::EnergyLedger::new();
        let solar_in_j = solar_kw * dt_s * 1_000.0;
        let solar_used_j = step.solar_used_kwh * J_PER_KWH;
        let solar_curtailed_j = step.solar_curtailed_kwh * J_PER_KWH;
        ledger.record("solar_array", solar_in_j, solar_used_j, solar_curtailed_j)?;

        let hydro_used_j = step.hydro_used_kwh * J_PER_KWH;
        let hydro_dumped_j = step.hydro_dumped_kwh * J_PER_KWH;
        let line_loss_j = step.line_loss_kwh * J_PER_KWH;
        ledger.record(
            "hydro_plant",
            hydro_used_j + hydro_dumped_j + line_loss_j,
            hydro_used_j + line_loss_j,
            hydro_dumped_j,
        )?;

        let bus_in_j = (step.solar_used_kwh
            + step.hydro_used_kwh
            + step.battery_discharged_kwh
            + step.generator_kwh)
            * J_PER_KWH;
        let served_j = (step.demand_kwh - step.unmet_kwh) * J_PER_KWH;
        ledger.record("estate_bus", bus_in_j, served_j, bus_in_j - served_j)?;
        ledger.audit(1.0)?;
        Ok(ledger)
    }

    /// Book the food that shivering burns, on top of what sitting or sleeping
    /// through the cold costs, and the water that work and heat take.
    fn sweat_and_shiver(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        for human in self.humans.registry.iter() {
            if !matches!(human.profile.status, mk_core::human::HumanStatus::Alive) {
                continue;
            }
            let sweated = human.body.heat.map_or(0.0, |h| h.lost_kg);
            if sweated > 0.0 {
                *self
                    .lost_since_drink
                    .entry(human.agent_id().to_string())
                    .or_insert(0.0) += sweated;
            }
            let met = human.body.warmth.map_or(0.0, |w| w.shivering_met);
            if met <= 0.0 {
                continue;
            }
            let kcal = self
                .labour
                .energy_kcal(&LabourBody::from_human(human), met, dt_s)
                .map_err(IslandLifeError::Labour)?;
            *self
                .labour_kcal
                .entry(human.agent_id().to_string())
                .or_insert(0.0) += kcal;
        }
        Ok(())
    }

    /// Air temperature outside the founders' house (°C).
    pub fn outdoors_at_home_c(&self) -> f64 {
        self.outdoors_c_at(self.placed.location)
    }

    /// Air temperature on a medium cell (°C).
    pub(super) fn outdoors_c_at(&self, (r, c): (usize, usize)) -> f64 {
        let at = |grid: &mk_core::grid::Grid2<f64>| {
            super::levels::sample_coarse_at_medium(|a, b| *grid.get(a, b), &self.domain, r, c)
        };
        at(&self.physical.climate.surface_temperature) + at(&self.physical.diurnal_offset_k)
            - crate::perception::KELVIN_TO_CELSIUS_OFFSET
    }

    /// Relative humidity outdoors on a medium cell (0-1).
    fn humidity_at(&self, (r, c): (usize, usize)) -> f64 {
        let (cr, cc) = super::levels::coarse_of_medium(&self.domain, r, c);
        super::weather::relative_humidity_at(
            &self.canon,
            &self.physical.weather,
            self.physical.vapour_remaining.as_ref(),
            self.outdoors_c_at((r, c)) + crate::perception::KELVIN_TO_CELSIUS_OFFSET,
            cr,
            cc,
        )
    }

    /// Floor of the room with the burner in it (m²).
    pub(super) fn fire_room_m2(&self) -> f64 {
        self.placed
            .layout
            .spaces
            .iter()
            .filter(|s| s.label == super::humans::FIRE_ROOM)
            .map(|s| (s.rect_m.x1 - s.rect_m.x0) * (s.rect_m.y1 - s.rect_m.y0))
            .sum()
    }

    /// Whether somebody sitting in an unheated room on `cell` would feel cold
    /// in the warmest clothes they have.
    pub(super) fn a_cold_room_at(&self, cell: (usize, usize)) -> bool {
        use crate::humans::warmth::{Air, Warmth};
        let air = Air {
            temperature_c: self.outdoors_c_at(cell),
            wind_m_s: 0.0,
            humidity: self.humidity_at(cell),
            roofed: true,
            at_the_fire: true,
            sun_w_m2: 0.0,
            shade_near: true,
        };
        let sitting = crate::humans::lifecycle::SITTING_MET;
        let core_c = crate::humans::body::CORE_SET_POINT_C;
        Warmth::feel(air, sitting, 0.0, core_c, false).cold > 0.0
    }

    /// Whether somebody is up at home and would be cold there with no fire.
    fn somebody_at_home_is_cold(&self) -> bool {
        if !self.a_cold_room_at(self.placed.location) {
            return false;
        }
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        self.humans.registry.iter().any(|h| {
            matches!(h.profile.status, mk_core::human::HumanStatus::Alive)
                && !h.circadian.asleep
                && self.is_at_home(h.agent_id(), self.standing_cell(h.agent_id(), rows, cols))
        })
    }

    /// Split wood there is to burn (kg): logs nobody has split will not (D63).
    fn wood_to_burn_kg(&self) -> f64 {
        self.split_wood_kg.min(self.founders_wood_kg()).max(0.0)
    }

    /// Wood in the store that is not a business's or another home's (kg).
    pub(super) fn founders_wood_kg(&self) -> f64 {
        (self.materials.stock_kg(Material::Wood) - self.society.total_attributed_kg(Material::Wood))
            .max(0.0)
    }

    /// Burn up to `wanted` kg of split wood; how much there was.
    fn burn_split_wood(&mut self, wanted: f64, ledger: &mut Ledger) -> f64 {
        let have = self.wood_to_burn_kg();
        let burned = wanted.min(have);
        if burned > 0.0 {
            self.materials
                .burn(Material::Wood, burned, ledger)
                .expect("no more than the store holds");
            self.split_wood_kg = (have - burned).max(0.0);
        }
        burned
    }

    /// `id`'s body pays for `worked_s` at the stove out of `dt_s`.
    pub(super) fn stands_cooking(
        &mut self,
        id: &str,
        cooking_met: f64,
        worked_s: f64,
        dt_s: f64,
    ) -> Result<(), IslandLifeError> {
        let Some(human) = self.humans.registry.get_human(id) else {
            return Ok(());
        };
        let body = LabourBody::from_human(human);
        let awake_met = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let cooking_met = cooking_met.max(awake_met);
        let share = (worked_s / dt_s.max(f64::MIN_POSITIVE)).min(1.0);
        let met = awake_met + (cooking_met - awake_met) * share;
        let extra = self
            .labour
            .energy_kcal(&body, met - awake_met, dt_s)
            .map_err(IslandLifeError::Labour)?;
        *self.labour_kcal.entry(id.to_string()).or_insert(0.0) += extra;
        if let Some(h) = self.humans.registry.get_human_mut(id) {
            h.labour_met = Some(met);
        }
        Ok(())
    }

    /// How much of `left_s` of cooking, as somebody who has cooked for years
    /// would do it, `id` gets through in `dt_s`, and how long they are at it
    /// (R11).
    pub(super) fn cooks_for(&self, id: &str, left_s: f64, dt_s: f64) -> (f64, f64) {
        let now_s = self.sim_time_s as f64;
        let slowness = self
            .skills
            .time_factor(&self.learning, id, Task::Cooking, now_s);
        if left_s * slowness > dt_s {
            (dt_s / slowness, dt_s)
        } else {
            (left_s, left_s * slowness)
        }
    }

    /// `id` has cooked a meal, and is the better at it.
    pub(super) fn has_cooked(&mut self, id: &str) {
        let now_s = self.sim_time_s as f64;
        self.skills
            .practise(&self.learning, id, Task::Cooking, 1.0, now_s);
        self.came_of(id, super::choice::Work::Cook, WORK_DONE);
    }

    /// What `id`, sitting down at home, can eat now (kg): what is cooked, or
    /// everything in the pantry as it is when there is no wood to cook on.
    /// While there is none, they spend `dt_s` cooking for everyone at home
    /// (D59), unless somebody else is at the stove.
    pub(super) fn cook_or_serve(&mut self, id: &str, dt_s: f64) -> Result<f64, IslandLifeError> {
        let pantry_kg = self.pantry_kg();
        let Some(burner) = self.wood_burner.as_ref() else {
            return Ok(pantry_kg);
        };
        let ready_kg = burner.kitchen.cooked_kg.min(pantry_kg);
        if ready_kg > EMPTY_POT_KG {
            return Ok(ready_kg);
        }
        let now = self.sim_time_s;
        let mut dish = match burner.kitchen.on_the_stove.clone() {
            Some(dish) if dish.tended_at_s == now => return Ok(0.0),
            Some(dish) => dish,
            None => {
                let meal = self.a_meal_for_everyone()?;
                let spec = &burner.spec;
                super::wood_burner::Dish {
                    food_kg: meal.0,
                    left_s: meal.1 * spec.cooking_s_per_person_day,
                    wood_left_kg: spec.cooking_kg(meal.1),
                    tended_at_s: now,
                }
            }
        };
        let cooking_met = burner.spec.cooking_met;
        let (worked_s, spent_s) = self.cooks_for(id, dish.left_s, dt_s);
        let part = if worked_s >= dish.left_s {
            1.0
        } else {
            worked_s / dish.left_s
        };
        let wood_kg = dish.wood_left_kg * part;
        if self.wood_to_burn_kg() < wood_kg {
            // Out of split wood: they eat it as it is.
            if let Some(burner) = self.wood_burner.as_mut() {
                burner.kitchen.on_the_stove = None;
            }
            return Ok(pantry_kg);
        }
        self.audited(|life, ledger| {
            life.burn_split_wood(wood_kg, ledger);
        })?;
        self.stands_cooking(id, cooking_met, spent_s, dt_s)?;
        dish.left_s -= worked_s;
        dish.wood_left_kg -= wood_kg;
        dish.tended_at_s = now;
        if part >= 1.0 {
            self.has_cooked(id);
        }
        if let Some(burner) = self.wood_burner.as_mut() {
            burner.wood_burned_kg += wood_kg;
            if part >= 1.0 {
                burner.kitchen.cooked_kg = dish.food_kg;
                burner.kitchen.on_the_stove = None;
            } else {
                burner.kitchen.on_the_stove = Some(dish);
            }
        }
        Ok(0.0)
    }

    /// A meal for everyone at home who is owed one: how much food it is (kg),
    /// with what they will burn while it cooks and they eat it, and how many
    /// people's food for a day that comes to.
    pub(super) fn a_meal_for_everyone(&self) -> Result<(f64, f64), IslandLifeError> {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let (mut owed_kgc, mut days, mut people) = (0.0, 0.0, 0.0);
        for human in self.humans.registry.iter() {
            let id = human.agent_id();
            if !matches!(human.profile.status, mk_core::human::HumanStatus::Alive)
                || !self.is_at_home(id, self.standing_cell(id, rows, cols))
            {
                continue;
            }
            let owed = self.respired_since_meal.get(id).copied().unwrap_or(0.0);
            owed_kgc += owed;
            days += owed / self.quiet_day_kgc(id)?.max(f64::MIN_POSITIVE);
            people += 1.0;
        }
        let cooking_s = self
            .wood_burner
            .as_ref()
            .map_or(0.0, |b| b.spec.cooking_s_per_person_day);
        let eating_s = crate::humans::needs::EATING_MINUTES_PER_DAY * 60.0;
        // Everybody goes on burning a day's food a day until it is eaten:
        // while it all cooks, and while they eat their own.
        let until_eaten_s = days * cooking_s + days / f64::max(people, 1.0) * eating_s;
        let more = until_eaten_s / 86_400.0;
        Ok((
            (owed_kgc + self.household_day_kgc(rows, cols)? * more)
                / composition(Material::PlantFood).carbon_per_kg,
            days + people * more,
        ))
    }

    /// The log burner for `dt_s`: while anyone is at home it warms
    /// the water through its wetback at the rate HEEP measured, and when
    /// they are cold it heats the lounge, from wood someone has split (D63),
    /// its carbon to the air (D59). With no split wood the burner is cold.
    fn wood_burner_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let Some(burner) = self.wood_burner.as_ref() else {
            return Ok(());
        };
        let heating_kwh = if self.somebody_at_home_is_cold() {
            burner
                .spec
                .heating_kwh(self.fire_room_m2(), self.outdoors_at_home_c(), dt_s)
        } else {
            0.0
        };
        let wanted = burner.wanted_kg(self.people_at_home() > 0, heating_kwh, dt_s);
        if wanted <= 0.0 {
            if let Some(burner) = self.wood_burner.as_mut() {
                burner.heating = false;
            }
            return Ok(());
        }
        self.audited(|life, ledger| {
            let burned = life.burn_split_wood(wanted, ledger);
            let wetback_kwh = life
                .wood_burner
                .as_ref()
                .map_or(0.0, |b| b.spec.wetback_heat_kwh(wanted, burned, dt_s));
            if let Some(burner) = life.wood_burner.as_mut() {
                burner.record(wanted, burned, dt_s);
                burner.heating = heating_kwh > 0.0 && burned >= wanted;
            }
            if let Some(cyl) = life.hot_water.as_mut() {
                let _ = cyl.step(wetback_kwh, 0.0, dt_s);
            }
        })
    }

    /// Open the books if this island has none: the founders' sourced
    /// deposits, and a business for each industry the island runs.
    fn install_economy(&mut self) -> Result<(), IslandLifeError> {
        let tariffs = Tariffs::from_reference(self.labour.library()).map_err(|e| {
            IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
        })?;
        self.tariffs = Some(tariffs);
        if let Some(money) = self.money.as_mut() {
            // Saved before paydays ran by themselves.
            money.enable_payroll(self.sim_time_s);
            return Ok(());
        }
        let has_oil = self.industry.as_ref().is_some_and(|c| !c.fields.is_empty());
        let enterprises: &[&str] = if has_oil { &[PETROLEUM] } else { &[] };
        let mut money = IslandEconomy::open(
            self.canon.orbital_period_s.round() as u64,
            self.sim_time_s,
            enterprises,
        )
        .map_err(IslandLifeError::Economy)?;
        money.enable_payroll(self.sim_time_s);
        self.money = Some(money);
        Ok(())
    }

    /// Found the town if this island has none (Task 8): its cell at the edge
    /// of the founders' land (`town_site`), each opening's smallest staff and
    /// their households from the packs and the seed (`town.rs`, D67),
    /// sampled whole through upstream's spawn and standing on that cell, or by
    /// their cottage on the estate if they work its farm,
    /// and the health and school businesses, Gem-D and Gem-K's, employing
    /// their staff at the industry's ordinary hourly rate (Stats NZ QES).
    /// An island whose river has no town-sized plant has no town yet.
    fn install_town(&mut self) -> Result<(), IslandLifeError> {
        if !self.scenario.founders_enabled {
            return Ok(());
        }
        let Some(money) = self.money.as_ref() else {
            return Ok(());
        };
        if money.enterprise(town::HEALTH).is_some() {
            return Ok(());
        }
        let Some(hydro) = self.placed.hydro.as_ref() else {
            return Ok(());
        };
        let Some(cell) = town_site(
            &self.physical,
            &self.ecology,
            &self.domain,
            hydro,
            self.placed.location,
        ) else {
            return Ok(());
        };
        let missing = |e: String| IslandLifeError::Labour(LabourError::MissingReference(e));
        let library = self.labour.library();
        let garden = super::stall::StallModels::from_reference(library).map_err(missing)?;
        // The farm has to feed the founders, the town and its own staff's
        // households, and each new grower brings another household.
        let founders: Vec<String> = self
            .humans
            .registry
            .iter()
            .map(|h| h.agent_id().to_string())
            .collect();
        let mut day_kgc = 0.0_f64;
        for id in &founders {
            day_kgc = day_kgc.max(self.quiet_day_kgc(id)?);
        }
        let has_plants =
            hydro.town.is_some() || self.industry.as_ref().is_some_and(|c| !c.fields.is_empty());
        let (mut growers, mut stock_hands) = (1, 1);
        let founded = loop {
            let mut openings = super::house_staff::openings();
            openings.extend(super::town_works::openings(has_plants));
            openings.extend(super::stall::openings(growers, stock_hands));
            let founded = town::found_from_reference(library, &openings, &self.scenario.seed)
                .map_err(missing)?;
            let mouths = founded.people.len() + founders.len();
            let needed = garden.growers_for(mouths as f64 * day_kgc, self.canon.orbital_period_s);
            // Everybody counted as an adult: no fewer hands than it takes.
            let hands = garden.stock_hands_for(
                founded.people.len() as f64 * day_kgc,
                founded.people.len() as f64,
                self.canon.orbital_period_s,
            );
            if needed <= growers && hands <= stock_hands {
                break founded;
            }
            growers = needed.max(growers).min(growers + 1);
            stock_hands = hands.max(stock_hands);
            if growers.max(stock_hands) > MOST_GROWERS {
                return Err(missing("no farm could feed its own staff".into()));
            }
        };
        let on_the_estate = |person: &town::Townsperson| {
            founded.people.iter().any(|worker| {
                worker.household == person.household
                    && worker
                        .job
                        .as_ref()
                        .is_some_and(|(business, _)| town::is_on_the_estate(business))
            })
        };
        let pay = PayReference::from_reference(library).map_err(|e| missing(format!("{e:?}")))?;
        let newcomer = |p: &town::Townsperson| Newcomer {
            agent_id: p.id.clone(),
            sex: if p.male {
                mk_core::human::BiologicalSex::Male
            } else {
                mk_core::human::BiologicalSex::Female
            },
            age_years: p.age_years,
        };
        let (staff, townspeople): (Vec<_>, Vec<_>) =
            founded.people.iter().partition(|p| on_the_estate(p));
        let staff: Vec<Newcomer> = staff.into_iter().map(newcomer).collect();
        let townspeople: Vec<Newcomer> = townspeople.into_iter().map(newcomer).collect();
        // The island keeps no calendar: its clock counts from the Unix epoch,
        // as upstream's founders' own births do.
        let now = chrono::DateTime::from_timestamp(self.sim_time_s as i64, 0)
            .ok_or_else(|| missing("the island's clock is out of range".into()))?;
        let profile = self.domain.profile();
        let birthplace = mk_core::human::astrology::GeoCoordinates {
            latitude: profile.reference_latitude_deg,
            longitude: profile.reference_longitude_deg,
        };
        let cottages: Vec<_> = founded
            .households
            .iter()
            .filter(|h| staff.iter().any(|p| h.members.contains(&p.agent_id)))
            .map(|h| {
                let bedrooms = town::cottage_bedrooms_for(h.members.len());
                super::estate_layout::StaffCottageSpec {
                    label: town::cottage_label(h.id),
                    // The others share.
                    occupant_ids: h.members.iter().take(bedrooms.into()).cloned().collect(),
                    bedrooms,
                }
            })
            .collect();
        self.house_the_staff(&cottages, cell)?;
        let farm = self
            .farm_cell()
            .ok_or_else(|| missing("the estate has no farm".into()))?;
        for (cell, people) in [(farm, &staff), (cell, &townspeople)] {
            settle_in_town(
                &mut self.humans,
                &self.rng,
                self.tick,
                now,
                birthplace,
                cell,
                people,
            )
            .map_err(IslandLifeError::Human)?;
        }
        for person in staff.iter().chain(&townspeople) {
            if let Some(h) = self.humans.registry.get_human(&person.agent_id) {
                self.materials
                    .register_human(h.agent_id(), h.body.weight_kg);
            }
            self.townsfolk.insert(person.agent_id.clone());
        }
        self.record_town_parentage();
        self.keep_children_with_mothers();
        // Households arrive close; everybody else is a stranger to them.
        for household in &founded.households {
            for (i, a) in household.members.iter().enumerate() {
                for b in &household.members[i + 1..] {
                    self.humans
                        .spend_time_together(a, b, crate::humans::bonds::CLOSE_FRIEND_H);
                }
            }
            // The second member of a household is the worker's partner.
            if let [worker, partner, ..] = household.members.as_slice() {
                self.humans.make_partners(worker, partner);
            }
        }
        let industry = |name: &str| match name {
            town::HEALTH => Some("Health Care and Social Assistance"),
            town::SCHOOL => Some("Education and Training"),
            town::POWER => Some("Electricity, Gas, Water and Waste Services"),
            town::HOMES => Some("Rental, Hiring and Real Estate Services"),
            town::BANK => Some("Financial and Insurance Services"),
            town::FORESTRY => Some("Forestry and Mining"),
            _ => None,
        };
        let money = self.money.as_mut().expect("checked above");
        for name in [
            town::HEALTH,
            town::SCHOOL,
            town::ESTATE_FARM,
            town::ESTATE_HOUSE,
            town::HOMES,
            town::BANK,
            town::FORESTRY,
        ]
        .into_iter()
        .chain(has_plants.then_some(town::POWER))
        {
            money
                .enterprises
                .push(Enterprise::new(name, money.owners.clone()));
        }
        for person in &founded.people {
            let Some((enterprise, role)) = &person.job else {
                continue;
            };
            let rate = industry(enterprise)
                .and_then(|i| pay.industry_rate(i))
                .or_else(|| {
                    town::is_on_the_estate(enterprise)
                        .then(|| {
                            pay.occupation_rate(if role == town::SUPERVISOR {
                                "Managers"
                            } else if enterprise == town::ESTATE_HOUSE {
                                "Community and personal service workers"
                            } else {
                                "Labourers"
                            })
                        })
                        .flatten()
                })
                .ok_or_else(|| missing(format!("no wage for {enterprise}")))?;
            let business = money
                .enterprises
                .iter_mut()
                .find(|e| &e.name == enterprise)
                .ok_or_else(|| missing(format!("no business {enterprise}")))?;
            if role == town::ACCOUNTANT {
                business.hire_admin(&pay, &person.id, rate)
            } else {
                business.hire(&pay, &person.id, rate)
            }
            .map_err(|e| missing(format!("{e:?}")))?;
        }
        self.town_cell = Some(cell);
        self.open_stall(garden, growers)
    }

    /// Put the staff's cottages up on the founders' land, on whichever of
    /// their house's four cells is nearest the `town` and has the ground
    /// for them. That is where the farm is.
    fn house_the_staff(
        &mut self,
        cottages: &[super::estate_layout::StaffCottageSpec],
        town: (usize, usize),
    ) -> Result<(), IslandLifeError> {
        let size = self.domain.cell_size_m(DomainLevel::Medium);
        let mut block = super::property::estate_block(self.placed.location);
        block.sort_by_key(|c| {
            (
                c.0.abs_diff(town.0).pow(2) + c.1.abs_diff(town.1).pow(2),
                *c,
            )
        });
        let mut placed = Ok(());
        for (row, col) in block {
            let ground = super::estate_layout::Rect {
                x0: col as f64 * size,
                y0: row as f64 * size,
                x1: (col + 1) as f64 * size,
                y1: (row + 1) as f64 * size,
            };
            placed = self.place_staff_cottages(cottages, Some(ground));
            if placed.is_ok() {
                break;
            }
        }
        placed
    }

    /// Mark out the founders' land: about as much as the town of Pukekohe
    /// covers (owner, 2026-10-13).
    fn install_estate_land(&mut self) -> Result<(), IslandLifeError> {
        if !self.placed.land.is_empty() {
            return Ok(());
        }
        const KEY: &str = "pukekohe_urban_area_land_area";
        let km2 = self
            .labour
            .library()
            .item(crate::validation::ReferenceDomain::Industry, KEY)
            .and_then(|i| i.table())
            .and_then(|t| t.get("urban_rural_2023", "land_area_km2"))
            .ok_or_else(|| IslandLifeError::MissingReference(format!("industry/{KEY}")))?;
        let town = self.placed.hydro.as_ref().and_then(|hydro| {
            town_site(
                &self.physical,
                &self.ecology,
                &self.domain,
                hydro,
                self.placed.location,
            )
        });
        self.placed.land = super::property::estate_land(
            &self.physical,
            &self.ecology,
            &self.domain,
            self.placed.location,
            town,
            km2 * 1.0e6,
        );
        Ok(())
    }

    /// Who has a job in the town they could go and work at now: grown, not
    /// already busy with something else, and with hours of the fortnight left.
    /// Those learning a profession are offered their lessons like a job.
    fn open_jobs(&self) -> BTreeMap<String, super::humans::OpenJob> {
        let (Some(money), Some(town)) = (self.money.as_ref(), self.town_cell) else {
            return BTreeMap::new();
        };
        let offer = |id: &str, hourly_cents: super::economy::money::Cents, workplace| {
            let fortnight_cents = hourly_cents as f64 * super::society::FORTNIGHT_HOURS;
            let savings = money
                .ledger
                .balance(&super::economy::money::Holder::Person(id.to_string()))
                .max(0) as f64;
            super::humans::OpenJob {
                wage_need: fortnight_cents / (fortnight_cents + savings),
                workplace,
            }
        };
        let mut jobs = BTreeMap::new();
        for (workplace, staff) in money.enterprises.iter().flat_map(|e| {
            let workplace = self.workplace_of(&e.name).unwrap_or(town);
            e.staff.iter().map(move |s| (workplace, s))
        }) {
            let id = &staff.person;
            // There is only so much to do in a garden.
            if staff.hours_unpaid + staff.leave_hours_unpaid >= super::society::FORTNIGHT_HOURS
                || self.garden_is_tended(id)
                || self.has_nothing_to_go_in_for(id)
                || !self.townsfolk.contains(id)
                || self.is_on_an_errand(id)
                || !self.humans.registry.get_human(id).is_some_and(|h| {
                    h.development.age_years >= super::embodiment::MINIMUM_ADULT_CONSENT_AGE_YEARS
                })
            {
                continue;
            }
            jobs.insert(id.clone(), offer(id, staff.hourly_cents, workplace));
        }
        // Whoever is learning a profession wants the pay it will bring them,
        // and goes while there is somebody at work to learn from.
        for (id, hourly_cents) in self.lessons_now() {
            if !self.is_on_an_errand(&id) {
                let lesson = offer(&id, hourly_cents, town);
                jobs.insert(id, lesson);
            }
        }
        jobs
    }

    /// Whether `id` is out for food or water, on a saw crew or at a timed
    /// task, and so cannot also be at work.
    pub(super) fn is_on_an_errand(&self, id: &str) -> bool {
        self.actions.has_active(id)
            || self.foraging.contains_key(id)
            || self.water_trips.contains_key(id)
            || self.is_on_a_saw_crew(id)
    }

    /// Hours at the town's practice and school (Task 8): a member of staff
    /// who is alive, awake, in the town and whose own choice right now is
    /// to work (upstream's autonomy chose a working action, not rest, food,
    /// water, shelter or company) works `dt_s` at their job, on the books
    /// for the next pay run. Nobody is rostered: an hour counts only when
    /// the person chose to spend it working. Being at work without working
    /// earns nothing (owner, 2026-12-24), nor does a minute already spent out
    /// for food or water, or cooking and eating at home.
    fn town_work(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let Some(town) = self.town_cell else {
            return Ok(());
        };
        let farm = self.farm_cell();
        let on = |h: &crate::humans::HumanBeing, cell: (usize, usize)| {
            (h.position.row, h.position.col) == (cell.0 as i32, cell.1 as i32)
        };
        if self.money.is_none() {
            return Ok(());
        }
        let pay = PayReference::from_reference(self.labour.library()).map_err(|e| {
            IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
        })?;
        let at_work: Vec<String> = self
            .humans
            .registry
            .iter()
            .filter(|h| {
                self.townsfolk.contains(h.agent_id())
                    || (!self.actions.has_active(h.agent_id())
                        && matches!(
                            self.embodiments.cognition_provider(h.agent_id()),
                            super::embodiment::CognitionProvider::External { .. }
                        ))
            })
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| !h.circadian.asleep)
            .filter(|h| on(h, town) || farm.is_some_and(|farm| on(h, farm)))
            .filter(|h| is_working(h.economy_action.kind))
            .filter(|h| {
                !self.foraging.contains_key(h.agent_id())
                    && !self.water_trips.contains_key(h.agent_id())
                    && !self.at_table.contains(h.agent_id())
            })
            .map(|h| h.agent_id().to_string())
            .collect();
        self.learn_beside_them(&at_work, dt_s)?;
        let mut in_the_house = Vec::new();
        let mut in_the_woods = Vec::new();
        let Some(money) = self.money.as_mut() else {
            return Ok(());
        };
        for id in at_work {
            let at_the_farm = self
                .humans
                .registry
                .get_human(&id)
                .zip(farm)
                .is_some_and(|(h, farm)| on(h, farm));
            for enterprise in &mut money.enterprises {
                if at_the_farm != town::is_on_the_estate(&enterprise.name) {
                    continue;
                }
                if !self.actions.free_to_work_at(&id, &enterprise.name) {
                    continue;
                }
                let staff = enterprise.staff.iter().find(|s| s.person == id);
                if let Some(staff) = staff.filter(|s| !super::society::is_away(s)) {
                    if enterprise.name == town::FORESTRY {
                        in_the_woods.push(id.clone());
                        continue;
                    }
                    let teaches = !staff.admin;
                    if enterprise.name == town::ESTATE_HOUSE && !staff.admin {
                        in_the_house.extend(enterprise.place_of(&id).map(|at| (id.clone(), at)));
                    }
                    let mut hours = dt_s / 3_600.0;
                    if let (town::SCHOOL, true, Some(housing)) =
                        (enterprise.name.as_str(), teaches, self.housing.as_mut())
                    {
                        housing.taught_h += hours;
                    }
                    if let (town::ESTATE_FARM, Some(stall), Some(models)) = (
                        enterprise.name.as_str(),
                        self.stall.as_mut(),
                        self.stall_models.as_ref(),
                    ) {
                        // Paid for the garden's work, not for standing in it.
                        hours = hours.min(stall.garden.hours_due(&models.garden));
                        stall.garden.record_work(hours);
                    }
                    if let (true, Some(housing)) = (
                        super::town_works::has_a_list(&enterprise.name),
                        self.housing.as_mut(),
                    ) {
                        hours = housing.work_off(&enterprise.name, hours);
                    }
                    let trade = Trade::of_business(&enterprise.name, staff.admin);
                    self.work_done.push((id.clone(), trade, hours * 3_600.0));
                    enterprise.record_hours(&pay, &id, hours).map_err(|e| {
                        IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
                    })?;
                }
            }
        }
        for (id, place) in in_the_house {
            self.keep_house(&id, place, dt_s)?;
        }
        for id in in_the_woods {
            let hours = self.forestry_work(&id, dt_s / 3_600.0)?;
            self.work_done
                .push((id.clone(), Trade::Forestry, hours * 3_600.0));
            if let Some(forestry) = self
                .money
                .iter_mut()
                .flat_map(|m| &mut m.enterprises)
                .find(|e| e.name == town::FORESTRY)
            {
                forestry.record_hours(&pay, &id, hours).map_err(|e| {
                    IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
                })?;
            }
        }
        Ok(())
    }

    /// The month's money, once a month has ended: loan instalments, each
    /// business's close and dividends, and the money audit. Every 14 days the
    /// staff's pay falls due, for somebody to process.
    fn economy_step(&mut self) -> Result<(), IslandLifeError> {
        let now_s = self.sim_time_s;
        if let Some(economy) = self.money.as_mut() {
            economy.call_scheduled_paydays(now_s);
        }
        self.take_up_payroll()?;
        if now_s.is_multiple_of(86_400) {
            self.fill_vacancies().map_err(IslandLifeError::Society)?;
            self.cash_in_the_leave_of_the_dead();
            self.take_people_in();
            self.move_house()?;
            self.take_up_learning();
        }
        self.bill_homes()?;
        self.take_up_arrears()?;
        self.take_up_a_roof();
        if let Some(economy) = self
            .money
            .as_mut()
            .filter(|economy| now_s >= economy.next_month_s)
        {
            let pay = PayReference::from_reference(self.labour.library()).map_err(|e| {
                IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
            })?;
            economy
                .advance(now_s, &pay)
                .map_err(IslandLifeError::Economy)?;
        }
        Ok(())
    }

    /// Who may process `name`'s pay: its living administration team, or its
    /// living owners while it has none.
    pub fn payroll_processors(&self, name: &str) -> Vec<String> {
        let Some(enterprise) = self.money.as_ref().and_then(|m| m.enterprise(name)) else {
            return Vec::new();
        };
        let able = |id: &str| {
            self.humans.registry.get_human(id).is_some_and(|h| {
                matches!(h.profile.status, mk_core::human::HumanStatus::Alive)
                    && h.development.age_years >= super::embodiment::MINIMUM_ADULT_CONSENT_AGE_YEARS
            })
        };
        // Its own administration team, or else the bank's accountant.
        let bank = self
            .money
            .as_ref()
            .and_then(|m| m.enterprise(town::BANK))
            .filter(|bank| bank.shareholders == enterprise.shareholders);
        for office in [Some(enterprise), bank].into_iter().flatten() {
            let admins: Vec<String> = office
                .staff
                .iter()
                .filter(|s| s.admin && able(&s.person))
                .map(|s| s.person.clone())
                .collect();
            if !admins.is_empty() {
                return admins;
            }
        }
        let owners: Vec<String> = enterprise
            .shareholders
            .iter()
            .filter_map(|(holder, _)| match holder {
                super::economy::money::Holder::Person(id) if able(id) => Some(id.clone()),
                _ => None,
            })
            .collect();
        if !owners.is_empty() {
            return owners;
        }
        // Nobody grown owns it any more: its staff see to their own pay.
        enterprise
            .staff
            .iter()
            .filter(|s| able(&s.person))
            .map(|s| s.person.clone())
            .collect()
    }

    /// Where pay is waiting, the first of those who may process it, is awake
    /// and is free sits down to it. It is a duty (owner, 2026-12-24), so it
    /// comes before company, exploring and other work, but not before food,
    /// water, shelter or rest. Someone an external agent acts for decides for
    /// themselves (`ProcessPayroll`).
    fn take_up_payroll(&mut self) -> Result<(), IslandLifeError> {
        let waiting: Vec<String> = self.money.as_ref().map_or_else(Vec::new, |m| {
            m.enterprises
                .iter()
                .filter(|e| e.payroll_due_s.is_some() && !self.actions.pay_in_hand(&e.name))
                .map(|e| e.name.clone())
                .collect()
        });
        for enterprise in waiting {
            if let Some(inhabitant_id) = self.free_bookkeeper(&enterprise) {
                self.submit_native_timed_action(super::actions::NativeTimedActionCommand {
                    inhabitant_id,
                    request: super::actions::TimedActionRequest::ProcessPayroll { enterprise },
                })
                .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
            }
        }
        Ok(())
    }

    /// The first of those who keep `enterprise`'s books who decides for
    /// themselves, is awake and has nothing more pressing to do.
    fn free_bookkeeper(&self, enterprise: &str) -> Option<String> {
        self.payroll_processors(enterprise).into_iter().find(|id| {
            matches!(
                self.embodiments.cognition_provider(id),
                super::embodiment::CognitionProvider::Native
            ) && !self.is_on_an_errand(id)
                && self.humans.registry.get_human(id).is_some_and(|h| {
                    !h.circadian.asleep && !answers_the_body(h.economy_action.kind)
                })
        })
    }

    /// Where rent is a month overdue, whoever keeps Gem Homes' books sits
    /// down and writes it up. Putting anybody out is never taken up here: a
    /// person has to choose it.
    fn take_up_arrears(&mut self) -> Result<(), IslandLifeError> {
        if self.actions.arrears_in_hand() || self.arrears_to_document().is_empty() {
            return Ok(());
        }
        if let Some(inhabitant_id) = self.free_bookkeeper(super::town::HOMES) {
            self.submit_native_timed_action(super::actions::NativeTimedActionCommand {
                inhabitant_id,
                request: super::actions::TimedActionRequest::DocumentArrears,
            })
            .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
        }
        Ok(())
    }

    /// Whether `id` holds one end of a two-person saw just now.
    fn is_on_a_saw_crew(&self, id: &str) -> bool {
        self.hauling.iter().any(|(primary, job)| {
            job.tasks.front().is_some_and(|task| match &task.action {
                timber::HaulAction::CrossCutCrew { partner_id, .. } => {
                    primary == id || partner_id == id
                }
                _ => false,
            })
        })
    }

    /// `processor` has finished `name`'s pay run after `worked_s`: their own
    /// time goes on the books if they are on its staff, everyone is paid as
    /// far as the business's money goes, and the payslips are filed. Returns
    /// how many payslips there were.
    pub(super) fn pay_staff(
        &mut self,
        name: &str,
        processor: &str,
        worked_s: f64,
    ) -> Result<usize, IslandLifeError> {
        let pay = PayReference::from_reference(self.labour.library()).map_err(|e| {
            IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
        })?;
        let now_s = self.sim_time_s;
        let Some(money) = self.money.as_mut() else {
            return Ok(0);
        };
        let on_the_staff = |e: &Enterprise| e.staff.iter().any(|s| s.person == processor);
        // The bank's accountant is paid by the bank.
        let whose = [name, town::BANK]
            .into_iter()
            .find(|n| money.enterprise(n).is_some_and(on_the_staff));
        if let Some(enterprise) = money
            .enterprises
            .iter_mut()
            .find(|e| Some(e.name.as_str()) == whose)
        {
            enterprise
                .record_hours(&pay, processor, worked_s / 3_600.0)
                .map_err(|e| IslandLifeError::Economy(e.into()))?;
        }
        // A business of theirs that everybody has left unpaid can neither earn
        // nor take anybody on until it has settled with them.
        let shut = money
            .enterprise(name)
            .is_some_and(|e| e.staff.is_empty() && !e.vacancies.is_empty());
        if shut || super::town::OWNERS_COVER_PAY.contains(&name) {
            // An external agent's money is spent only when it chooses.
            let embodiments = &self.embodiments;
            money
                .owners_cover_pay(now_s, name, &pay, |owner| {
                    matches!(owner, super::economy::money::Holder::Person(id)
                    if matches!(
                        embodiments.cognition_provider(id),
                        super::embodiment::CognitionProvider::Native
                    ))
                })
                .map_err(IslandLifeError::Economy)?;
        }
        let slips = money
            .pay_staff_of(name, &pay, now_s, processor)
            .map_err(IslandLifeError::Economy)?;
        self.file_payslips(&slips)
            .map_err(IslandLifeError::Society)?;
        // Being paid in full is good news, and being left short is not: it is
        // held against whoever owns the business.
        let owners: Vec<String> = self
            .money
            .iter()
            .flat_map(|m| &m.enterprises)
            .filter(|e| e.name == name)
            .flat_map(|e| &e.shareholders)
            .filter_map(|(holder, _)| match holder {
                super::economy::money::Holder::Person(id) => Some(id.clone()),
                _ => None,
            })
            .collect();
        for slip in &slips {
            if slip.owed > 0 {
                self.moves(&slip.person, feelings::LEFT_UNPAID);
                for owner in &owners {
                    self.wrongs(owner, &slip.person, feelings::WRONG_OF_UNPAID_WORK);
                }
            } else if slip.paid > 0 {
                self.moves(&slip.person, feelings::PAID);
            }
        }
        self.weigh_the_job(name, &slips);
        self.take_a_holiday(name)?;
        Ok(slips.len())
    }

    /// The bank's terms, from the reference packs.
    pub(super) fn finance_reference(&self) -> Result<FinanceReference, IslandLifeError> {
        FinanceReference::from_reference(self.labour.library())
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}"))))
    }

    /// Sell a town home from the founders to `buyer` using the island's bank
    /// terms when `mortgage_months` is provided (Task 7 / Task 8).
    pub fn sell_home_to_villager(
        &mut self,
        buyer: &str,
        price_cents: i64,
        mortgage_months: Option<u32>,
        memo: &str,
    ) -> Result<(), IslandLifeError> {
        let finance = self.finance_reference()?;
        let now_s = self.sim_time_s;
        let money = self
            .money
            .as_mut()
            .ok_or_else(|| IslandLifeError::MissingReference("economy not opened".into()))?;
        money
            .sell_home_to_villager(now_s, buyer, price_cents, mortgage_months, &finance, memo)
            .map_err(IslandLifeError::Economy)
    }

    /// Sell `enterprise_name` from the founders to `buyer` (Task 7).
    pub fn sell_enterprise_to_villager(
        &mut self,
        enterprise_name: &str,
        buyer: &str,
        price_cents: i64,
        mortgage_months: Option<u32>,
    ) -> Result<(), IslandLifeError> {
        let finance = self.finance_reference()?;
        let now_s = self.sim_time_s;
        let money = self
            .money
            .as_mut()
            .ok_or_else(|| IslandLifeError::MissingReference("economy not opened".into()))?;
        money
            .sell_enterprise_to_villager(
                now_s,
                enterprise_name,
                buyer,
                price_cents,
                mortgage_months,
                &finance,
            )
            .map_err(IslandLifeError::Economy)
    }

    /// Settle a household's electricity and water utility meters using the
    /// island's tariffs and books (Task 7).
    #[allow(clippy::too_many_arguments)]
    pub fn settle_household_utility_bill(
        &mut self,
        payer: &str,
        meters: &mut super::economy::market::Meters,
        power_billing: &mut super::economy::money::BillingAccount,
        water_billing: &mut super::economy::money::BillingAccount,
        power_enterprise: &str,
        water_enterprise: &str,
        max_payment_cents: Option<i64>,
    ) -> Result<super::economy::island::UtilitySettlement, IslandLifeError> {
        let now_s = self.sim_time_s;
        let tariffs = self
            .tariffs
            .as_ref()
            .ok_or_else(|| IslandLifeError::MissingReference("tariffs not loaded".into()))?;
        let money = self
            .money
            .as_mut()
            .ok_or_else(|| IslandLifeError::MissingReference("economy not opened".into()))?;
        money
            .settle_household_utility_bill(
                now_s,
                payer,
                meters,
                tariffs,
                power_billing,
                water_billing,
                power_enterprise,
                water_enterprise,
                max_payment_cents,
            )
            .map_err(IslandLifeError::Economy)
    }

    /// Settle a tenant household's monthly rent and utility bills, evicting
    /// the tenant if they stop paying for a month.
    #[allow(clippy::too_many_arguments)]
    pub fn settle_household_rent_and_bills(
        &mut self,
        tenancy: &mut super::economy::island::Tenancy,
        meters: &mut super::economy::market::Meters,
        power_billing: &mut super::economy::money::BillingAccount,
        water_billing: &mut super::economy::money::BillingAccount,
        housing_enterprise: &str,
        power_enterprise: &str,
        water_enterprise: &str,
        max_payment_cents: Option<i64>,
    ) -> Result<super::economy::island::RentSettlement, IslandLifeError> {
        let now_s = self.sim_time_s;
        let tariffs = self
            .tariffs
            .as_ref()
            .ok_or_else(|| IslandLifeError::MissingReference("tariffs not loaded".into()))?;
        let money = self
            .money
            .as_mut()
            .ok_or_else(|| IslandLifeError::MissingReference("economy not opened".into()))?;
        money
            .settle_household_rent_and_bills(
                now_s,
                tenancy,
                meters,
                tariffs,
                power_billing,
                water_billing,
                housing_enterprise,
                power_enterprise,
                water_enterprise,
                max_payment_cents,
            )
            .map_err(IslandLifeError::Economy)
    }

    /// Have a human accountant document unpaid rent/utilities for `tenancy`.
    pub fn document_delinquency(
        &self,
        accountant_id: &str,
        tenancy: &super::economy::island::Tenancy,
        power_billing: &super::economy::money::BillingAccount,
        water_billing: &super::economy::money::BillingAccount,
    ) -> Option<super::economy::island::DelinquencyNotice> {
        self.money.as_ref()?.document_delinquency(
            self.sim_time_s,
            accountant_id,
            tenancy,
            power_billing,
            water_billing,
        )
    }

    /// Have a human housing manager execute an eviction from a documented
    /// [`DelinquencyNotice`].
    pub fn execute_eviction(
        &self,
        housing_manager_id: &str,
        notice: &super::economy::island::DelinquencyNotice,
        tenancy: &mut super::economy::island::Tenancy,
    ) -> bool {
        self.money
            .as_ref()
            .is_some_and(|m| m.execute_eviction(housing_manager_id, notice, tenancy))
    }

    /// Let `person_id` freely choose among offered enterprise jobs using their
    /// `Will` and current fatigue (R14).
    pub fn choose_enterprise_job_for(
        &self,
        person_id: &str,
        jobs: &[super::choice::EnterpriseJob],
        reservation_score: f64,
    ) -> Option<super::choice::JobDecision> {
        let will = self.wills.0.get(person_id)?;
        let fatigue = self
            .humans
            .registry
            .iter()
            .find(|h| h.agent_id() == person_id)
            .map_or(0.0, |h| h.needs.fatigue);
        Some(will.choose_enterprise_job(jobs, reservation_score, fatigue, &[]))
    }

    /// Load the oil chain's models, and survey the island's petroleum
    /// deposits into fields if this island has not done so yet.
    fn install_industry(&mut self) -> Result<(), IslandLifeError> {
        let models = ChainModels::load_default().map_err(|e| {
            IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
        })?;
        if self.industry.is_none() {
            self.industry = Some(IndustryChain::survey(
                &self.physical.geophysics.deposits,
                &models,
                &self.scenario.seed,
            ));
        }
        self.chain_models = Some(models);
        Ok(())
    }

    /// Opt into the food and timber enterprise chain (Task 7b) using
    /// `config` (such as `MinimalStartConfig::default()`).
    pub fn enable_food_timber_estate(
        &mut self,
        config: super::industry::food_timber_estate::MinimalStartConfig,
    ) -> Result<(), IslandLifeError> {
        let models = super::industry::food_timber_estate::EnterpriseModels::from_reference(
            self.labour.library(),
        )
        .map_err(|e| IslandLifeError::MissingReference(e.to_string()))?;
        let estate =
            super::industry::food_timber_estate::FoodTimberEstate::minimal_start(&models, config)
                .map_err(IslandLifeError::FoodTimber)?;
        self.enterprise_models = Some(models);
        self.food_timber = Some(estate);
        Ok(())
    }

    /// The oil chain for `dt_s`: the fields produce and the refinery runs
    /// (D58); then the depot fills the estate's diesel back up to what the
    /// scenario opened with, from the refinery's distillate. That diesel's
    /// carbon stays material until a generator or engine burns it.
    fn industry_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        if self.industry.as_ref().is_some_and(|c| !c.fields.is_empty()) {
            // The depot delivers only what the founders can pay for at the pump
            // price (Task 7); with no books the delivery is not charged.
            let budget = match (self.money.as_ref(), self.tariffs.as_ref()) {
                (Some(money), Some(tariffs)) => money.diesel_budget().map(|b| (b, *tariffs)),
                _ => None,
            };
            // Nobody has been round it for a week: it has shut itself down.
            let shut_down = self.is_neglected(town::POWER);
            let mut sold: Vec<(&str, super::economy::money::Cents)> = Vec::new();
            self.audited(|life, ledger| {
                let (Some(chain), Some(models)) =
                    (life.industry.as_mut(), life.chain_models.as_ref())
                else {
                    return;
                };
                if !shut_down {
                    chain.step(dt_s, models, ledger);
                }
                let config = &life.scenario.estate_energy;
                let mut left = budget.as_ref().map(|(cents, _)| *cents);
                for (fuel, name, full_l) in [
                    (FuelKind::Diesel, "diesel", config.diesel_litres),
                    (FuelKind::Petrol, "petrol", config.petrol_litres),
                ] {
                    let mut wanted_l = (full_l - life.energy.stored_litres(fuel)).max(0.0);
                    let cents_per_l = budget.as_ref().map(|(_, t)| match fuel {
                        FuelKind::Diesel => t.diesel_cents_per_litre,
                        FuelKind::Petrol => t.petrol_cents_per_litre,
                    });
                    if let (Some(left), Some(cents_per_l)) = (left, cents_per_l) {
                        // Less a cent for the price's rounding.
                        wanted_l = wanted_l.min(((left - 1).max(0) as f64 / cents_per_l).max(0.0));
                    }
                    let l_per_t = 1000.0 / fuel.kg_per_litre();
                    let (tonnes, kgc) = match fuel {
                        FuelKind::Diesel => chain.take(Product::Distillate, wanted_l / l_per_t),
                        FuelKind::Petrol => chain.take_petrol(models, wanted_l / l_per_t),
                    };
                    let litres = tonnes * l_per_t;
                    life.energy.deliver_island_fuel(fuel, litres, kgc);
                    if let (Some(left), Some(cents_per_l)) = (left.as_mut(), cents_per_l) {
                        let cents = (litres * cents_per_l).round() as super::economy::money::Cents;
                        *left -= cents;
                        sold.push((name, cents));
                    }
                }
            })?;
            let now_s = self.sim_time_s;
            if let Some(money) = self.money.as_mut() {
                for (name, cents) in sold.into_iter().filter(|(_, cents)| *cents > 0) {
                    money
                        .sell_fuel(now_s, cents, name)
                        .map_err(IslandLifeError::Economy)?;
                }
            }
        }
        if self.food_timber.is_some() && self.enterprise_models.is_some() {
            let soil_modifier = self.soil_growth_modifier(self.placed.location);
            let cell_area_m2 = self.domain.cell_area_m2(DomainLevel::Medium);
            let mut step_result: Result<(), IslandLifeError> = Ok(());
            self.audited(|life, ledger| {
                let (Some(estate), Some(models)) =
                    (life.food_timber.as_mut(), life.enterprise_models.as_ref())
                else {
                    return;
                };
                if let Err(err) = estate.step_and_settle(
                    models,
                    dt_s,
                    0.0,
                    soil_modifier,
                    super::industry::food_timber_estate::EstateLand {
                        ecology: &mut life.ecology,
                        cell: life.placed.location,
                        cell_area_m2,
                    },
                    &mut life.materials,
                    ledger,
                    None,
                ) {
                    step_result = Err(IslandLifeError::FoodTimber(err));
                }
            })?;
            step_result?;
        }
        Ok(())
    }

    /// Put a rainwater tank on the house: its roof is the house's footprint,
    /// and its size is what the estate's climatology needs for the people
    /// at home (whole tanks, at least one). It starts full, as a lived-in
    /// house's would: the water comes out of the estate cell's soil, where
    /// earlier rain put it. An estate with no house gets no tank.
    /// Survey the island's mineral sites (`regional::resources`).
    fn install_resources(&mut self) -> Result<(), IslandLifeError> {
        let models = super::resources::SecondaryModels::from_reference(self.labour.library())
            .map_err(|e| {
                IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
            })?;
        self.resources = Some(super::resources::IslandResources::survey(
            &self.physical,
            &self.domain,
            &self.scenario.seed,
            &models,
        ));
        Ok(())
    }

    /// Everyone whose choice is to mine, with the shed's gold pan, works
    /// the placer nearest them by hand (D9): they walk there over the
    /// ground, pan for the packs' working day at the panning MET, walk
    /// home, and the day's gold goes into the store. A job left part-way
    /// is taken up again where it was; a placer worked out ends it.
    fn mine(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        if self.resources.is_none() || !self.estate_has_tool(PANNING_TOOL) {
            return Ok(());
        }
        let awake_met = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let panning = self
            .labour
            .pan_gravel(LabourTool::GoldPan, 0.0, false)
            .map_err(IslandLifeError::Labour)?;
        let miners: Vec<(String, (f64, f64), LabourBody)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| !self.actions.has_active(h.agent_id()))
            .filter(|h| h.economy_action.kind == crate::humans::ActionKind::Mine)
            .filter_map(|h| {
                let at = self
                    .positions
                    .0
                    .get(h.agent_id())
                    .and_then(|p| match p.space {
                        Space::Outdoors => Some(p.position_m),
                        Space::Inside(_) => None,
                    })?;
                Some((h.agent_id().to_string(), at, LabourBody::from_human(h)))
            })
            .collect();
        for (id, at, body) in miners {
            if !self.mining.contains_key(&id) {
                let Some((site_id, there)) = self.chosen_placer(&id, at) else {
                    continue;
                };
                let distance = (there.0 - at.0).hypot(there.1 - at.1);
                let out = self
                    .labour
                    .walking_time_s(&body, distance, self.climb_m(at, there), 0.0)
                    .map_err(IslandLifeError::Labour)?;
                let back = self
                    .labour
                    .walking_time_s(&body, distance, self.climb_m(there, at), 0.0)
                    .map_err(IslandLifeError::Labour)?;
                self.mining.insert(
                    id.clone(),
                    MiningJob {
                        site_id,
                        walk_s: 0.5 * (out + back),
                        worked_s: 0.0,
                    },
                );
            }
            // A beginner takes longer over the packs' day of gravel (R11).
            let pan_s = panning.duration_s
                * self.skills.time_factor(
                    &self.learning,
                    &id,
                    Task::Panning,
                    self.sim_time_s as f64,
                );
            let job = self.mining.get_mut(&id).expect("planned above");
            let at_pan = (job.walk_s..job.walk_s + pan_s).contains(&job.worked_s);
            let met = if at_pan { panning.met } else { WALKING_MET };
            job.worked_s += dt_s;
            let done = job.worked_s >= 2.0 * job.walk_s + pan_s;
            let site_id = job.site_id;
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
                .record(&self.physique_models, &id, met, dt_s, 0.0);
            if at_pan {
                self.at_work(&id, Trade::Mining, dt_s);
            }
            if let Some(h) = self.humans.registry.get_human_mut(&id) {
                h.labour_met = Some(met);
            }
            if done {
                self.mining.remove(&id);
                let now_s = self.sim_time_s as f64;
                self.skills
                    .practise(&self.learning, &id, Task::Panning, 1.0, now_s);
                let models =
                    super::resources::SecondaryModels::from_reference(self.labour.library())
                        .map_err(|e| {
                            IslandLifeError::Labour(LabourError::MissingReference(format!("{e:?}")))
                        })?;
                let resources = self.resources.as_mut().expect("checked above");
                // A site worked out while they walked yields nothing.
                let gave = match resources.work_day(
                    site_id,
                    LabourTool::GoldPan,
                    false,
                    &self.labour,
                    &models,
                ) {
                    Ok(work) => {
                        self.materials
                            .bank_mined(super::materials::Material::Gold, work.product_kg)
                            .expect("gold carries no carbon or water");
                        work.product_kg
                    }
                    Err(_) => 0.0,
                };
                // What the day gave is theirs to remember, and colours how
                // they feel about panning (R14).
                self.will_of(&id).remember(site_id, gave);
                let outcome = if gave > 0.0 { WORK_DONE } else { -WORK_DONE };
                self.came_of(&id, super::choice::Work::Pan, outcome);
            }
        }
        Ok(())
    }

    /// Everyone whose choice is to build, outdoors at the estate, frames the
    /// firewood shed beside the house (D9, R5). Its size is the largest
    /// detached building New Zealand lets go up without a consent; its
    /// timber is the structural timber New Zealand's new houses take per
    /// m² of floor, in the store's air-dry wood, and leaves the store when
    /// work begins: without that much seasoned wood nobody can start. The
    /// labour is the packs' timber-frame hours for the floor, with the
    /// estate's circular saw, which only cuts while it has power; each
    /// builder's second counts once, at the carpentry MET.
    fn build(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let saw = self
            .energy
            .loads
            .iter()
            .find(|l| l.name == BUILDING_SAW)
            .map(|l| l.item_id);
        if self.firewood_shed.is_some_and(|b| b.is_finished()) {
            if let Some(saw) = saw {
                self.energy.set_in_use(saw, false);
            }
            return self.split_firewood(dt_s);
        }
        let Some(saw) = saw else {
            return Ok(());
        };
        let builders = self.builders_at_home();
        self.energy.set_in_use(saw, !builders.is_empty());
        if builders.is_empty() {
            return Ok(());
        }
        if self.firewood_shed.is_none() {
            let missing =
                |key: &str| IslandLifeError::Labour(LabourError::MissingReference(key.to_string()));
            let library = self.labour.library();
            let point = |key: &str| {
                library
                    .item(crate::validation::ReferenceDomain::Labour, key)
                    .and_then(|i| i.central())
                    .ok_or_else(|| missing(key))
            };
            let floor_m2 = point("exempt_detached_building_floor_area")?;
            let timber_m3 = floor_m2 * point("structural_timber_per_floor_area")?;
            let density = library
                .item(
                    crate::validation::ReferenceDomain::Geology,
                    "material_density_intrinsic",
                )
                .and_then(|i| i.table())
                .and_then(|t| t.get("wood", "density_kg_m3"))
                .ok_or_else(|| missing("material_density_intrinsic/wood"))?;
            let wood_kg = timber_m3 * density;
            if self.materials.stock_kg(Material::Wood) < wood_kg {
                return Ok(());
            }
            let labour_s = self
                .labour
                .build_timber_frame(floor_m2, true)
                .map_err(IslandLifeError::Labour)?
                .duration_s;
            let mut built = None;
            self.audited(|life, _| {
                built = life.materials.build(Material::Wood, wood_kg).ok();
            })?;
            let Some(structure_id) = built else {
                return Ok(());
            };
            self.firewood_shed = Some(ShedBuild {
                structure_id,
                floor_m2,
                wood_kg,
                labour_s,
                worked_s: 0.0,
            });
        }
        if !self.energy.has_power(saw) {
            return Ok(());
        }
        let awake_met = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let met = self
            .labour
            .met("carpentry_general")
            .map_err(IslandLifeError::Labour)?;
        let now_s = self.sim_time_s as f64;
        let ids: Vec<String> = builders.iter().map(|(id, _)| id.clone()).collect();
        for (id, body) in builders {
            // The pack's hours are a practised carpenter's and splitter's (R11).
            let skill = self
                .skills
                .time_factor(&self.learning, &id, Task::Building, now_s);
            if let Some(shed) = self.firewood_shed.as_mut() {
                shed.worked_s += dt_s / skill;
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
                .record(&self.physique_models, &id, met, dt_s, 0.0);
            self.at_work(&id, Trade::Building, dt_s);
            self.came_of(&id, super::choice::Work::Build, WORK_DONE);
            if let Some(h) = self.humans.registry.get_human_mut(&id) {
                h.labour_met = Some(met);
            }
        }
        // A building finished is one of experience for each who built it.
        if self.firewood_shed.is_some_and(|b| b.is_finished()) {
            for id in ids {
                self.skills
                    .practise(&self.learning, &id, Task::Building, 1.0, now_s);
            }
        }
        Ok(())
    }

    /// The living founders whose choice is to build and who are outdoors at
    /// the estate, with their bodies for the labour's energy.
    fn builders_at_home(&self) -> Vec<(String, LabourBody)> {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        self.humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .filter(|h| !self.actions.has_active(h.agent_id()))
            .filter(|h| h.economy_action.kind == crate::humans::ActionKind::Build)
            .filter(|h| {
                matches!(
                    self.positions.0.get(h.agent_id()).map(|p| p.space),
                    Some(Space::Outdoors)
                ) && self.is_at_home(h.agent_id(), self.standing_cell(h.agent_id(), rows, cols))
            })
            .map(|h| (h.agent_id().to_string(), LabourBody::from_human(h)))
            .collect()
    }

    /// With the shed up, everyone whose choice is to build splits the
    /// store's air-dry wood into firewood by the house (D63), at the packs'
    /// labour hours per solid cubic metre (Höldrich et al. 2007, a small
    /// splitter's, which the axe nearly matches) and the Compendium's
    /// chopping and splitting MET. Only split wood feeds the cooking fire;
    /// splitting stops when all the store's wood is split.
    fn split_firewood(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let builders = self.builders_at_home();
        self.split_wood_by(builders, dt_s)
    }

    /// Wood in the store nobody has split yet (kg).
    pub(super) fn unsplit_wood_kg(&self) -> f64 {
        (self.founders_wood_kg() - self.split_wood_kg).max(0.0)
    }

    /// Hours to split a solid cubic metre of firewood, and its weight (kg).
    pub(super) fn splitting_h_per_m3_and_density(&self) -> Result<(f64, f64), IslandLifeError> {
        let missing =
            |key: &str| IslandLifeError::Labour(LabourError::MissingReference(key.to_string()));
        let library = self.labour.library();
        let h_per_m3 = library
            .item(
                crate::validation::ReferenceDomain::Labour,
                "firewood_splitting_labour_per_solid_volume",
            )
            .and_then(|i| i.central())
            .ok_or_else(|| missing("firewood_splitting_labour_per_solid_volume"))?;
        let density = library
            .item(
                crate::validation::ReferenceDomain::Geology,
                "material_density_intrinsic",
            )
            .and_then(|i| i.table())
            .and_then(|t| t.get("wood", "density_kg_m3"))
            .ok_or_else(|| missing("material_density_intrinsic/wood"))?;
        Ok((h_per_m3, density))
    }

    /// `builders` split the store's wood for `dt_s`.
    pub(super) fn split_wood_by(
        &mut self,
        builders: Vec<(String, LabourBody)>,
        dt_s: f64,
    ) -> Result<(), IslandLifeError> {
        let unsplit = self.unsplit_wood_kg();
        if unsplit <= 0.0 || builders.is_empty() {
            return Ok(());
        }
        let (h_per_m3, density) = self.splitting_h_per_m3_and_density()?;
        let kg_per_s = density / (h_per_m3 * 3600.0);
        let awake_met = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let met = self
            .labour
            .met("chopping_splitting_wood")
            .map_err(IslandLifeError::Labour)?;
        let mut left = unsplit;
        let now_s = self.sim_time_s as f64;
        for (id, body) in builders {
            if left <= 0.0 {
                break;
            }
            // A beginner splits slower than the packs' rate (R11).
            let factor = self
                .skills
                .time_factor(&self.learning, &id, Task::Splitting, now_s);
            let kg = (kg_per_s / factor * dt_s).min(left);
            left -= kg;
            self.split_wood_kg += kg;
            self.skills
                .practise(&self.learning, &id, Task::Splitting, kg / density, now_s);
            self.came_of(&id, super::choice::Work::Split, WORK_DONE);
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
                .record(&self.physique_models, &id, met, dt_s, 0.0);
            self.at_work(&id, Trade::Forestry, dt_s);
            if let Some(h) = self.humans.registry.get_human_mut(&id) {
                h.labour_met = Some(met);
            }
        }
        Ok(())
    }

    /// The placer gold site nearest `at` (domain metres) that still holds
    /// gravel, and where it is.
    /// The placer `id` chooses to work, from what each has given them and
    /// how far it is (R14), with their own keyed noise.
    fn chosen_placer(&mut self, id: &str, at: (f64, f64)) -> Option<(u32, (f64, f64))> {
        let sites: Vec<(u32, (f64, f64))> = self
            .resources
            .as_ref()?
            .sites()
            .iter()
            .filter(|s| s.kind == super::resources::SiteKind::PlacerGold && !s.is_exhausted())
            .map(|s| {
                let c = self
                    .domain
                    .cell_center_m(DomainLevel::Medium, s.cell.0, s.cell.1);
                (s.id, c)
            })
            .collect();
        let far = sites
            .iter()
            .map(|(_, c)| (c.0 - at.0).hypot(c.1 - at.1))
            .fold(0.0_f64, f64::max)
            .max(f64::MIN_POSITIVE);
        let options: Vec<(u32, f64)> = sites
            .iter()
            .map(|(sid, c)| (*sid, (c.0 - at.0).hypot(c.1 - at.1) / far))
            .collect();
        let seed = self.scenario.seed;
        let noise: Vec<f64> = options
            .iter()
            .map(|(sid, _)| {
                super::choice::draw(&seed, &format!("place:{id}:{}:{sid}", self.sim_time_s))
            })
            .collect();
        let chosen = self.will_of(id).choose_place(&options, &noise)?;
        sites.into_iter().find(|(sid, _)| *sid == chosen)
    }

    fn install_household_water(&mut self) -> Result<(), IslandLifeError> {
        let Some(house) = self
            .placed
            .layout
            .buildings
            .iter()
            .find(|b| b.kind == crate::organisms::property::PropertyBuildingKind::House)
        else {
            return Ok(());
        };
        let roof_m2 =
            (house.rect_m.x1 - house.rect_m.x0).abs() * (house.rect_m.y1 - house.rect_m.y0).abs();
        let spec = HouseholdWaterSpec::from_reference(self.labour.library())
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?;
        let (row, col) = self.placed.location;
        let year = super::ecology::cell_year(&self.domain, &self.physical, row, col);
        let bins = year.precipitation_mm_day.len() as f64;
        let days_per_bin = self.canon.orbital_period_s / bins / 86_400.0;
        let needed = storage_needed_kg(
            &spec,
            roof_m2,
            self.people_at_home().max(1),
            &year.precipitation_mm_day,
            days_per_bin,
        );
        let mut tank = HouseholdWater::new(spec, roof_m2, installed_capacity_kg(&spec, needed));
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        let capacity = tank.capacity_kg;
        let mut filled = 0.0;
        self.audited(|life, ledger| {
            filled = life.materials.capture_roof_water(
                capacity,
                &mut life.physical.hydrology,
                (row, col),
                area,
                ledger,
            );
        })?;
        tank.stored_kg = filled;
        self.household_water = Some(tank);
        Ok(())
    }

    /// Lay the soil down under every land cell at RothC's steady state for
    /// its production (`super::soil`, D43). Its temperature modifier is the
    /// cell's year-average of RothC's monthly factor over the climatology.
    /// An hour of the estate's air on every log (D40): the air temperature
    /// now (the day's mean and the hour's departure from it) and its
    /// humidity at the estate's coarse cell `(cr, cc)`.
    fn dry_logs(&mut self, cr: usize, cc: usize) -> Result<(), IslandLifeError> {
        if self.materials.logs().next().is_none() {
            return Ok(());
        }
        let drying = super::drying::WoodDrying::from_reference(self.labour.library())
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?;
        let t_k = self.physical.climate.surface_temperature.get(cr, cc)
            + self.physical.diurnal_offset_k.get(cr, cc);
        let rh = super::weather::relative_humidity_at(
            &self.canon,
            &self.physical.weather,
            self.physical.vapour_remaining.as_ref(),
            t_k,
            cr,
            cc,
        );
        let dt_s = self.scenario.cadences.weather_ocean_seconds as f64;
        self.audited(|life, ledger| {
            life.materials
                .dry_logs(&drying, t_k - 273.15, rh, dt_s, ledger);
            life.materials.season_stored_logs(ledger);
        })
    }

    fn install_edible(&mut self) -> Result<(), IslandLifeError> {
        let shares = super::edible::ReproductiveShares::from_reference(self.labour.library())
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))?;
        self.ecology.install_edible(&shares);
        Ok(())
    }

    fn install_soil(&mut self) -> Result<(), IslandLifeError> {
        let (params, factor) = soil_for(&self.domain, &self.physical, &self.ecology, &self.labour)?;
        self.ecology.install_soil(params, factor);
        Ok(())
    }

    /// One step of the house's water: rain off the roof into the tank (what
    /// does not fit overflows and stays on the ground), and the household's
    /// washing, flushing and cooking out of it into the ground, as from a
    /// septic tank. Drinking is in [`Self::meals`].
    fn household_water_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        if self.household_water.is_none() {
            return Ok(());
        }
        let (row, col) = self.placed.location;
        let rain_mm_day = super::levels::sample_coarse_at_medium(
            |r, c| *self.physical.weather.precipitation.get(r, c),
            &self.domain,
            row,
            col,
        );
        let people = self.people_at_home();
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        self.audited(|life, ledger| {
            let Some(tank) = life.household_water.as_mut() else {
                return;
            };
            let delivered = tank.roof_delivers_kg(rain_mm_day, dt_s);
            let caught = life.materials.capture_roof_water(
                delivered.min(tank.room_kg()),
                &mut life.physical.hydrology,
                (row, col),
                area,
                ledger,
            );
            tank.fill(caught, delivered);
            let (want, rationed) = tank.household_use_kg(people, dt_s);
            if rationed && people > 0 {
                tank.rationed_s += dt_s;
            }
            let used = tank.draw(want);
            if used > 0.0 {
                // The tank's water is in the stock, so this cannot fall short.
                let _ = life.materials.discharge_water(
                    used,
                    &mut life.physical.hydrology,
                    (row, col),
                    area,
                    ledger,
                );
            }
        })
    }

    /// The medium-grid cell a person stands on; the food cell for anyone
    /// the registry does not know.
    pub(super) fn standing_cell(&self, id: &str, rows: usize, cols: usize) -> (usize, usize) {
        self.humans
            .registry
            .get_human(id)
            .map_or(self.food_cell, |h| {
                (
                    h.position.row.clamp(0, rows as i32 - 1) as usize,
                    h.position.col.clamp(0, cols as i32 - 1) as usize,
                )
            })
    }

    fn six_hourly(&mut self) -> Result<(), IslandLifeError> {
        let dt_ecology = self.scenario.cadences.hydrology_ecology_resource_seconds;
        let cell_area = self.domain.cell_area_m2(DomainLevel::Medium);
        self.ecology.step_with_grazers_and_nutrients(
            dt_ecology as f64,
            cell_area,
            self.soil_nutrients.as_ref(),
        );
        self.wildfire_step(dt_ecology as f64)?;
        self.vegetation.step(&self.ecology, dt_ecology);
        self.regenerate_coastal_fishery(dt_ecology as f64)?;
        Ok(())
    }

    /// A person who died this step: the body's carbon goes to detritus and its
    /// water to the soil (through the audit, so the books must close), and
    /// the person no longer stands anywhere in the estate. Without this a dead
    /// person's carbon would sit in the ledger as human carbon forever.
    fn bury_the_dead(&mut self) -> Result<(), IslandLifeError> {
        let dead: Vec<String> = self
            .humans
            .registry
            .iter()
            .filter(|h| {
                matches!(h.profile.status, mk_core::human::HumanStatus::Dead)
                    && self.materials.is_registered(h.agent_id())
            })
            .map(|h| h.agent_id().to_string())
            .collect();
        if dead.is_empty() {
            return Ok(());
        }
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        self.audited(|life, ledger| {
            for id in &dead {
                let lies = life.standing_cell(id, rows, cols);
                let _ =
                    life.materials
                        .on_death(id, &mut life.physical.hydrology, lies, area, ledger);
            }
        })?;
        for id in &dead {
            self.positions.0.remove(id);
            self.embodiments.mark_deceased(id, self.tick);
            self.actions.cancel_for(id);
            self.society
                .freeze_estate_on_death(id, self.tick, self.money.as_ref());
            // A business cannot wait for an owner who will never come back.
            if self.money.as_ref().is_some_and(|m| m.owns_a_share(id)) {
                self.settle_deceased_estate(id)
                    .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
            }
        }
        Ok(())
    }

    /// A child born during the step joins the household books: its body
    /// enters the materials ledger with carbon taken from its mother, and it
    /// starts where she stands. Without this a newborn never eats, drinks or
    /// respires in the ledger.
    fn adopt_newborns(&mut self) {
        let newcomers: Vec<(String, f64, Option<String>)> = self
            .humans
            .registry
            .iter()
            .filter(|h| {
                matches!(h.profile.status, mk_core::human::HumanStatus::Alive)
                    && !self.materials.is_registered(h.agent_id())
            })
            .map(|h| {
                let mother = mother_of(h);
                (h.agent_id().to_string(), h.body.weight_kg, mother)
            })
            .collect();
        for (id, weight_kg, mother) in newcomers {
            self.materials
                .register_birth(&id, weight_kg, mother.as_deref());
            if let Some(at) = mother
                .as_ref()
                .and_then(|m| self.positions.0.get(m))
                .copied()
            {
                self.positions.0.insert(id, at);
            }
        }
    }

    /// Everyone alive who has no genome yet is given one, from their
    /// parents' when both are known, and an untrained body of their present
    /// mass. Parents (older people) are admitted before their children,
    /// with agent id breaking age ties for deterministic replay.
    fn admit_physiques(&mut self) {
        if self.physiques.genomes.is_empty() {
            self.physiques.day = self.sim_time_s / 86_400;
        }
        // Saved before the island carried the genes of hair and eyes.
        let uncoloured: Vec<String> = self
            .humans
            .registry
            .iter()
            .filter(|h| {
                matches!(h.profile.status, mk_core::human::HumanStatus::Alive)
                    && self.physiques.genomes.contains_key(h.agent_id())
                    && self.physiques.lacks_colour(h.agent_id())
            })
            .map(|h| h.agent_id().to_string())
            .collect();
        self.colour(uncoloured, false);
        type Newcomer = (String, bool, f64, f64, Option<(String, String)>);
        let mut newcomers: Vec<Newcomer> = self
            .humans
            .registry
            .iter()
            .filter(|h| {
                matches!(h.profile.status, mk_core::human::HumanStatus::Alive)
                    && !self.physiques.genomes.contains_key(h.agent_id())
            })
            .map(|h| {
                let male = matches!(h.biological_sex(), mk_core::human::BiologicalSex::Male);
                let parents = mother_of(h).zip(father_of(h));
                let age = h.development.age_years;
                (
                    h.agent_id().to_string(),
                    male,
                    age,
                    self.body_mass_kg(h),
                    parents,
                )
            })
            .collect();
        newcomers.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        for (id, male, age_years, mass_kg, parents) in newcomers {
            // Born here, or come with their family to found the town. Anyone
            // else was given looks by whoever made them, and keeps them.
            let birth = self.humans.registry.get_human(&id).and_then(birth_id_of);
            let newborn = birth.is_some_and(|birth| {
                (age_years < 1.0 && birth.starts_with("birth_"))
                    || (self.sim_time_s == 0 && birth.starts_with("arrived_"))
            });
            let parents = parents.as_ref().map(|(m, f)| (m.as_str(), f.as_str()));
            self.physiques.admit(
                &self.physique_models,
                &self.scenario.seed,
                &id,
                male,
                age_years,
                mass_kg,
                parents,
            );
            self.colour(vec![id], newborn);
        }
    }

    /// Give each of `ids` the genes of their hair and eyes, parents before
    /// their children; the `newborn` take their colours from them.
    fn colour(&mut self, ids: Vec<String>, newborn: bool) {
        let registry = &self.humans.registry;
        let eyes_of = |id: &str| {
            registry
                .get_human(id)
                .map_or_else(String::new, |h| h.body.eye_color.clone())
        };
        type Uncoloured = (
            f64,
            String,
            super::looks::Colours,
            Option<[(String, String); 2]>,
        );
        let mut people: Vec<Uncoloured> = ids
            .iter()
            .filter_map(|id| registry.get_human(id))
            .map(|h| {
                let parents = mother_of(h).zip(father_of(h)).map(|(m, f)| {
                    let eyes = [eyes_of(&m), eyes_of(&f)];
                    let [of_m, of_f] = eyes;
                    [(m, of_m), (f, of_f)]
                });
                let looks = super::looks::Colours {
                    hair: h.body.hair_color.clone(),
                    eyes: h.body.eye_color.clone(),
                };
                (
                    h.development.age_years,
                    h.agent_id().to_string(),
                    looks,
                    parents,
                )
            })
            .collect();
        people.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (_, id, looks, parents) in people {
            let shown = self.physiques.colour(
                &self.physique_models,
                &self.scenario.seed,
                &id,
                &looks,
                parents
                    .as_ref()
                    .map(|[m, f]| [(m.0.as_str(), m.1.as_str()), (f.0.as_str(), f.1.as_str())]),
                newborn,
            );
            let (Some(shown), Some(human)) = (shown, self.humans.registry.get_human_mut(&id))
            else {
                continue;
            };
            if let Some(schema) = human.profile.canonical_schema.as_mut() {
                schema.body.appearance.hair_color = shown.hair.clone();
                schema.body.appearance.eye_color = shown.eyes.clone();
            }
            human.body.hair_color = shown.hair;
            human.body.eye_color = shown.eyes;
        }
    }

    /// A person's body mass (kg): the ledger's body carbon over the body's
    /// carbon fraction, or the runtime's weight before the ledger holds them.
    fn body_mass_kg(&self, human: &crate::humans::HumanBeing) -> f64 {
        self.materials
            .body_carbon_kg(human.agent_id())
            .map(|c| c / super::materials::BODY_CARBON_PER_KG)
            .unwrap_or(human.body.weight_kg)
    }

    /// Close each local day that has ended: everyone's recorded work trains
    /// their body, or its absence detrains it.
    fn close_physique_days(&mut self) {
        let day = self.sim_time_s / 86_400;
        if day <= self.physiques.day {
            return;
        }
        let kgc_per_kcal = super::materials::respired_carbon_kg_per_kcal();
        let bodies: Vec<(String, super::fitness::BodyNow)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .map(|h| {
                let id = h.agent_id().to_string();
                let owed_kgc = self.respired_since_meal.get(&id).copied().unwrap_or(0.0);
                let body = super::fitness::BodyNow {
                    female: !matches!(h.biological_sex(), mk_core::human::BiologicalSex::Male),
                    age_years: h.development.age_years,
                    mass_kg: self.body_mass_kg(h),
                    energy_owed_kcal: owed_kgc / kgc_per_kcal,
                };
                (id, body)
            })
            .collect();
        self.physiques
            .close_days(&self.physique_models, day, &bodies);
    }

    /// What walking costs (MET) each mother of a child too small to walk,
    /// who is in her arms wherever she goes (`keep_children_with_mothers`).
    fn carrying_children(&self) -> Result<BTreeMap<String, f64>, IslandLifeError> {
        use crate::humans::milestones::Moving;
        let alive = |h: &crate::humans::HumanBeing| {
            matches!(h.profile.status, mk_core::human::HumanStatus::Alive)
        };
        let mut arms_kg: BTreeMap<String, f64> = BTreeMap::new();
        for child in self.humans.registry.iter() {
            if child.development.age_years < DEPENDENT_AGE_YEARS
                && alive(child)
                && Moving::of(child) < Moving::Walks
            {
                if let Some(mother) = mother_of(child) {
                    *arms_kg.entry(mother).or_default() += child.body.weight_kg;
                }
            }
        }
        arms_kg
            .into_iter()
            .filter_map(|(id, kg)| {
                let mother = self.humans.registry.get_human(&id).filter(|h| alive(h))?;
                let body = LabourBody::from_human(mother);
                Some((id, kg, body))
            })
            .map(|(id, kg, body)| {
                let met = self
                    .labour
                    .loaded_walking_met(&body, kg, WALKING_MET)
                    .map_err(IslandLifeError::Labour)?;
                Ok((id, met))
            })
            .collect()
    }

    /// Children under `DEPENDENT_AGE_YEARS` go where their mother goes: they
    /// are carried, then toddle behind her, instead of wandering off alone.
    /// A child whose mother is dead or absent keeps its own movement.
    pub(super) fn keep_children_with_mothers(&mut self) {
        let following: Vec<(
            String,
            crate::humans::GridPosition,
            Option<super::humans::EstatePosition>,
        )> = self
            .humans
            .registry
            .iter()
            .filter(|h| h.development.age_years < DEPENDENT_AGE_YEARS)
            .filter_map(|h| {
                let mother = self.humans.registry.get_human(&mother_of(h)?)?;
                matches!(mother.profile.status, mk_core::human::HumanStatus::Alive).then(|| {
                    (
                        h.agent_id().to_string(),
                        mother.position,
                        self.positions.0.get(mother.agent_id()).copied(),
                    )
                })
            })
            .collect();
        for (id, grid, estate) in following {
            if let Some(child) = self.humans.registry.get_human_mut(&id) {
                child.set_runtime_position(grid);
            }
            match estate {
                Some(at) => {
                    self.positions.0.insert(id, at);
                }
                None => {
                    self.positions.0.remove(&id);
                }
            }
        }
    }

    /// Deterministic parental caregiving for minors placed with consenting
    /// guardians: keeps dependents co-located with a living guardian, who
    /// feeds them as any parent does (`regional::feeding`). No-op when `self.embodiments.is_empty()`.
    fn apply_guardian_caregiving(&mut self) {
        if self.embodiments.is_empty() {
            return;
        }
        let mut updates: Vec<(
            String,
            crate::humans::GridPosition,
            Option<super::humans::EstatePosition>,
        )> = Vec::new();
        for binding in self.embodiments.by_account.values() {
            if binding.guardian_parent_ids.is_empty() {
                continue;
            }
            let Some(child) = self.humans.registry.get_human(&binding.inhabitant_id) else {
                continue;
            };
            if !matches!(child.profile.status, mk_core::human::HumanStatus::Alive)
                || child.development.age_years >= super::embodiment::MINIMUM_ADULT_CONSENT_AGE_YEARS
            {
                continue;
            }
            let Some(guardian) = binding
                .guardian_parent_ids
                .iter()
                .filter_map(|pid| self.humans.registry.get_human(pid))
                .find(|p| matches!(p.profile.status, mk_core::human::HumanStatus::Alive))
            else {
                continue;
            };
            let follow = child.development.age_years < DEPENDENT_AGE_YEARS;
            let guardian_estate = self.positions.0.get(guardian.agent_id()).copied();
            if follow {
                updates.push((
                    binding.inhabitant_id.clone(),
                    guardian.position,
                    guardian_estate,
                ));
            }
        }
        for (child_id, guardian_grid, guardian_estate) in updates {
            if let Some(child) = self.humans.registry.get_human_mut(&child_id) {
                child.set_runtime_position(guardian_grid);
            }
            match guardian_estate {
                Some(at) => {
                    self.positions.0.insert(child_id, at);
                }
                None => {
                    self.positions.0.remove(&child_id);
                }
            }
        }
    }

    /// Who is asleep, resting, sheltering or at the table.
    fn settled(&self) -> BTreeSet<String> {
        use crate::humans::ActionKind::{Rest, SeekShelter};
        self.humans
            .registry
            .iter()
            .filter(|h| {
                h.circadian.asleep
                    || matches!(h.economy_action.kind, Rest | SeekShelter)
                    || self.at_table.contains(h.agent_id())
            })
            .map(|h| h.agent_id().to_string())
            .collect()
    }

    /// Advance by `seconds` of simulated time in human substeps; a
    /// remainder shorter than a substep is carried to the next call.
    pub fn advance(&mut self, seconds: u64) -> Result<(), IslandLifeError> {
        let steps = self.scheduler.take_substeps(seconds);
        let human_s = self.scenario.cadences.human_seconds;
        for _ in 0..steps {
            self.sim_time_s += human_s;
            self.tick += 1;
            let started = std::time::Instant::now();
            self.settle_who_is_at_sea();
            let at_tasks;
            {
                let energy = self.energy.clone();
                at_tasks = self.at_tasks();
                let jobs = self.open_jobs();
                let at_a_meal: BTreeSet<String> = self
                    .foraging
                    .iter()
                    .filter(|(_, trip)| trip.eating)
                    .map(|(id, _)| id)
                    .chain(&self.at_table)
                    .cloned()
                    .collect();
                let provided = self.provided_for();
                let housed = self.housed_in_town();
                let settled = self.settled();
                let hungry_friends = self.hungry_friends();
                self.tell_the_household_where_home_is();
                let powered = self.town_homes_with_power();
                let warm = self.those_whose_home(|h| h.fire.heating);
                let fireside_c = self.burner_spec()?.room_c;
                let laden = self.carrying_children()?;
                let work_pull = self.work_pulls();
                let roofs = self.built_roofs();
                let ctx = RegionalHumanContext {
                    laden: &laden,
                    work_pull: &work_pull,
                    roofs: &roofs,
                    canon: &self.canon,
                    wildfires: &self.wildfires,
                    heating: super::humans::Heating {
                        lounge_c: self
                            .wood_burner
                            .as_ref()
                            .filter(|b| b.heating)
                            .map(|b| b.spec.room_c),
                        town: Some((fireside_c, &warm)),
                        town_lit: Some(&powered),
                    },
                    jobs: &jobs,
                    town_homes: Some(&housed),
                    settled: &settled,
                    counted_food: Some(super::humans::CountedFood {
                        pantry: (self.pantry_kg() > 0.0).then_some(self.placed.location),
                        provided: &provided,
                        townsfolk: &self.townsfolk,
                        at_a_meal: &at_a_meal,
                        hungry_friends: &hungry_friends,
                    }),
                    computer_bridge: self.computer_bridge.as_ref().map(|h| h.as_bridge()),
                    property: &self.placed.property,
                    layout: &self.placed.layout,
                    physical: &self.physical,
                    ecology: &self.ecology,
                    energy: &energy,
                    domain: &self.domain,
                    solar_kw: 0.0,
                };
                let embodiments = &self.embodiments;
                let actions = &self.actions;
                super::humans::step_regional_humans_with_decisions(
                    &mut self.humans,
                    &mut self.positions,
                    &mut self.economy,
                    &ctx,
                    &self.topology,
                    self.tick,
                    human_s,
                    &self.rng,
                    |human, obs, tick| {
                        actions
                            .decision_override(human)
                            .or_else(|| embodiments.decision_for(human, obs, tick))
                    },
                );
            }
            if !self.embodiments.is_empty() {
                let alive_bound_ids: std::collections::BTreeSet<String> = self
                    .humans
                    .registry
                    .iter()
                    .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
                    .map(|h| h.agent_id().to_string())
                    .collect();
                self.embodiments
                    .consume_executed_intentions(self.tick, &alive_bound_ids);
            }
            self.stay_with_tasks(at_tasks);
            self.hold_to_the_water();
            let humans_done = std::time::Instant::now();
            self.timings.humans += humans_done - started;
            self.bury_the_dead()?;
            self.keep_children_with_mothers();
            self.apply_guardian_caregiving();
            self.adopt_newborns();
            self.admit_physiques();
            self.timings.households += humans_done.elapsed();
            // Taken out and put back so the registry can be read while the
            // tally is written, without rebuilding a body and cloning an
            // agent id per human per substep just to look at one bool.
            let mut spent = std::mem::take(&mut self.sleep_seconds);
            // Taken out for the same reason, and only when records are being
            // kept: an island with no store walks this loop exactly as it
            // did before.
            let mut store = self.human_store.take();
            let mut died: Vec<String> = Vec::new();
            // Accumulators belonging to people who are no longer alive. Both
            // are hashed, and `hourly()` only clears the living, so without
            // this a dead founder's last unspent hour and unpaid meal would
            // sit in the digest for the rest of the run and the maps would
            // grow with every death the island ever has.
            let mut forget: Vec<String> = Vec::new();
            for human in self.humans.registry.iter() {
                let alive = matches!(human.profile.status, mk_core::human::HumanStatus::Alive);
                if let Some(store) = store.as_mut() {
                    store.note_status(human.agent_id(), alive, &mut died);
                }
                if !alive {
                    if spent.remove(human.agent_id()).is_some()
                        || self.respired_since_meal.contains_key(human.agent_id())
                        || self.lost_since_drink.contains_key(human.agent_id())
                        || self.felling.contains_key(human.agent_id())
                        || self.hauling.contains_key(human.agent_id())
                        || self.labour_kcal.contains_key(human.agent_id())
                        || self.skills.0.contains_key(human.agent_id())
                        || self.wills.0.contains_key(human.agent_id())
                        || self.physiques.fitness.contains_key(human.agent_id())
                        || self.actions.has_active(human.agent_id())
                    {
                        forget.push(human.agent_id().to_string());
                    }
                    continue;
                }
                let entry = match spent.get_mut(human.agent_id()) {
                    Some(entry) => entry,
                    None => spent
                        .entry(human.agent_id().to_string())
                        .or_insert((0.0, 0.0)),
                };
                if human.circadian.asleep {
                    entry.0 += human_s as f64;
                } else {
                    entry.1 += human_s as f64;
                }
            }
            self.sleep_seconds = spent;
            self.human_store = store;
            self.sweat_and_shiver(human_s as f64)?;
            self.the_attacked_shout();
            for id in forget {
                // The dead respire nothing and are owed no meal. Dropping
                // these moves no carbon: the ledger sent their body's carbon
                // to detritus when they died, and these only ever recorded
                // what the next hour and the next meal would have cost.
                self.respired_since_meal.remove(&id);
                self.lost_since_drink.remove(&id);
                self.felling.remove(&id);
                self.mining.remove(&id);
                self.drop_haul(&id);
                self.water_trips.remove(&id);
                self.foraging.remove(&id);
                self.labour_kcal.remove(&id);
                self.skills.0.remove(&id);
                self.known_places.0.remove(&id);
                self.physiques.forget(&id);
                self.wills.0.remove(&id);
                self.actions.cancel_for(&id);
            }
            self.work(human_s as f64)?;
            self.mine(human_s as f64)?;
            self.build(human_s as f64)?;
            self.sea_step(human_s as f64)?;
            self.step_timed_actions(human_s as f64)?;
            self.household_water_step(human_s as f64)?;
            self.town_water_step(human_s as f64)?;
            self.wood_burner_step(human_s as f64)?;
            self.close_physique_days();
            self.industry_step(human_s as f64)?;
            self.town_work(human_s as f64)?;
            self.up_and_about(human_s as f64);
            self.accidents_step()?;
            self.garden_step(human_s)?;
            let day = |at_s: u64| at_s / 86_400;
            if day(self.sim_time_s) > day(self.sim_time_s.saturating_sub(human_s)) {
                self.power_grows_with_the_town()?;
            }
            self.house_gets_dirty(human_s)?;
            self.work_falls_due(human_s as f64);
            self.economy_step()?;
            self.everyone_looks_around();
            self.flee_the_fires()?;
            self.talkers_grow_closer_and_tell(human_s as f64);
            self.share_food()?;
            self.meals(human_s as f64)?;
            self.water_trips_step(human_s as f64)?;
            // After the water: a trip that ends at a source moves its
            // walker, and a meal is picked around where they end up.
            self.foraging_step(human_s as f64)?;
            self.drink_with_meals(human_s as f64)?;
            // A mother who has just walked somewhere to eat took them along.
            self.keep_children_with_mothers();
            // A death is written at once: every other record can lag a
            // cadence and catch up, but a dead person's folder never will.
            for id in died {
                self.sync_one_human(&id);
            }
            let due = self.scheduler.due(self.sim_time_s);
            if due.weather_ocean {
                let t = std::time::Instant::now();
                self.hourly()?;
                self.timings.physics_hourly += t.elapsed();
            }
            if due.hydrology_ecology_resource {
                let t = std::time::Instant::now();
                self.six_hourly()?;
                self.timings.ecology_six_hourly += t.elapsed();
            }
            if due.human_store {
                let t = std::time::Instant::now();
                self.sync_humans();
                self.timings.human_store += t.elapsed();
            }
            self.timings.substeps += 1;
            self.scheduler.record(due);
        }
        Ok(())
    }

    /// Whether a founder is inside the estate layout (has a metric position
    /// in a space or outdoors in the patch).
    pub fn in_estate(&self, agent_id: &str) -> bool {
        self.positions
            .0
            .get(agent_id)
            .is_some_and(|p| match p.space {
                Space::Inside(_) | Space::Outdoors => self.placed.layout.patch.width_m > 0.0,
            })
    }

    /// A canonical digest of the whole state: serialize to `serde_json::Value`
    /// (whose maps are sorted, so `HashMap`-backed upstream state hashes the
    /// same in every process) and hash the bytes.
    pub fn state_digest(&self) -> [u8; 32] {
        let mut h = blake3::Hasher::new();
        h.update(&self.physical.state_hash());
        let mut feed = |xs: &[f64]| super::par::hash_f64s(&mut h, xs);
        feed(self.ecology.biomass_kgc_m2.data());
        feed(self.ecology.npp_kgc_m2_yr.data());
        feed(self.ecology.herbivore_kgc_m2.data());
        if let Some(soil) = &self.ecology.soil {
            for pools in &soil.pools {
                feed(pools);
            }
        }
        feed(
            &self
                .vegetation
                .trees
                .iter()
                .flat_map(|t| {
                    [
                        t.position_m.0,
                        t.position_m.1,
                        t.biomass_kgc,
                        t.stem_diameter_m,
                        t.height_m,
                    ]
                })
                .collect::<Vec<_>>(),
        );
        feed(
            &self
                .vegetation
                .stands
                .data()
                .iter()
                .map(|s| s.biomass_kgc)
                .collect::<Vec<_>>(),
        );
        let canonical = |v: &dyn erased::Json| v.value().to_string();
        // A few people at a time, so a large population's digest never holds
        // the whole system as one `serde_json::Value`.
        self.humans.canonical_chunks(|bytes| {
            h.update(bytes);
        });
        h.update(canonical(&self.positions).as_bytes());
        h.update(canonical(&self.energy).as_bytes());
        h.update(canonical(&self.economy).as_bytes());
        h.update(format!("{:?}", self.materials).as_bytes());
        h.update(canonical(&self.scheduler).as_bytes());
        // Both of these decide what happens next — the size of the next meal
        // and the cost of the next hour — so a digest without them would call
        // two states identical and then watch them diverge.
        h.update(canonical(&self.respired_since_meal).as_bytes());
        h.update(canonical(&self.lost_since_drink).as_bytes());
        h.update(canonical(&self.felling).as_bytes());
        h.update(canonical(&self.resources).as_bytes());
        h.update(canonical(&self.mining).as_bytes());
        h.update(canonical(&self.firewood_shed).as_bytes());
        h.update(canonical(&self.split_wood_kg).as_bytes());
        h.update(canonical(&self.hauling).as_bytes());
        h.update(canonical(&self.labour_kcal).as_bytes());
        h.update(canonical(&self.skills).as_bytes());
        h.update(canonical(&self.physiques).as_bytes());
        h.update(canonical(&self.wills).as_bytes());
        h.update(canonical(&self.water_drunk_kg).as_bytes());
        h.update(canonical(&self.household_water).as_bytes());
        h.update(canonical(&self.wood_burner).as_bytes());
        h.update(canonical(&self.water_trips).as_bytes());
        h.update(canonical(&self.foraging).as_bytes());
        h.update(canonical(&self.at_table).as_bytes());
        // Absent from older islands, whose digests must not change.
        if !self.builders.is_empty() {
            h.update(canonical(&self.builders).as_bytes());
        }
        if !self.apprentices.is_empty() {
            h.update(canonical(&self.apprentices).as_bytes());
        }
        if !self.accidents.is_empty() {
            h.update(canonical(&self.accidents).as_bytes());
        }
        if !self.wildfires.is_none() {
            h.update(canonical(&self.wildfires).as_bytes());
        }
        if !self.illness.is_none() {
            h.update(canonical(&self.illness).as_bytes());
        }
        if !self.milk_from_s.is_empty() {
            h.update(canonical(&self.milk_from_s).as_bytes());
        }
        h.update(canonical(&self.known_places).as_bytes());
        h.update(canonical(&self.industry).as_bytes());
        h.update(canonical(&self.money).as_bytes());
        h.update(canonical(&self.town_cell).as_bytes());
        h.update(canonical(&self.townsfolk).as_bytes());
        if let Some(stall) = &self.stall {
            h.update(canonical(stall).as_bytes());
        }
        if let Some(housing) = &self.housing {
            h.update(canonical(housing).as_bytes());
        }
        if let Some(food_timber) = &self.food_timber {
            h.update(canonical(food_timber).as_bytes());
        }
        if !self.inventories.is_empty() {
            h.update(canonical(&self.inventories).as_bytes());
        }
        if let Some(hot_water) = &self.hot_water {
            h.update(canonical(hot_water).as_bytes());
        }
        if let Some(soil_nutrients) = &self.soil_nutrients {
            h.update(canonical(soil_nutrients).as_bytes());
        }
        if !self.staff_cottages.is_empty() {
            h.update(canonical(&self.staff_cottages).as_bytes());
        }
        if !self.hydro_plant_states.is_empty() {
            h.update(canonical(&self.hydro_plant_states).as_bytes());
        }
        if let Some(diurnal_wind) = &self.diurnal_wind {
            h.update(canonical(diurnal_wind).as_bytes());
        }
        if !self.embodiments.is_empty() {
            h.update(canonical(&self.embodiments).as_bytes());
        }
        if !self.actions.is_empty() {
            h.update(canonical(&self.actions).as_bytes());
        }
        if !self.society.is_empty() {
            h.update(canonical(&self.society).as_bytes());
        }
        if !self.social_lifecycle.is_empty() {
            h.update(canonical(&self.social_lifecycle).as_bytes());
        }
        h.update(canonical(&self.sleep_seconds).as_bytes());
        h.update(&self.sim_time_s.to_le_bytes());
        // Deliberately absent, and each for a reason that must stay true:
        // the placed estate is only ever read after bootstrap, the food and
        // water cells are chosen once, `RngRegistry` carries nothing but its
        // seed, and the audit and shortfall counts record what happened
        // rather than deciding what happens next. Anything here that starts
        // changing during a run belongs in the digest, and
        // `the_digest_notices_state_that_only_matters_later` is where that
        // gets caught.
        *h.finalize().as_bytes()
    }
}

mod erased {
    pub trait Json {
        fn value(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Json for T {
        fn value(&self) -> serde_json::Value {
            serde_json::to_value(self).expect("state serialises")
        }
    }
}

/// Connect the estate's micro-hydro plant, if its placement found one, by
/// an overhead line from the powerhouse cell's centre to the estate block's
/// centre (the shared corner of its four cells).
fn attach_estate_hydro(energy: &mut EstateEnergy, placed: &PlacedEstate, domain: &IslandDomain) {
    let Some(hydro) = &placed.hydro else {
        return;
    };
    let medium = DomainLevel::Medium;
    let size = domain.cell_size_m(medium);
    let (row, col) = placed.location;
    let (bx, by) = ((col + 1) as f64 * size, (row + 1) as f64 * size);
    let (px, py) = domain.cell_center_m(
        medium,
        hydro.estate.powerhouse_cell.0,
        hydro.estate.powerhouse_cell.1,
    );
    energy.attach_hydro(hydro.estate.clone(), (px - bx).hypot(py - by) / 1_000.0);
}

/// An action someone chooses when they mean to get something done, rather
/// than to meet a need of the body or of company.
pub(super) fn is_working(kind: crate::humans::ActionKind) -> bool {
    matches!(
        kind,
        crate::humans::ActionKind::Gather
            | crate::humans::ActionKind::Mine
            | crate::humans::ActionKind::Build
            | crate::humans::ActionKind::Craft
            | crate::humans::ActionKind::Transfer
            | crate::humans::ActionKind::Code
            | crate::humans::ActionKind::Work
    )
}

/// An action that answers a need of the body.
pub(super) fn answers_the_body(kind: crate::humans::ActionKind) -> bool {
    matches!(
        kind,
        crate::humans::ActionKind::Rest
            | crate::humans::ActionKind::SeekWater
            | crate::humans::ActionKind::SeekFood
            | crate::humans::ActionKind::SeekShelter
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::PathBuf;

    fn repo(path: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    }

    /// A founder who chooses to mine, with the shed's gold pan, walks to
    /// the nearest placer, pans the packs' working day and walks home
    /// (D9): the job takes exactly that long, it is labour throughout, the
    /// day's gold lands in the store and the gravel leaves the site.
    /// Gives every living person enough practice at `task` to work at the
    /// packs' time (R11).
    fn small_patch_life() -> IslandLife {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 50;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        IslandLife::bootstrap(scenario, canon).expect("the island bootstraps")
    }

    #[test]
    fn a_way_goes_round_a_building_and_is_straight_without_one() {
        let life = small_patch_life();
        let r = life
            .placed
            .layout
            .buildings
            .iter()
            .find(|b| b.kind == crate::organisms::property::PropertyBuildingKind::House)
            .expect("the estate has a house")
            .rect_m;
        let y = 0.5 * (r.y0 + r.y1);
        let (west, east) = ((r.x0 - 2.0, y), (r.x1 + 2.0, y));
        let through = east.0 - west.0;
        let (round, _) = life.way_m(west, east);
        assert!(
            round > through + 1.0,
            "{round} m round, {through} m through"
        );
        let (beside, _) = life.way_m(west, (west.0, y + 1.0));
        assert!((beside - 1.0).abs() < 1e-9, "{beside}");
    }

    #[test]
    fn logs_on_a_vehicle_nobody_will_drive_again_can_still_be_moved() {
        let mut life = small_patch_life();
        let log_id = add_test_ground_log(&mut life);
        let ute = life.energy.vehicle_named(HAUL_UTE).unwrap().item_id;
        let left_at = (life.haul_site().unwrap().garage_m.0 + 50.0, 0.0);
        life.hauling.insert(
            "Gem-D".into(),
            HaulJob {
                log_id,
                method: timber::HaulMethod::Ute,
                tasks: Default::default(),
                worked_s: 0.0,
            },
        );
        let mut ledger = Ledger::new();
        life.finish_haul_task(
            &HaulTask {
                action: timber::HaulAction::Drive {
                    vehicle_id: ute,
                    km: 0.05,
                    logs: vec![log_id],
                },
                duration_s: 10.0,
                met: 2.0,
                ends_at_m: left_at,
            },
            &mut ledger,
        );
        assert_eq!(life.haul_site().unwrap().ute_m, left_at);
        life.drop_haul("Gem-D");
        let log = life.materials.log(log_id).unwrap();
        assert_eq!(log.place, timber::LogPlace::Ground);
        assert_eq!(log.position_m, left_at);
        assert_eq!(
            life.haul_site().unwrap().ute_m,
            left_at,
            "the ute stays put"
        );
    }

    fn practise_everyone(life: &mut IslandLife, task: Task) {
        let ids: Vec<String> = life
            .humans
            .registry
            .iter()
            .map(|h| h.agent_id().to_string())
            .collect();
        let units = life.learning.practised_units().ceil();
        let now_s = life.sim_time_s as f64;
        for id in ids {
            life.skills
                .practise(&life.learning, &id, task, units, now_s);
        }
    }

    #[test]
    fn a_founder_with_the_pan_works_the_placer_they_choose_for_a_day() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        // The packs' times are a practised hand's (R11).
        practise_everyone(&mut life, Task::Panning);
        assert!(
            life.estate_has_tool(PANNING_TOOL),
            "the shed has the gold pan"
        );

        let at = life.vegetation.centre_m();
        life.positions.0.insert(
            "Gem-D".into(),
            super::super::humans::EstatePosition {
                space: Space::Outdoors,
                position_m: at,
            },
        );
        life.humans
            .registry
            .get_human_mut("Gem-D")
            .unwrap()
            .economy_action
            .kind = crate::humans::ActionKind::Mine;
        // Choosing is their own and repeatable: asked again at the same
        // moment, they choose the same placer.
        let (site_id, there) = life
            .chosen_placer("Gem-D", at)
            .expect("the island has a placer");
        let before_t = life
            .resources
            .as_ref()
            .unwrap()
            .site(site_id)
            .unwrap()
            .remaining_t;
        let body = LabourBody::from_human(life.humans.registry.get_human("Gem-D").unwrap());
        let distance = (there.0 - at.0).hypot(there.1 - at.1);
        let day = life
            .labour
            .pan_gravel(LabourTool::GoldPan, 0.0, false)
            .unwrap()
            .duration_s;
        let needed = life
            .labour
            .walking_time_s(&body, distance, life.climb_m(at, there), 0.0)
            .unwrap()
            + day
            + life
                .labour
                .walking_time_s(&body, distance, life.climb_m(there, at), 0.0)
                .unwrap();

        let step = 600.0;
        let mut worked = 0.0;
        life.mine(step).unwrap();
        worked += step;
        assert_eq!(life.mining.get("Gem-D").map(|j| j.site_id), Some(site_id));
        while life.mining.contains_key("Gem-D") {
            assert!(
                worked < needed + step,
                "still out after {worked} s of {needed}"
            );
            assert!(
                life.humans
                    .registry
                    .get_human("Gem-D")
                    .unwrap()
                    .labour_met
                    .is_some(),
                "mining is labour"
            );
            life.mine(step).unwrap();
            worked += step;
        }
        assert!(
            worked >= needed,
            "home after {worked} s, before its {needed}"
        );

        let site = life.resources.as_ref().unwrap().site(site_id).unwrap();
        assert!(site.remaining_t < before_t, "no gravel left the site");
        let gold = life.materials.stock_kg(Material::Gold);
        assert!(gold > 0.0, "a day at the pan banked no gold");
        // No more than the gravel moved held at the site's grade (g/t).
        let moved_t = before_t - site.remaining_t;
        assert!(
            gold * 1_000.0 <= site.grade * moved_t + 1e-9,
            "{gold} kg of gold"
        );
        // The job is in the snapshot and the digest sees the store.
        let digest = life.state_digest();
        life.mining.insert(
            "Gem-K".into(),
            MiningJob {
                site_id,
                walk_s: 1.0,
                worked_s: 0.0,
            },
        );
        assert_ne!(
            life.state_digest(),
            digest,
            "the digest does not see a mining job"
        );
        assert_eq!(life.snapshot().mining, life.mining);
    }

    /// Two founders who gather outdoors together take the shed's crosscut
    /// saw to one tree, one at each end, and it comes down after the walk
    /// plus the felling pack's two-person time for that trunk, sooner than
    /// the axe alone; both are then free.
    #[test]
    fn two_founders_fell_one_tree_with_the_crosscut_saw_in_the_packs_time() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        // The packs' times are a practised hand's (R11).
        practise_everyone(&mut life, Task::Felling);
        assert!(life.estate_has_tool(FELLING_SAW), "the shed has the saw");

        let at = life.vegetation.centre_m();
        for who in ["Gem-D", "Gem-K"] {
            life.positions.0.insert(
                who.into(),
                super::super::humans::EstatePosition {
                    space: Space::Outdoors,
                    position_m: at,
                },
            );
            life.humans
                .registry
                .get_human_mut(who)
                .unwrap()
                .economy_action
                .kind = crate::humans::ActionKind::Gather;
        }
        let tree = life.vegetation.nearest_tree(at).expect("a tree").clone();
        let distance =
            ((tree.position_m.0 - at.0).powi(2) + (tree.position_m.1 - at.1).powi(2)).sqrt();
        let walk = |who: &str| {
            let body = LabourBody::from_human(life.humans.registry.get_human(who).unwrap());
            life.labour
                .walking_time_s(&body, distance, life.climb_m(at, tree.position_m), 0.0)
                .unwrap()
        };
        let slowest_walk = walk("Gem-D").max(walk("Gem-K"));
        let saw = life
            .labour
            .fell_tree(LabourTool::CrosscutSaw, tree.stem_diameter_m * 100.0)
            .unwrap()
            .duration_s;
        let axe = life
            .labour
            .fell_tree(LabourTool::SteelAxe, tree.stem_diameter_m * 100.0)
            .unwrap()
            .duration_s;
        assert!(saw < axe, "the saw is quicker than the axe");

        let minute = 60.0;
        life.work(minute).unwrap();
        let on: Vec<u64> = life.felling.values().map(|job| job.tree_id).collect();
        assert_eq!(on, vec![tree.id, tree.id], "both on the one tree");
        let mut worked = minute;
        while life.vegetation.trees.iter().any(|t| t.id == tree.id) {
            assert!(
                worked < slowest_walk + saw + minute,
                "still standing after {worked} s; the saw needs {saw} s after the walk"
            );
            life.work(minute).unwrap();
            worked += minute;
        }
        assert!(
            worked >= saw,
            "felled after {worked} s, before the saw's {saw}"
        );
        assert!(life.felling.is_empty(), "both sawyers are done");
        assert_eq!(life.materials.logs().count(), 1, "one log came down");
    }

    /// Two founders use the shed's crosscut saw to prepare a long log
    /// for the Ute. The single persisted haul owns the cut, while both
    /// founders' own bodies pay the walking and saw energy.
    #[test]
    fn two_founders_cross_cut_a_ute_log_with_the_saw_and_both_pay_energy() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        assert!(life.estate_has_tool(FELLING_SAW), "the shed has the saw");

        let site = life.haul_site().expect("the estate has a garage and store");
        let at = site.garage_m;
        for who in ["Gem-D", "Gem-K"] {
            life.positions.0.insert(
                who.into(),
                super::super::humans::EstatePosition {
                    space: Space::Outdoors,
                    position_m: at,
                },
            );
            life.humans
                .registry
                .get_human_mut(who)
                .unwrap()
                .economy_action
                .kind = crate::humans::ActionKind::Gather;
        }

        let excavator_id = life
            .energy
            .vehicle_named(HAUL_EXCAVATOR)
            .expect("the estate has an excavator")
            .item_id;
        life.energy
            .vehicles
            .iter_mut()
            .find(|vehicle| vehicle.item_id == excavator_id)
            .expect("the excavator is in the fleet")
            .litres = 0.0;
        let ute_id = life
            .energy
            .vehicle_named(HAUL_UTE)
            .expect("the estate has a Ute")
            .item_id;
        life.energy
            .vehicles
            .iter_mut()
            .find(|vehicle| vehicle.item_id == ute_id)
            .expect("the Ute is in the fleet")
            .litres = 100.0;

        let log = timber::Log {
            id: 0,
            position_m: (site.garage_m.0 + 1_000.0, site.garage_m.1),
            heading_rad: 0.0,
            length_m: 20.0,
            diameter_m: 0.30,
            dry_kg: 500.0,
            carbon_kgc: 250.0,
            water_kg: 410.0,
            place: timber::LogPlace::Ground,
        };
        let cell = life.placed.location;
        let area = life.domain.cell_area_m2(DomainLevel::Medium);
        let mut ledger = Ledger::new();
        let source_id = life.materials.receive_felled_log(
            log,
            &mut life.physical.hydrology,
            cell,
            area,
            &mut ledger,
        );
        let first_piece_id = life.materials.next_log_id();
        let body = LabourBody::from_human(life.humans.registry.get_human("Gem-D").unwrap());

        // A founder already assigned to an earlier primary's crew cannot be
        // selected again by a later haul planner in the same work tick.
        let assigned = BTreeMap::from([("Gem-K".to_string(), ("Gem-D".to_string(), 3.0, 60.0))]);
        let solo_plan = life
            .plan_haul("Gem-D", at, &body, &assigned)
            .unwrap()
            .expect("the Ute still has a solo axe plan");
        assert!(matches!(
            solo_plan.tasks.front().map(|task| &task.action),
            Some(timber::HaulAction::CrossCut { .. })
        ));

        let job = life
            .plan_haul("Gem-D", at, &body, &BTreeMap::new())
            .unwrap()
            .expect("the long ground log has a haul plan");
        assert_eq!(
            job.method,
            timber::HaulMethod::Ute,
            "the Ute is the quickest vehicle"
        );
        let task = job
            .tasks
            .front()
            .expect("the Ute starts with cross-cutting");
        let pieces = match &task.action {
            timber::HaulAction::CrossCutCrew {
                pieces,
                partner_id,
                partner_met,
                ..
            } => {
                assert_eq!(partner_id, "Gem-K");
                assert!(partner_met.is_finite() && *partner_met > 0.0);
                *pieces
            }
            other => panic!("the Ute plan must start with a crew cross-cut, got {other:?}"),
        };
        assert!(pieces > 1);
        assert!(task.duration_s > 60.0);
        assert_eq!(
            life.materials.next_log_id(),
            first_piece_id,
            "planning previews IDs without reserving them"
        );

        life.reserve_haul_plan(&job);
        life.hauling.insert("Gem-D".into(), job);
        life.work(60.0).unwrap();

        assert!(
            life.hauling
                .get("Gem-D")
                .is_some_and(|job| job.worked_s >= 60.0),
            "the primary haul advances"
        );
        assert!(
            !life.hauling.contains_key("Gem-K"),
            "the saw partner is not a second material-owning haul job"
        );
        assert!(
            life.labour_kcal.get("Gem-D").copied().unwrap_or(0.0) > 0.0,
            "the primary founder pays their own work energy"
        );
        assert!(
            life.labour_kcal.get("Gem-K").copied().unwrap_or(0.0) > 0.0,
            "the saw partner pays their own work energy"
        );
        assert!(
            life.humans
                .registry
                .get_human("Gem-K")
                .unwrap()
                .labour_met
                .is_some(),
            "the partner's labour is visible to the next lifecycle step"
        );
        assert!(
            life.materials.log(source_id).is_some(),
            "the source log remains until the planned saw task finishes"
        );

        // If the second founder leaves the work site, the persisted crew
        // task falls back to the solo axe rather than waiting forever.
        life.positions.0.remove("Gem-K");
        life.work(60.0).unwrap();
        assert!(matches!(
            life.hauling
                .get("Gem-D")
                .and_then(|job| job.tasks.front())
                .map(|task| &task.action),
            Some(timber::HaulAction::CrossCut { .. })
        ));
    }

    /// A founder who gathers outdoors with the shed's axe walks to the
    /// nearest tree and fells it after exactly the walk plus the felling
    /// pack's time for that trunk; its usable wood lands in the estate's
    /// stock and the books close.
    /// The real Ute route survives a mid-cross-cut snapshot, completes the
    /// crew cut, carries every reserved piece and unloads the conserved wood.
    #[test]
    fn two_person_ute_crosscut_restores_and_completes_the_full_material_haul() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life =
            IslandLife::bootstrap(scenario, canon.clone()).expect("the island bootstraps");
        assert!(life.estate_has_tool(FELLING_SAW), "the shed has the saw");

        let site = life.haul_site().expect("the estate has a garage and store");
        let at = site.garage_m;
        for who in ["Gem-D", "Gem-K"] {
            life.positions.0.insert(
                who.into(),
                super::super::humans::EstatePosition {
                    space: Space::Outdoors,
                    position_m: at,
                },
            );
            life.humans
                .registry
                .get_human_mut(who)
                .unwrap()
                .economy_action
                .kind = crate::humans::ActionKind::Gather;
        }

        let excavator_id = life
            .energy
            .vehicle_named(HAUL_EXCAVATOR)
            .expect("the estate has an excavator")
            .item_id;
        life.energy
            .vehicles
            .iter_mut()
            .find(|vehicle| vehicle.item_id == excavator_id)
            .expect("the excavator is in the fleet")
            .litres = 0.0;
        let ute_id = life
            .energy
            .vehicle_named(HAUL_UTE)
            .expect("the estate has a Ute")
            .item_id;
        life.energy
            .vehicles
            .iter_mut()
            .find(|vehicle| vehicle.item_id == ute_id)
            .expect("the Ute is in the fleet")
            .litres = 100.0;

        let log = timber::Log {
            id: 0,
            position_m: (site.garage_m.0 + 1_000.0, site.garage_m.1),
            heading_rad: 0.0,
            length_m: 20.0,
            diameter_m: 0.30,
            dry_kg: 500.0,
            carbon_kgc: 250.0,
            water_kg: 410.0,
            place: timber::LogPlace::Ground,
        };
        let cell = life.placed.location;
        let area = life.domain.cell_area_m2(DomainLevel::Medium);
        let mut ledger = Ledger::new();
        let source_id = life.materials.receive_felled_log(
            log,
            &mut life.physical.hydrology,
            cell,
            area,
            &mut ledger,
        );
        let source = life.materials.log(source_id).unwrap().clone();
        let first_piece_id = life.materials.next_log_id();
        let body = LabourBody::from_human(life.humans.registry.get_human("Gem-D").unwrap());
        let job = life
            .plan_haul("Gem-D", at, &body, &BTreeMap::new())
            .unwrap()
            .expect("the long ground log has a haul plan");

        assert_eq!(job.method, timber::HaulMethod::Ute);
        let task = job
            .tasks
            .front()
            .expect("the Ute starts with cross-cutting");
        let piece_count = match &task.action {
            timber::HaulAction::CrossCutCrew {
                pieces,
                partner_id,
                partner_met,
                ..
            } => {
                assert_eq!(partner_id, "Gem-K");
                assert!(partner_met.is_finite() && *partner_met > 0.0);
                *pieces
            }
            other => panic!("the Ute plan must start with a crew cross-cut, got {other:?}"),
        };
        assert!(piece_count > 1);
        assert!(task.duration_s > 30.0);
        assert_eq!(
            life.materials.next_log_id(),
            first_piece_id,
            "planning previews IDs without reserving them"
        );

        life.reserve_haul_plan(&job);
        life.hauling.insert("Gem-D".into(), job);
        life.work(30.0).unwrap();
        let snapshot = life.snapshot();
        assert_eq!(
            snapshot.hauling.get("Gem-D").map(|job| job.worked_s),
            Some(30.0),
            "the partially completed Ute crew cut is persisted"
        );

        let mut restored =
            IslandLife::restore(canon, snapshot).expect("the partial Ute crew restores");
        assert_eq!(
            restored.materials.next_log_id(),
            first_piece_id + u64::from(piece_count),
            "the reserved piece range survives restoration"
        );
        let crew_remaining_s = restored
            .hauling
            .get("Gem-D")
            .and_then(|job| {
                job.tasks
                    .front()
                    .map(|task| (task.duration_s - job.worked_s).max(0.0))
            })
            .expect("the restored saw cut remains at the front");
        // The saw pack's duration is diameter-based and can exceed the old
        // arbitrary 100-minute test cap. Advance exactly the persisted task
        // remainder rather than mistaking a long, valid cut for a hang.
        restored.work(crew_remaining_s + 1e-8).unwrap();
        assert!(
            !restored
                .hauling
                .get("Gem-D")
                .and_then(|job| job.tasks.front())
                .is_some_and(|task| matches!(
                    &task.action,
                    timber::HaulAction::CrossCutCrew { .. }
                )),
            "the persisted saw cut must finish at its recorded duration"
        );

        assert!(
            restored.materials.log(source_id).is_none(),
            "the completed cross-cut replaces its source exactly once"
        );
        let pieces: Vec<_> = (0..piece_count)
            .map(|offset| {
                restored
                    .materials
                    .log(first_piece_id + u64::from(offset))
                    .expect("every reserved piece exists")
                    .clone()
            })
            .collect();
        assert_eq!(pieces.len(), piece_count as usize);
        assert_eq!(
            pieces.iter().map(|piece| piece.length_m).sum::<f64>(),
            source.length_m
        );
        assert_eq!(
            pieces.iter().map(|piece| piece.dry_kg).sum::<f64>(),
            source.dry_kg
        );
        assert_eq!(
            pieces.iter().map(|piece| piece.carbon_kgc).sum::<f64>(),
            source.carbon_kgc
        );
        assert_eq!(
            pieces.iter().map(|piece| piece.water_kg).sum::<f64>(),
            source.water_kg
        );
        assert!(
            restored.labour_kcal.get("Gem-D").copied().unwrap_or(0.0) > 0.0,
            "the primary founder pays their own energy"
        );
        assert!(
            restored.labour_kcal.get("Gem-K").copied().unwrap_or(0.0) > 0.0,
            "the assistant pays their own energy across the restored cut"
        );

        // The crew is finished. Keep the assistant from claiming a second
        // ground job while the primary's one Ute job loads, drives and unloads.
        restored.positions.0.remove("Gem-K");
        let maximum_haul_tasks = restored
            .hauling
            .get("Gem-D")
            .map(|job| job.tasks.len())
            .expect("the primary retains the Ute haul");
        let mut completed_haul_tasks = 0;
        while restored.hauling.contains_key("Gem-D") {
            let remaining_s = restored
                .hauling
                .get("Gem-D")
                .and_then(|job| {
                    job.tasks
                        .front()
                        .map(|task| (task.duration_s - job.worked_s).max(0.0))
                })
                .expect("an active Ute haul has a front task");
            // Drive each persisted task to its own recorded boundary. This
            // keeps the acceptance test independent of arbitrary minute caps
            // while preserving the task-by-task material and vehicle effects.
            restored.work(remaining_s + 1e-8).unwrap();
            completed_haul_tasks += 1;
            assert!(
                completed_haul_tasks <= maximum_haul_tasks,
                "the Ute route must finish within its persisted task count"
            );
        }

        for offset in 0..piece_count {
            let piece = restored
                .materials
                .log(first_piece_id + u64::from(offset))
                .expect("the transported piece remains in the material ledger");
            assert_eq!(piece.place, timber::LogPlace::Stored);
        }
        assert!(
            restored.energy.vehicle_named(HAUL_UTE).unwrap().litres < 100.0,
            "the completed off-road route consumes the Ute's fuel"
        );
        assert_eq!(
            restored.materials.next_log_id(),
            first_piece_id + u64::from(piece_count),
            "the complete route does not reserve or create duplicate piece IDs"
        );
    }

    fn persisted_saw_crew_job(log_id: u64, first_id: u64, partner_id: &str) -> timber::HaulJob {
        timber::HaulJob {
            log_id,
            method: timber::HaulMethod::OnFoot,
            tasks: std::collections::VecDeque::from(vec![timber::HaulTask {
                action: timber::HaulAction::CrossCutCrew {
                    log_id,
                    pieces: 2,
                    first_id,
                    partner_id: partner_id.to_string(),
                    partner_met: 3.0,
                },
                duration_s: 60.0,
                met: 3.0,
                ends_at_m: (0.0, 0.0),
            }]),
            worked_s: 0.0,
        }
    }

    fn add_test_ground_log(life: &mut IslandLife) -> u64 {
        let site = life.haul_site().expect("the estate has a garage and store");
        let log = timber::Log {
            id: 0,
            position_m: site.garage_m,
            heading_rad: 0.0,
            length_m: 2.0,
            diameter_m: 0.30,
            dry_kg: 100.0,
            carbon_kgc: 50.0,
            water_kg: 82.0,
            place: timber::LogPlace::Ground,
        };
        let cell = life.placed.location;
        let area = life.domain.cell_area_m2(DomainLevel::Medium);
        let mut ledger = Ledger::new();
        life.materials.receive_felled_log(
            log,
            &mut life.physical.hydrology,
            cell,
            area,
            &mut ledger,
        )
    }

    #[test]
    fn restore_rejects_overlapping_cross_cut_piece_ranges_across_solo_jobs() {
        let scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life =
            IslandLife::bootstrap(scenario, canon.clone()).expect("the island bootstraps");
        let source_a = add_test_ground_log(&mut life);
        let source_b = add_test_ground_log(&mut life);
        let first_id = life.materials.reserve_log_ids(3);
        let make_job = |source, first| timber::HaulJob {
            log_id: source,
            method: timber::HaulMethod::OnFoot,
            tasks: std::collections::VecDeque::from(vec![timber::HaulTask {
                action: timber::HaulAction::CrossCut {
                    log_id: source,
                    pieces: 2,
                    first_id: first,
                },
                duration_s: 60.0,
                met: 3.0,
                ends_at_m: (0.0, 0.0),
            }]),
            worked_s: 0.0,
        };
        let mut snapshot = life.snapshot();
        snapshot
            .hauling
            .insert("Gem-D".into(), make_job(source_a, first_id));
        snapshot
            .hauling
            .insert("Gem-K".into(), make_job(source_b, first_id + 1));
        assert!(matches!(
            IslandLife::restore(canon, snapshot),
            Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState))
        ));
    }

    #[test]
    fn restore_rejects_repeated_cross_cut_piece_claims_in_one_job() {
        let scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life =
            IslandLife::bootstrap(scenario, canon.clone()).expect("the island bootstraps");
        let source_id = add_test_ground_log(&mut life);
        let first_id = life.materials.reserve_log_ids(2);
        let repeated = timber::HaulTask {
            action: timber::HaulAction::CrossCut {
                log_id: source_id,
                pieces: 2,
                first_id,
            },
            duration_s: 60.0,
            met: 3.0,
            ends_at_m: (0.0, 0.0),
        };
        let mut snapshot = life.snapshot();
        snapshot.hauling.insert(
            "Gem-D".into(),
            timber::HaulJob {
                log_id: source_id,
                method: timber::HaulMethod::OnFoot,
                tasks: std::collections::VecDeque::from(vec![repeated.clone(), repeated]),
                worked_s: 0.0,
            },
        );
        assert!(matches!(
            IslandLife::restore(canon, snapshot),
            Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState))
        ));
    }

    #[test]
    fn active_haul_manifest_prevents_another_founder_claiming_ground_pieces() {
        let scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        let source_id = add_test_ground_log(&mut life);
        let claimed_piece = add_test_ground_log(&mut life);
        let available_log = add_test_ground_log(&mut life);
        life.hauling.insert(
            "Gem-K".into(),
            timber::HaulJob {
                log_id: source_id,
                method: timber::HaulMethod::OnFoot,
                tasks: std::collections::VecDeque::from(vec![timber::HaulTask {
                    action: timber::HaulAction::CarryToStore {
                        log_id: claimed_piece,
                    },
                    duration_s: 60.0,
                    met: 3.0,
                    ends_at_m: (0.0, 0.0),
                }]),
                worked_s: 0.0,
            },
        );
        let body = LabourBody::from_human(life.humans.registry.get_human("Gem-D").unwrap());
        let at = life.haul_site().unwrap().garage_m;
        let plan = life
            .plan_haul("Gem-D", at, &body, &BTreeMap::new())
            .unwrap()
            .expect("the unrelated ground log remains available");
        assert_eq!(plan.log_id, available_log);
    }

    #[test]
    fn restore_rejects_two_persisted_saw_crews_claiming_the_same_partner() {
        let scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life =
            IslandLife::bootstrap(scenario, canon.clone()).expect("the island bootstraps");
        let source_a = add_test_ground_log(&mut life);
        let source_b = add_test_ground_log(&mut life);
        let first_a = life.materials.reserve_log_ids(2);
        let first_b = life.materials.reserve_log_ids(2);
        let mut snapshot = life.snapshot();
        snapshot.hauling.insert(
            "primary-a".into(),
            persisted_saw_crew_job(source_a, first_a, "Gem-K"),
        );
        snapshot.hauling.insert(
            "primary-b".into(),
            persisted_saw_crew_job(source_b, first_b, "Gem-K"),
        );

        let restored = IslandLife::restore(canon, snapshot);
        assert!(matches!(
            restored,
            Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState))
        ));
    }

    #[test]
    fn restore_rejects_a_saw_partner_who_owns_another_active_haul() {
        let scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life =
            IslandLife::bootstrap(scenario, canon.clone()).expect("the island bootstraps");
        let source_id = add_test_ground_log(&mut life);
        let first_id = life.materials.reserve_log_ids(2);
        let mut snapshot = life.snapshot();
        snapshot.hauling.insert(
            "Gem-D".into(),
            persisted_saw_crew_job(source_id, first_id, "Gem-K"),
        );
        snapshot.hauling.insert(
            "Gem-K".into(),
            timber::HaulJob {
                log_id: source_id + 100,
                method: timber::HaulMethod::OnFoot,
                tasks: std::collections::VecDeque::from(vec![timber::HaulTask {
                    action: timber::HaulAction::Walk,
                    duration_s: 60.0,
                    met: 1.0,
                    ends_at_m: (0.0, 0.0),
                }]),
                worked_s: 0.0,
            },
        );

        let restored = IslandLife::restore(canon, snapshot);
        assert!(matches!(
            restored,
            Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState))
        ));
    }

    #[test]
    fn restore_rejects_a_saw_crew_whose_source_log_is_missing() {
        let scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life =
            IslandLife::bootstrap(scenario, canon.clone()).expect("the island bootstraps");
        let first_id = life.materials.reserve_log_ids(2);
        let mut snapshot = life.snapshot();
        snapshot.hauling.insert(
            "Gem-D".into(),
            persisted_saw_crew_job(999, first_id, "Gem-K"),
        );

        let restored = IslandLife::restore(canon, snapshot);
        assert!(matches!(
            restored,
            Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState))
        ));
    }

    #[test]
    fn restore_rejects_a_saw_crew_partner_missing_from_the_human_registry() {
        let scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life =
            IslandLife::bootstrap(scenario, canon.clone()).expect("the island bootstraps");
        let source_id = add_test_ground_log(&mut life);
        let first_id = life.materials.reserve_log_ids(2);
        let mut snapshot = life.snapshot();
        snapshot.hauling.insert(
            "Gem-D".into(),
            persisted_saw_crew_job(source_id, first_id, "missing-founder"),
        );

        let restored = IslandLife::restore(canon, snapshot);
        assert!(matches!(
            restored,
            Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState))
        ));
    }

    #[test]
    fn restore_rejects_a_saw_cut_that_targets_another_jobs_log() {
        let scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life =
            IslandLife::bootstrap(scenario, canon.clone()).expect("the island bootstraps");
        let source_id = add_test_ground_log(&mut life);
        let other_id = add_test_ground_log(&mut life);
        let first_id = life.materials.reserve_log_ids(2);
        let mut job = persisted_saw_crew_job(source_id, first_id, "Gem-K");
        if let Some(task) = job.tasks.front_mut() {
            if let timber::HaulAction::CrossCutCrew { log_id, .. } = &mut task.action {
                *log_id = other_id;
            }
        }
        let mut snapshot = life.snapshot();
        snapshot.hauling.insert("Gem-D".into(), job);

        let restored = IslandLife::restore(canon, snapshot);
        assert!(matches!(
            restored,
            Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState))
        ));
    }

    /// A partially completed two-person saw cut survives snapshot restore,
    /// finishes once, and conserves every physical component of the source log.
    #[test]
    fn persisted_saw_crew_resumes_after_snapshot_restore_and_conserves_material() {
        let scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life =
            IslandLife::bootstrap(scenario, canon.clone()).expect("the island bootstraps");
        let site = life.haul_site().expect("the estate has a garage and store");
        let at = site.garage_m;

        for who in ["Gem-D", "Gem-K"] {
            life.positions.0.insert(
                who.into(),
                super::super::humans::EstatePosition {
                    space: Space::Outdoors,
                    position_m: at,
                },
            );
            life.humans
                .registry
                .get_human_mut(who)
                .unwrap()
                .economy_action
                .kind = crate::humans::ActionKind::Gather;
        }

        let log = timber::Log {
            id: 0,
            position_m: (at.0 + 100.0, at.1),
            heading_rad: 0.0,
            length_m: 2.0,
            diameter_m: 0.30,
            dry_kg: 500.0,
            carbon_kgc: 250.0,
            water_kg: 410.0,
            place: timber::LogPlace::Ground,
        };
        let cell = life.placed.location;
        let area = life.domain.cell_area_m2(DomainLevel::Medium);
        let mut ledger = Ledger::new();
        let source_id = life.materials.receive_felled_log(
            log,
            &mut life.physical.hydrology,
            cell,
            area,
            &mut ledger,
        );
        let source = life.materials.log(source_id).unwrap().clone();
        let first_piece_id = life.materials.next_log_id();
        let job = persisted_saw_crew_job(source_id, first_piece_id, "Gem-K");
        life.reserve_haul_plan(&job);
        life.hauling.insert("Gem-D".into(), job);

        life.work(30.0).unwrap();
        let snapshot = life.snapshot();
        assert_eq!(
            snapshot.hauling.get("Gem-D").map(|job| job.worked_s),
            Some(30.0),
            "the partial saw-task cursor is persisted"
        );

        let mut restored =
            IslandLife::restore(canon, snapshot).expect("the partial saw crew restores");
        assert!(restored.materials.log(source_id).is_some());
        assert_eq!(
            restored.materials.next_log_id(),
            first_piece_id + 2,
            "the reserved piece-id range survives restoration"
        );

        restored.work(30.0).unwrap();

        assert!(
            restored.materials.log(source_id).is_none(),
            "the source is replaced exactly when the persisted cut finishes"
        );
        let first = restored
            .materials
            .log(first_piece_id)
            .expect("the first reserved piece exists");
        let second = restored
            .materials
            .log(first_piece_id + 1)
            .expect("the second reserved piece exists");
        assert_eq!(first.length_m + second.length_m, source.length_m);
        assert_eq!(first.dry_kg + second.dry_kg, source.dry_kg);
        assert_eq!(first.carbon_kgc + second.carbon_kgc, source.carbon_kgc);
        assert_eq!(first.water_kg + second.water_kg, source.water_kg);
        assert_eq!(
            restored.materials.next_log_id(),
            first_piece_id + 2,
            "restoration and completion do not reserve the range twice"
        );
        assert!(
            !restored.hauling.contains_key("Gem-D"),
            "the one persisted material-owning job completes"
        );
        assert!(
            restored.labour_kcal.get("Gem-D").copied().unwrap_or(0.0) > 0.0,
            "the primary founder pays their own energy"
        );
        assert!(
            restored.labour_kcal.get("Gem-K").copied().unwrap_or(0.0) > 0.0,
            "the assistant pays their own energy across the restored task"
        );
    }

    /// A sawyer who walks off mid-cut leaves the other to finish with the
    /// axe: the change survives a restart, the job takes the axe's time, and
    /// the log is cut once with nothing lost.
    #[test]
    fn a_saw_cut_its_partner_leaves_is_finished_alone_after_a_restart() {
        let scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life =
            IslandLife::bootstrap(scenario, canon.clone()).expect("the island bootstraps");
        let source_id = add_test_ground_log(&mut life);
        let source = life.materials.log(source_id).unwrap().clone();
        for who in ["Gem-D", "Gem-K"] {
            life.positions.0.insert(
                who.into(),
                super::super::humans::EstatePosition {
                    space: Space::Outdoors,
                    position_m: source.butt_m(),
                },
            );
            life.humans
                .registry
                .get_human_mut(who)
                .unwrap()
                .economy_action
                .kind = crate::humans::ActionKind::Gather;
        }
        let first_id = life.materials.next_log_id();
        let job = persisted_saw_crew_job(source_id, first_id, "Gem-K");
        life.reserve_haul_plan(&job);
        life.hauling.insert("Gem-D".into(), job);
        life.work(30.0).unwrap();
        let partner_kcal = life.labour_kcal["Gem-K"];

        // Gem-K goes indoors halfway through the saw's minute.
        life.positions.0.remove("Gem-K");
        life.work(1.0).unwrap();
        let alone_s = life
            .labour
            .fell_tree(LabourTool::SteelAxe, source.diameter_m * 100.0)
            .unwrap()
            .duration_s;
        let mut life = IslandLife::restore(canon, life.snapshot()).expect("the job restores");
        let job = &life.hauling["Gem-D"];
        assert_eq!(job.worked_s, 31.0, "the time already put in still counts");
        let task = job.tasks.front().unwrap();
        assert!(matches!(
            task.action,
            timber::HaulAction::CrossCut { log_id, pieces: 2, first_id: f }
                if log_id == source_id && f == first_id
        ));
        assert!(
            (task.duration_s - alone_s).abs() < 1e-6,
            "one cut with the axe takes {alone_s} s, not {}",
            task.duration_s
        );

        // Not a moment before the axe is through, and then once only.
        life.work(alone_s - 31.0 - 1.0).unwrap();
        assert!(life.materials.log(source_id).is_some());
        life.work(1.0 + 1e-6).unwrap();
        assert!(life.materials.log(source_id).is_none());
        let pieces = [first_id, first_id + 1].map(|id| life.materials.log(id).unwrap().clone());
        let sum = |of: fn(&timber::Log) -> f64| pieces.iter().map(of).sum::<f64>();
        assert_eq!(sum(|l| l.length_m), source.length_m);
        assert_eq!(sum(|l| l.dry_kg), source.dry_kg);
        assert_eq!(sum(|l| l.carbon_kgc), source.carbon_kgc);
        assert_eq!(sum(|l| l.water_kg), source.water_kg);
        assert_eq!(life.materials.next_log_id(), first_id + 2);
        let partner_after = life.labour_kcal.get("Gem-K").copied().unwrap_or(0.0);
        assert!(
            partner_after <= partner_kcal,
            "whoever left does no more of the work"
        );
    }

    #[test]
    fn a_beginner_fells_slower_than_the_pack_and_learns_from_it() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        let at = life.vegetation.centre_m();
        life.positions.0.insert(
            "Gem-D".into(),
            super::super::humans::EstatePosition {
                space: Space::Outdoors,
                position_m: at,
            },
        );
        life.humans
            .registry
            .get_human_mut("Gem-D")
            .unwrap()
            .economy_action
            .kind = crate::humans::ActionKind::Gather;
        let tree = life.vegetation.nearest_tree(at).expect("a tree").clone();
        let body = LabourBody::from_human(life.humans.registry.get_human("Gem-D").unwrap());
        let distance =
            ((tree.position_m.0 - at.0).powi(2) + (tree.position_m.1 - at.1).powi(2)).sqrt();
        let walk = life
            .labour
            .walking_time_s(&body, distance, life.climb_m(at, tree.position_m), 0.0)
            .unwrap();
        let axe = life
            .labour
            .fell_tree(LabourTool::SteelAxe, tree.stem_diameter_m * 100.0)
            .unwrap()
            .duration_s;
        // Never having felled a tree, the first takes the packs' time over
        // a beginner's share of a practised hand's pace.
        let needed = walk + axe / life.learning.novice_fraction;
        let minute = 60.0;
        let mut worked = 0.0;
        while life.vegetation.trees.iter().any(|t| t.id == tree.id) {
            assert!(
                worked < needed + minute,
                "still standing after {worked} s of {needed}"
            );
            life.work(minute).unwrap();
            worked += minute;
        }
        assert!(
            worked >= needed,
            "felled after {worked} s, before a beginner's {needed}"
        );
        // One tree felled is one tree of experience: the next goes quicker.
        let skill = life.skills.0["Gem-D"][&Task::Felling];
        assert_eq!(skill.units, 1.0);
        let now_s = life.sim_time_s as f64;
        let next = life
            .skills
            .time_factor(&life.learning, "Gem-D", Task::Felling, now_s);
        assert!(
            next < 1.0 / life.learning.novice_fraction && next > 1.0,
            "{next}"
        );
    }

    #[test]
    fn a_founder_with_the_axe_fells_the_nearest_tree_in_the_packs_time() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        // The packs' times are a practised hand's (R11).
        practise_everyone(&mut life, Task::Felling);
        assert!(life.estate_has_tool(FELLING_TOOL), "the shed has the axe");

        // Gem-D outdoors at the patch's centre, choosing to gather.
        let at = life.vegetation.centre_m();
        life.positions.0.insert(
            "Gem-D".into(),
            super::super::humans::EstatePosition {
                space: Space::Outdoors,
                position_m: at,
            },
        );
        life.humans
            .registry
            .get_human_mut("Gem-D")
            .unwrap()
            .economy_action
            .kind = crate::humans::ActionKind::Gather;
        let tree = life.vegetation.nearest_tree(at).expect("a tree").clone();
        let body = LabourBody::from_human(life.humans.registry.get_human("Gem-D").unwrap());
        let distance =
            ((tree.position_m.0 - at.0).powi(2) + (tree.position_m.1 - at.1).powi(2)).sqrt();
        let needed = life
            .labour
            .walking_time_s(&body, distance, life.climb_m(at, tree.position_m), 0.0)
            .unwrap()
            + life
                .labour
                .fell_tree(LabourTool::SteelAxe, tree.stem_diameter_m * 100.0)
                .unwrap()
                .duration_s;
        let audits = life.audits_closed;
        let minute = 60.0;
        let mut worked = 0.0;
        while life.vegetation.trees.iter().any(|t| t.id == tree.id) {
            assert!(
                worked < needed + minute,
                "still standing after {worked} s of {needed}"
            );
            life.work(minute).unwrap();
            worked += minute;
            assert!(
                life.humans
                    .registry
                    .get_human("Gem-D")
                    .unwrap()
                    .labour_met
                    .is_some(),
                "working is labour"
            );
        }
        assert!(
            worked >= needed,
            "felled after {worked} s, before its {needed}"
        );
        // The usable wood is on the ground where the tree fell, green.
        let logs: Vec<timber::Log> = life.materials.logs().cloned().collect();
        assert_eq!(logs.len(), 1, "one log came down");
        let log = &logs[0];
        assert_eq!(log.place, timber::LogPlace::Ground);
        assert!((log.carbon_kgc - tree.biomass_kgc * 0.7).abs() < 1e-9);
        let mc = life.labour.green_moisture_content("hardwoods").unwrap();
        assert!((log.moisture_content() - mc).abs() < 1e-12, "green wood");
        let butt = log.butt_m();
        assert!((butt.0 - tree.position_m.0).abs() < 1e-9);
        assert!((butt.1 - tree.position_m.1).abs() < 1e-9);
        assert_eq!(life.materials.stock_kg(Material::Wood), 0.0);
        assert_eq!(
            life.audits_closed,
            audits + 1,
            "the felling closed its books"
        );
        assert!(!life.felling.contains_key("Gem-D"), "the felling is done");
        assert!(
            *life.labour_kcal.get("Gem-D").unwrap() > 0.0,
            "the work cost energy"
        );

        // A vehicle another founder is hauling with is not in the garage.
        let quickest = life
            .plan_haul("Gem-D", at, &body, &BTreeMap::new())
            .unwrap()
            .expect("a plan");
        if quickest.method != timber::HaulMethod::OnFoot {
            let mut elsewhere = quickest.clone();
            elsewhere.log_id = u64::MAX;
            // Occupy the vehicle without falsely claiming the log under test.
            // The previous fixture reused the selected log's load/drive manifest,
            // so the new ownership guard correctly refused every second plan.
            elsewhere.tasks = std::collections::VecDeque::from(vec![timber::HaulTask {
                action: timber::HaulAction::Walk,
                duration_s: 60.0,
                met: 1.0,
                ends_at_m: at,
            }]);
            life.hauling.insert("Elsewhere".into(), elsewhere);
            let next = life
                .plan_haul("Gem-D", at, &body, &BTreeMap::new())
                .unwrap()
                .expect("another plan");
            assert_ne!(next.method, quickest.method, "the vehicle is out");
            life.hauling.remove("Elsewhere");
        }

        // Keep working: Gem-D moves the log to the store, the quickest way.
        let (carbon, water) = (log.carbon_kgc, log.water_kg);
        let will = life.wills.0.get_mut("Gem-D").expect("Gem-D has a will");
        will.openness = 0.0;
        will.liking.insert(super::super::choice::Work::Haul, 1.0);
        life.work(minute).unwrap();
        let job = life
            .hauling
            .get("Gem-D")
            .expect("a haul is planned")
            .clone();
        let total = job.total_s();
        let mut hauled = minute;
        while life.hauling.contains_key("Gem-D") {
            assert!(
                hauled < total + 2.0 * minute,
                "still hauling after {hauled} s of {total}"
            );
            life.work(minute).unwrap();
            hauled += minute;
        }
        let stored: Vec<&timber::Log> = life.materials.logs().collect();
        assert!(stored.iter().all(|l| l.place == timber::LogPlace::Stored));
        let sum = |f: fn(&timber::Log) -> f64| stored.iter().map(|l| f(l)).sum::<f64>();
        assert!(
            (sum(|l| l.carbon_kgc) - carbon).abs() < 1e-9,
            "no carbon lost"
        );
        assert!(
            (sum(|l| l.water_kg) - water).abs() < 1e-9,
            "the stored wood is still green"
        );
        let site = life.haul_site().unwrap();
        assert!(stored.iter().all(|l| l.position_m == site.store_m));
        println!(
            "{:?} hauled {} piece(s), {:.0} kg green, in {:.0} s",
            job.method,
            stored.len(),
            sum(|l| l.dry_kg) + water,
            total
        );
    }

    #[test]
    fn accepting_a_conserved_ute_recut_reserves_ids_before_another_log_arrives() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        let at = life.vegetation.centre_m();
        let body = LabourBody::from_human(life.humans.registry.get_human("Gem-D").unwrap());
        let bed = life.labour.ute_bed_length_m().unwrap();
        assert!(
            life.energy.vehicle_named(HAUL_UTE).is_some(),
            "the default estate has the ute used by the length-constrained plan"
        );

        // Thirteen nominal shares fit the bed by the average calculation, but
        // the conserved final remainder is materially longer and forces the
        // Ute plan to recut into fourteen pieces.
        let minimum_pieces = 13u32;
        // The mass requires thirteen pieces; the conserved final length
        // requires a fourteenth for the Ute bed.
        let sustainable = life.labour.sustainable_load_kg(&body).unwrap();
        let length_m = f64::from_bits((bed * f64::from(minimum_pieces)).to_bits() - 5);
        let source_log = timber::Log {
            id: 0,
            position_m: at,
            heading_rad: 0.0,
            length_m,
            diameter_m: 0.30,
            dry_kg: sustainable * 10.0,
            carbon_kgc: sustainable * 5.0,
            water_kg: 0.0,
            place: timber::LogPlace::Ground,
        };
        // Cross-cut accepts only registered logs with one-based IDs. Preview
        // with the pending ID without mutating the not-yet-received source log.
        let preview_log = timber::Log {
            id: life.materials.next_log_id(),
            ..source_log.clone()
        };
        let tolerance = bed.abs().max(1.0) * f64::EPSILON * 4.0;
        assert!(
            preview_log
                .cross_cut(minimum_pieces, 100)
                .iter()
                .any(|piece| piece.length_m > bed + tolerance),
            "the fixture exposes the oversized conserved remainder"
        );
        assert!(
            preview_log
                .cross_cut(minimum_pieces + 1, 100)
                .iter()
                .all(|piece| piece.length_m <= bed + tolerance),
            "one additional cut brings every piece within the bed"
        );

        let cell = life.placed.location;
        let area = life.domain.cell_area_m2(DomainLevel::Medium);
        let mut ledger = Ledger::new();
        let source_id = life.materials.receive_felled_log(
            source_log,
            &mut life.physical.hydrology,
            cell,
            area,
            &mut ledger,
        );
        let first_piece_id = life.materials.next_log_id();

        // Build the Ute candidate directly. The default estate geometry can
        // make carrying faster than driving, and that choice is unrelated to
        // whether the Ute candidate reserves the exact conserved piece range.
        let ute_vehicle = life
            .energy
            .vehicle_named(HAUL_UTE)
            .expect("the default estate has the haul ute");
        let fleet = timber::Fleet {
            ute: Some(timber::RoadVehicle {
                item_id: ute_vehicle.item_id,
                litres: ute_vehicle.litres,
                litres_per_km: life
                    .energy
                    .litres_per_km(
                        ute_vehicle.item_id,
                        crate::regional::energy::Surface::OffRoadTrack,
                    )
                    .expect("the Ute has a fuel-consumption reference"),
            }),
            excavator: None,
        };
        let site = life.haul_site().expect("the estate has a garage and store");
        let log = life
            .materials
            .logs()
            .find(|log| log.id == source_id)
            .expect("the source log is in the ledger")
            .clone();
        let plans = {
            let climb = |from, to| life.climb_m(from, to);
            timber::haul_plans_over(
                &log,
                at,
                &body,
                &life.labour,
                &site,
                &fleet,
                first_piece_id,
                &climb,
            )
            .unwrap()
        };
        let haul = plans
            .into_iter()
            .find(|plan| plan.method == timber::HaulMethod::Ute)
            .expect("the length-constrained Ute candidate exists");
        let planned_pieces = haul
            .tasks
            .iter()
            .find_map(|task| match &task.action {
                timber::HaulAction::CrossCut { pieces, .. } => Some(*pieces),
                _ => None,
            })
            .expect("the Ute candidate starts by cross-cutting");
        assert_eq!(planned_pieces, minimum_pieces + 1);
        assert_eq!(
            life.materials.next_log_id(),
            first_piece_id,
            "planning a candidate must not reserve IDs before the founder chooses it"
        );
        life.reserve_haul_plan(&haul);
        assert_eq!(
            life.materials.next_log_id(),
            first_piece_id + u64::from(planned_pieces),
            "accepting the Ute plan reserves its actual cut range"
        );
        life.hauling.insert("Gem-D".to_string(), haul);

        // A second log arriving before the CrossCut task completes must get
        // an id after every planned piece, not the final piece's id.
        let other_log = timber::Log {
            id: 0,
            position_m: (at.0 + 20.0, at.1),
            heading_rad: 0.0,
            length_m: 1.0,
            diameter_m: 0.20,
            dry_kg: 123.456,
            carbon_kgc: 61.728,
            water_kg: 0.0,
            place: timber::LogPlace::Ground,
        };
        let other_id = life.materials.receive_felled_log(
            other_log,
            &mut life.physical.hydrology,
            cell,
            area,
            &mut ledger,
        );
        assert_eq!(other_id, first_piece_id + u64::from(minimum_pieces + 1));

        // A pre-reservation-tracking snapshot has the active CrossCut task
        // and the allocator watermark but no reserved_log_ids field. Restore
        // that legacy state and prove the task safely reconstructs its range.
        let mut legacy_value = serde_json::to_value(life.snapshot()).unwrap();
        assert!(legacy_value["materials"]
            .as_object_mut()
            .unwrap()
            .remove("reserved_log_ids")
            .is_some());
        let legacy_snapshot: IslandLifeSnapshot =
            serde_json::from_value(legacy_value).expect("legacy snapshot deserializes");
        let mut restored = IslandLife::restore(life.canon.clone(), legacy_snapshot)
            .expect("legacy snapshot restores");
        assert!(
            !restored
                .materials
                .restore_pending_cross_cut_ids(source_id, 0, first_piece_id),
            "a malformed zero-piece persisted task cannot reconstruct a reservation"
        );
        let cross_cut_task = restored
            .hauling
            .values()
            .flat_map(|job| job.tasks.iter())
            .find(|task| matches!(&task.action, timber::HaulAction::CrossCut { .. }))
            .expect("the active Ute job retains its CrossCut task")
            .clone();
        let mut restored_ledger = Ledger::new();
        restored.finish_haul_task(&cross_cut_task, &mut restored_ledger);

        assert_eq!(
            restored.materials.log(other_id).map(|log| log.dry_kg),
            Some(123.456),
            "cross-cut insertion must not overwrite the later log"
        );
        for id in first_piece_id..other_id {
            assert!(
                restored.materials.log(id).is_some(),
                "reserved piece id {id} was not materialised"
            );
        }
        assert_eq!(restored.materials.log(source_id), None);
    }

    #[test]
    fn declining_a_haul_plan_does_not_reserve_piece_ids() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        assert!(life.estate_has_tool(FELLING_TOOL), "the shed has the axe");

        let at = life.vegetation.centre_m();
        let cell = life.placed.location;
        let area = life.domain.cell_area_m2(DomainLevel::Medium);
        let mut ledger = Ledger::new();
        let log = timber::Log {
            id: 0,
            position_m: at,
            heading_rad: 0.0,
            length_m: 1.0,
            diameter_m: 0.2,
            dry_kg: 10.0,
            carbon_kgc: 5.0,
            water_kg: 0.0,
            place: timber::LogPlace::Ground,
        };
        let source_id = life.materials.receive_felled_log(
            log,
            &mut life.physical.hydrology,
            cell,
            area,
            &mut ledger,
        );
        let first_piece_id = life.materials.next_log_id();
        let body = LabourBody::from_human(life.humans.registry.get_human("Gem-D").unwrap());
        assert!(
            life.plan_haul("Gem-D", at, &body, &BTreeMap::new())
                .unwrap()
                .is_some(),
            "the ground log has a valid candidate haul"
        );
        assert_eq!(
            life.materials.next_log_id(),
            first_piece_id,
            "previewing a haul must not reserve its piece IDs"
        );

        life.positions.0.insert(
            "Gem-D".into(),
            super::super::humans::EstatePosition {
                space: Space::Outdoors,
                position_m: at,
            },
        );
        life.humans
            .registry
            .get_human_mut("Gem-D")
            .unwrap()
            .economy_action
            .kind = crate::humans::ActionKind::Gather;
        {
            let will = life.will_of("Gem-D");
            will.liking.insert(crate::regional::choice::Work::Fell, 1.0);
            will.liking
                .insert(crate::regional::choice::Work::Haul, -1.0);
        }

        // The work loop offers the plan, but this founder strongly prefers
        // felling. A declined plan must leave the allocator untouched.
        life.work(1.0).unwrap();
        assert!(!life.hauling.contains_key("Gem-D"));
        assert!(life.felling.contains_key("Gem-D"));
        assert_eq!(
            life.materials.next_log_id(),
            first_piece_id,
            "declining the haul must not leak an unused reservation"
        );
        assert!(
            !life.materials.cross_cut_log(source_id, 2, first_piece_id),
            "a declined preview must not leave a pending cross-cut range"
        );
        assert!(
            life.materials.log(source_id).is_some(),
            "refusing an unreserved preview range must preserve the source log"
        );

        // The first subsequently felled log must be allowed to use the ID that
        // the declined preview only inspected; no ghost reservation may burn it.
        let later_log = timber::Log {
            id: 0,
            position_m: (at.0 + 10.0, at.1),
            heading_rad: 0.0,
            length_m: 1.0,
            diameter_m: 0.2,
            dry_kg: 123.456,
            carbon_kgc: 61.728,
            water_kg: 0.0,
            place: timber::LogPlace::Ground,
        };
        let later_id = life.materials.receive_felled_log(
            later_log,
            &mut life.physical.hydrology,
            cell,
            area,
            &mut ledger,
        );
        assert_eq!(
            later_id, first_piece_id,
            "the next real log must receive the previewed but unreserved ID"
        );
    }

    /// The oil chain runs inside the island's audits (Task 4, D58): the
    /// fields produce, the refinery runs, and the depot fills the estate's
    /// diesel back to its opening level from the refinery's distillate. That
    /// diesel's carbon stays material until the generator burns it, and every
    /// step closes its books.
    #[test]
    fn the_depot_fills_the_estate_s_diesel_from_the_island_s_refinery() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        let chain = life.industry.clone().expect("the island surveys its oil");
        assert!(!chain.fields.is_empty(), "the default island has oil");
        let opening = life.scenario.estate_energy.diesel_litres;
        assert!(life.energy.stored_litres(FuelKind::Diesel) <= opening);

        let petrol_before = life.energy.stored_litres(FuelKind::Petrol);

        // Half the diesel gone: a day of the plant puts it back.
        let half = opening / 2.0;
        for s in &mut life.energy.fuel_stores {
            if s.fuel == FuelKind::Diesel {
                s.litres = half;
            }
        }
        let audits = life.audits_closed;
        for _ in 0..24 {
            life.industry_step(3_600.0).unwrap();
        }
        assert_eq!(
            life.audits_closed,
            audits + 24,
            "each hour closed its books"
        );
        let chain = life.industry.as_ref().unwrap();
        assert!(chain.refined_m3 > 0.0, "the refinery ran");
        let diesel = life.energy.stored_litres(FuelKind::Diesel);
        assert!(
            (diesel - opening).abs() < 1e-6,
            "the depot filled the tank: {diesel} L of {opening}"
        );
        let island = life
            .energy
            .fuel_stores
            .iter()
            .find(|s| s.fuel == FuelKind::Diesel)
            .unwrap()
            .island;
        assert!((island.litres - half).abs() < 1e-6, "{island:?}");
        assert!(island.kgc > 0.0);
        // The estate paid the petroleum business for it at the pump price,
        // and for the petrol that topped up its own store that day.
        let petrol = life.energy.stored_litres(FuelKind::Petrol) - petrol_before;
        assert!(petrol > 0.0, "the refinery's petrol is sold too");
        let tariffs = Tariffs::from_reference(life.labour.library()).unwrap();
        let takings = life
            .money
            .as_ref()
            .and_then(|m| m.enterprise(PETROLEUM))
            .map(|e| e.month_income)
            .unwrap();
        let expected = tariffs.diesel_price(half) as f64 + petrol * tariffs.petrol_cents_per_litre;
        assert!(
            (takings as f64 - expected).abs() <= 48.0,
            "within a cent an hour for each fuel: {takings} vs {expected}"
        );

        // The generator burns it: material carbon to the air, audited.
        let before = life.energy.island_fuel_kgc();
        life.energy
            .batteries
            .iter_mut()
            .for_each(|b| b.charge_kwh = 0.0);
        life.audited(|life, ledger| {
            life.energy.step(3_600.0, 0.0, ledger);
        })
        .unwrap();
        assert!(life.energy.island_fuel_kgc() <= before);

        // A restored island carries the chain and runs on.
        let restored = IslandLife::restore(life.canon.clone(), life.snapshot()).expect("restores");
        assert_eq!(restored.industry, life.industry);
        assert_eq!(restored.state_digest(), life.state_digest());
    }

    #[test]
    fn townsfolk_on_the_estate_cell_are_not_household_water_users() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 50;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).unwrap();
        let household = life.people_at_home();
        assert_eq!(household, 2, "the founders start at home");
        let town_id = life.townsfolk.iter().next().expect("town exists").clone();
        let (row, col) = life.placed.location;
        let resident = life.humans.registry.get_human_mut(&town_id).unwrap();
        resident.position.row = row as i32;
        resident.position.col = col as i32;
        assert_eq!(
            life.people_at_home(),
            household,
            "townsfolk do not live in the house"
        );
    }

    /// A baby who cannot walk is a weight in its mother's arms; one who can
    /// walks beside her.
    #[test]
    fn a_baby_in_arms_makes_walking_harder_until_it_walks() {
        let mut life = small_patch_life();
        let (child, mother) = life
            .humans
            .registry
            .iter()
            .find_map(|h| Some((h.agent_id().to_string(), mother_of(h)?)))
            .expect("the town has children");
        let mut others: Vec<String> = Vec::new();
        for h in life.humans.registry.iter() {
            if h.agent_id() != child && mother_of(h).as_ref() == Some(&mother) {
                others.push(h.agent_id().to_string());
            }
        }
        let cost = |life: &mut IslandLife, age_years: f64, weight_kg: f64| {
            for id in &others {
                life.humans.registry.get_human_mut(id).unwrap().development =
                    crate::humans::DevelopmentSnapshot::new(9.0);
            }
            let baby = life.humans.registry.get_human_mut(&child).unwrap();
            baby.development = crate::humans::DevelopmentSnapshot::new(age_years);
            baby.body.weight_kg = weight_kg;
            life.carrying_children().unwrap().get(&mother).copied()
        };
        let newborn = cost(&mut life, 0.01, 3.4).expect("carried");
        let bigger = cost(&mut life, 0.4, 7.0).expect("still carried");
        assert!(
            WALKING_MET < newborn && newborn < bigger,
            "{newborn} {bigger}"
        );
        assert_eq!(cost(&mut life, 3.0, 14.0), None, "walks beside her");
    }

    /// Everyone carries the genes of their hair and eyes: the town's
    /// children take theirs from their parents, the founders keep the looks
    /// they were made with, and an island saved before there were any gives
    /// them to its people without changing how anyone looks.
    #[test]
    fn looks_come_from_the_parents_and_old_saves_keep_theirs() {
        let mut life = small_patch_life();
        let looks = |life: &IslandLife| -> BTreeMap<String, (String, String)> {
            life.humans
                .registry
                .iter()
                .map(|h| {
                    let (hair, eyes) = (h.body.hair_color.clone(), h.body.eye_color.clone());
                    if let Some(schema) = &h.profile.canonical_schema {
                        if life.townsfolk.contains(h.agent_id()) {
                            assert_eq!(schema.body.appearance.hair_color, hair);
                            assert_eq!(schema.body.appearance.eye_color, eyes);
                        }
                    }
                    (h.agent_id().to_string(), (hair, eyes))
                })
                .collect()
        };
        let before = looks(&life);
        assert_eq!(before["Gem-K"], ("black".into(), "brown".into()));
        assert_eq!(before["Gem-D"], ("brown".into(), "blue".into()));
        let mut children = 0;
        for h in life.humans.registry.iter() {
            assert!(!life.physiques.lacks_colour(h.agent_id()));
            let Some((mother, father)) = mother_of(h).zip(father_of(h)) else {
                continue;
            };
            children += 1;
            let genes = &life.physiques.genomes[h.agent_id()];
            for (copy, parent) in [(&genes.maternal, mother), (&genes.paternal, father)] {
                let parent = &life.physiques.genomes[&parent];
                for (gene, allele) in copy.pigment.iter().enumerate() {
                    assert!([&parent.maternal, &parent.paternal]
                        .iter()
                        .any(|p| p.pigment[gene] == *allele));
                }
            }
        }
        assert!(children > 0, "the town has children");

        // Kept through a save, to the last bit.
        let kept = IslandLife::restore(life.canon.clone(), life.snapshot()).unwrap();
        assert_eq!(kept.state_digest(), life.state_digest());
        assert_eq!(looks(&kept), before);

        for genome in life.physiques.genomes.values_mut() {
            genome.maternal.pigment.clear();
            genome.paternal.pigment.clear();
        }
        let mut old = IslandLife::restore(life.canon.clone(), life.snapshot()).unwrap();
        assert!(old.physiques.lacks_colour("Gem-K"));
        old.admit_physiques();
        assert!(old
            .humans
            .registry
            .iter()
            .all(|h| !old.physiques.lacks_colour(h.agent_id())));
        assert_eq!(looks(&old), before);
    }

    /// The island keeps Gem-D's money (Task 7, D61): their deposit
    /// opens the books, the oil business is theirs, each
    /// month closes and the money balances, and a restored island carries
    /// the books on.
    #[test]
    fn the_island_opens_the_founders_books_and_closes_each_month() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        let economy = life.money.clone().expect("the books are open");
        // Town residents exist before the first simulation tick and must
        // already have physiques, including in the first saved snapshot.
        assert!(life.townsfolk.iter().all(|id| {
            life.physiques.genomes.contains_key(id) && life.physiques.fitness.contains_key(id)
        }));
        assert_eq!(
            economy.ledger.issued(),
            crate::regional::economy::money::OPENING_CENTS
        );
        assert!(
            economy.enterprise(PETROLEUM).is_some(),
            "the island has oil"
        );
        let month_s = economy.month_s;
        assert_eq!(
            month_s,
            life.canon.orbital_period_s.round() as u64 / 12,
            "a month is a twelfth of the local year"
        );

        life.sim_time_s = economy.next_month_s;
        life.economy_step().unwrap();
        let economy = life.money.clone().unwrap();
        let closes = &economy.enterprise(PETROLEUM).unwrap().closes;
        assert_eq!(closes.len(), 1, "one month closed");
        let tariffs = Tariffs::from_reference(life.labour.library()).unwrap();
        assert_eq!(tariffs.diesel_cents_per_litre, 321.7);
        assert_eq!(economy.next_month_s, life.sim_time_s + month_s);
        economy.ledger.audit().unwrap();

        let restored = IslandLife::restore(life.canon.clone(), life.snapshot()).expect("restores");
        assert_eq!(restored.money, life.money);
        assert_eq!(restored.state_digest(), life.state_digest());
    }

    /// Dinner is cooked before it is eaten, once for everybody, on the wood
    /// HEEP's houses cooked on; with no split wood it is eaten as it is.
    #[test]
    fn dinner_is_cooked_for_everybody_before_it_is_eaten() {
        let mut life = small_patch_life();
        let (cell, area) = (
            life.placed.location,
            life.domain.cell_area_m2(DomainLevel::Medium),
        );
        life.audited(|life, ledger| {
            for material in [Material::Wood, Material::PlantFood] {
                life.materials
                    .gather_biotic(material, 10.0, &mut life.ecology, cell, area, ledger)
                    .unwrap();
            }
        })
        .unwrap();
        life.split_wood_kg = life.materials.stock_kg(Material::Wood);
        life.respired_since_meal.clear();
        let mut owed_kg = 0.0;
        for id in ["Gem-D", "Gem-K"] {
            let third = life.quiet_day_kgc(id).unwrap() / 3.0;
            life.respired_since_meal.insert(id.into(), third);
            owed_kg += third / composition(Material::PlantFood).carbon_per_kg;
        }
        let wood = life.split_wood_kg;
        life.labour_kcal.clear();
        practise_everyone(&mut life, Task::Cooking);
        let mut minutes = 0;
        let ready = loop {
            life.sim_time_s += 60;
            let ready = life.cook_or_serve("Gem-K", 60.0).unwrap();
            // A second pair of hands makes it no quicker.
            if ready > 0.0 {
                break ready;
            }
            assert_eq!(life.cook_or_serve("Gem-D", 60.0).unwrap() > 0.0, {
                let kitchen = &life.wood_burner.as_ref().unwrap().kitchen;
                kitchen.on_the_stove.is_none()
            });
            minutes += 1;
            assert!(minutes < 120, "dinner never comes");
        };
        // The cook was on their feet and the other was not.
        assert!(life.labour_kcal["Gem-K"] > 0.0);
        assert!(!life.labour_kcal.contains_key("Gem-D"));
        // Two thirds of a person's day: 26 minutes, and a little over for
        // what they burn meanwhile.
        assert!((26..32).contains(&minutes), "{minutes} minutes");
        assert!(
            ready >= owed_kg && ready < owed_kg * 1.2,
            "{ready} {owed_kg}"
        );
        let spec = life.wood_burner.as_ref().unwrap().spec;
        let burned = wood - life.split_wood_kg;
        let days = f64::from(minutes) * 60.0 / spec.cooking_s_per_person_day;
        assert!(
            (burned / spec.cooking_kg(days) - 1.0).abs() < 0.05,
            "{burned} kg"
        );
        // What is eaten is no longer waiting to be.
        life.eat_from_store("Gem-D", None, Material::PlantFood, ready, 60.0)
            .unwrap();
        assert!(life.wood_burner.as_ref().unwrap().kitchen.cooked_kg < ready);

        // Somebody who has never cooked takes nearly twice as long over the
        // same dinner, and is a little quicker at the next.
        let takes = |life: &mut IslandLife| {
            for id in ["Gem-D", "Gem-K"] {
                let third = life.quiet_day_kgc(id).unwrap() / 3.0;
                life.respired_since_meal.insert(id.into(), third);
            }
            life.wood_burner.as_mut().unwrap().kitchen.cooked_kg = 0.0;
            let mut minutes = 0;
            loop {
                life.sim_time_s += 60;
                minutes += 1;
                if life.cook_or_serve("Gem-K", 60.0).unwrap() > 0.0 {
                    break minutes - 1;
                }
            }
        };
        life.skills.0.clear();
        let (first, second) = (takes(&mut life), takes(&mut life));
        assert!(f64::from(first) > 1.6 * f64::from(minutes), "{first}");
        assert!(second < first && second > minutes, "{second} {first}");

        // A speck that rounding left in the pot is not a dinner.
        life.wood_burner.as_mut().unwrap().kitchen.cooked_kg = 1.0e-19;
        life.sim_time_s += 60;
        assert_eq!(life.cook_or_serve("Gem-K", 60.0).unwrap(), 0.0);
        let kitchen = &mut life.wood_burner.as_mut().unwrap().kitchen;
        assert!(kitchen.on_the_stove.take().is_some(), "they cook again");

        life.wood_burner.as_mut().unwrap().kitchen.cooked_kg = 0.0;
        life.split_wood_kg = 0.0;
        assert_eq!(
            life.cook_or_serve("Gem-D", 60.0).unwrap(),
            life.pantry_kg(),
            "eaten as it is"
        );
    }

    /// The log burner heats and runs the wetback on the house's
    /// air-dry wood at HEEP's rates once it has been split (D63), its carbon
    /// to the air through an audit; with no split wood it is cold.
    #[test]
    fn the_log_burner_burns_split_wood_at_heeps_rate() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        assert!(life.people_at_home() > 0, "the founders start at home");
        let (cell, area) = (
            life.placed.location,
            life.domain.cell_area_m2(DomainLevel::Medium),
        );
        life.audited(|life, ledger| {
            life.materials
                .gather_biotic(Material::Wood, 10.0, &mut life.ecology, cell, area, ledger)
                .unwrap();
        })
        .unwrap();
        let wood = life.materials.stock_kg(Material::Wood);
        let cold = life.wood_burner.as_ref().unwrap().cold_s;

        // Logs nobody has split will not burn.
        life.split_wood_kg = 0.0;
        life.wood_burner_step(3_600.0).unwrap();
        assert_eq!(life.materials.stock_kg(Material::Wood), wood, "unsplit");
        let burner = life.wood_burner.clone().unwrap();
        assert!((burner.cold_s - cold - 3_600.0).abs() < 1e-9);

        life.split_wood_kg = wood;
        let audits = life.audits_closed;
        life.wood_burner_step(3_600.0).unwrap();
        let after = life.wood_burner.clone().unwrap();
        let burned = wood - life.materials.stock_kg(Material::Wood);
        let heating = if life.somebody_at_home_is_cold() {
            after
                .spec
                .heating_kwh(life.fire_room_m2(), life.outdoors_at_home_c(), 3_600.0)
        } else {
            0.0
        };
        let wanted = after.wanted_kg(true, heating, 3_600.0);
        assert!(
            (burned - wanted).abs() < 1e-9,
            "burned {burned} kg of {wanted}"
        );
        assert!((after.wood_burned_kg - burner.wood_burned_kg - burned).abs() < 1e-9);
        assert!((life.split_wood_kg - (wood - burned)).abs() < 1e-9);
        assert_eq!(after.cold_s, burner.cold_s, "there was wood");
        assert_eq!(life.audits_closed, audits + 1, "the fire closed its books");
    }

    /// D52: on a freezing morning people in their warmest clothes still feel
    /// cold, somebody at home lights the fire, and the cold go in to it and
    /// are warm. With no split wood there is no fire, and shivering costs food.
    #[test]
    fn the_cold_go_in_to_the_fire_and_shiver_without_one() {
        use crate::humans::warmth::WARMEST_CLO;
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let run = |wood: bool| {
            let mut life = IslandLife::bootstrap(scenario.clone(), canon.clone()).unwrap();
            let (cell, area) = (
                life.placed.location,
                life.domain.cell_area_m2(DomainLevel::Medium),
            );
            life.audited(|life, ledger| {
                // The house's staff would split any there was.
                if wood {
                    life.materials
                        .gather_biotic(Material::Wood, 50.0, &mut life.ecology, cell, area, ledger)
                        .unwrap();
                }
            })
            .unwrap();
            if !wood {
                // Nor anybody to fetch some.
                for business in &mut life.money.as_mut().unwrap().enterprises {
                    business.staff.clear();
                }
            }
            life.split_wood_kg = if wood { 50.0 } else { 0.0 };
            let too_warm_c = life.outdoors_at_home_c() + 5.0;
            for offset in life.physical.diurnal_offset_k.data_mut() {
                *offset -= too_warm_c;
            }
            assert!((life.outdoors_at_home_c() + 5.0).abs() < 1e-9);
            let mut felt_cold = false;
            let mut warmed = false;
            let mut shivered = false;
            for _ in 0..40 {
                for id in ["Gem-D", "Gem-K"] {
                    let h = life.humans.registry.get_human_mut(id).unwrap();
                    h.circadian.asleep = false;
                    h.needs.fatigue = 0.1;
                }
                life.advance(60).unwrap();
                for id in ["Gem-D", "Gem-K"] {
                    let h = life.humans.registry.get_human(id).unwrap();
                    let warmth = h.body.warmth.unwrap();
                    if h.needs.cold > 0.0 {
                        felt_cold = true;
                        assert_eq!(warmth.worn_clo, WARMEST_CLO, "in all they have");
                    }
                    shivered |= warmth.shivering_met > 0.0
                        && life.labour_kcal.get(id).copied().unwrap_or(0.0) > 0.0;
                    let by_the_burner = life.positions.0.get(id).is_some_and(|p| {
                        life.placed.layout.spaces.iter().any(|s| {
                            p.space == Space::Inside(s.id)
                                && s.label == super::super::humans::FIRE_ROOM
                        })
                    });
                    warmed |= by_the_burner && h.needs.cold == 0.0;
                }
            }
            let lit = life.wood_burner.as_ref().unwrap().heating;
            let restored = IslandLife::restore(life.canon.clone(), life.snapshot()).unwrap();
            assert_eq!(restored.state_digest(), life.state_digest());
            (felt_cold, lit, warmed, shivered)
        };
        assert_eq!(run(true), (true, true, true, true), "a fire");
        // Without one only hard work warms them.
        let (felt_cold, lit, _, shivered) = run(false);
        assert!(felt_cold && !lit && shivered, "no wood");
    }

    /// D52: the same hour at 36 °C costs people more water than at 16 °C, out
    /// of both their bodies and what their next drink has to put back.
    #[test]
    fn hot_weather_makes_people_sweat() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let hour_at = |wanted_c: f64| {
            let mut life = IslandLife::bootstrap(scenario.clone(), canon.clone()).unwrap();
            let change = wanted_c - life.outdoors_at_home_c();
            for offset in life.physical.diurnal_offset_k.data_mut() {
                *offset += change;
            }
            let mut sweated = 0.0;
            for _ in 0..50 {
                life.advance(60).unwrap();
                let body = &life.humans.registry.get_human("Gem-D").unwrap().body;
                sweated += body.heat.unwrap().lost_kg;
            }
            let person = life.humans.registry.get_human("Gem-D").unwrap();
            let owed = life.lost_since_drink.get("Gem-D").copied().unwrap_or(0.0);
            let restored = IslandLife::restore(life.canon.clone(), life.snapshot()).unwrap();
            assert_eq!(restored.state_digest(), life.state_digest());
            (sweated, owed, person.needs.hydration)
        };
        let (mild, hot) = (hour_at(16.0), hour_at(36.0));
        assert!(hot.0 > mild.0 + 0.1, "sweated {} and {} kg", mild.0, hot.0);
        assert!(hot.1 >= hot.0 - 1e-9, "{hot:?}");
        assert!(hot.2 < mild.2, "hydration {} and {}", mild.2, hot.2);
    }

    /// D52, D106: on a freezing evening a home with firewood is warm, and one
    /// that has run out is as cold as outdoors.
    #[test]
    fn a_town_home_without_firewood_is_cold() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).unwrap();
        let too_warm_c = life.outdoors_at_home_c() + 15.0;
        for offset in life.physical.diurnal_offset_k.data_mut() {
            *offset -= too_warm_c;
        }
        let homes = &life.housing.as_ref().unwrap().homes;
        let (cut_off, lit) = (homes[0].household.clone(), homes[1].household.clone());
        let stacked = life.home_firewood_kg(&lit);
        assert!(stacked > 50.0, "{stacked} kg");
        let gone = life.home_firewood_kg(&cut_off);
        life.burn_home_firewood(&cut_off, gone).unwrap();
        let households = life.town_households();
        let sits_up = |life: &mut IslandLife, household: &str| {
            let id = households[household][0].clone();
            let human = life.humans.registry.get_human_mut(&id).unwrap();
            human.circadian.asleep = false;
            human.needs.fatigue = 0.0;
            id
        };
        let (without, with) = (sits_up(&mut life, &cut_off), sits_up(&mut life, &lit));
        life.home_fires_step(3_600.0).unwrap();
        let fire =
            |life: &IslandLife, i: usize| life.housing.as_ref().unwrap().homes[i].fire.clone();
        assert!(fire(&life, 1).heating && fire(&life, 1).burned_kg > 0.0);
        assert!(!fire(&life, 0).heating && fire(&life, 0).cold_s > 0.0);
        let left = life.home_firewood_kg(&lit);
        assert!((left + fire(&life, 1).burned_kg - stacked).abs() < 1e-6);
        life.advance(60).unwrap();
        let clo = |id: &str| {
            let human = life.humans.registry.get_human(id).unwrap();
            human.body.warmth.unwrap().worn_clo
        };
        assert!(
            clo(&without) > clo(&with) + 0.5,
            "{} clo without a fire, {} with",
            clo(&without),
            clo(&with)
        );
    }

    /// A founder who chooses to build, outdoors at the estate, frames the
    /// firewood shed (D9, R5): nobody starts without its seasoned timber in
    /// the store, the timber leaves the store as the shed's structure, the
    /// saw only cuts with power, and the shed is done after the packs'
    /// timber-frame hours for its 10 m² floor.
    #[test]
    fn the_firewood_shed_takes_its_timber_and_the_packs_hours_to_build() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        // The pack's hours are a practised carpenter's and splitter's (R11).
        practise_everyone(&mut life, Task::Building);
        practise_everyone(&mut life, Task::Splitting);
        let at = life.vegetation.centre_m();
        life.positions.0.insert(
            "Gem-D".into(),
            super::super::humans::EstatePosition {
                space: Space::Outdoors,
                position_m: at,
            },
        );
        life.humans
            .registry
            .get_human_mut("Gem-D")
            .unwrap()
            .economy_action
            .kind = crate::humans::ActionKind::Build;
        let (rows, cols) = (
            life.domain.rows(DomainLevel::Medium),
            life.domain.cols(DomainLevel::Medium),
        );
        assert!(life.at_home(life.standing_cell("Gem-D", rows, cols)));

        // No seasoned wood: nothing can start.
        life.build(60.0).unwrap();
        assert!(life.firewood_shed.is_none(), "built from nothing");

        let (cell, area) = (
            life.placed.location,
            life.domain.cell_area_m2(DomainLevel::Medium),
        );
        life.audited(|life, ledger| {
            life.materials
                .gather_biotic(Material::Wood, 600.0, &mut life.ecology, cell, area, ledger)
                .unwrap();
        })
        .unwrap();
        let wood = life.materials.stock_kg(Material::Wood);
        life.build(60.0).unwrap();
        let shed = life
            .firewood_shed
            .expect("work begins once the timber is there");
        // 10 m² × 14/160 m³ per m² × 500 kg/m³ of air-dry softwood.
        assert!((shed.wood_kg - 437.5).abs() < 1e-9, "{} kg", shed.wood_kg);
        assert!((wood - life.materials.stock_kg(Material::Wood) - shed.wood_kg).abs() < 1e-9);
        assert!((shed.labour_s - 10.0 * 22.0 * 3_600.0).abs() < 1e-6);
        assert_eq!(shed.worked_s, 0.0, "the saw has had no power yet");

        // The estate's next energy step powers the saw.
        life.audited(|life, ledger| {
            life.energy.step(3_600.0, 0.0, ledger);
        })
        .unwrap();
        let mut hours = 0;
        while !life.firewood_shed.unwrap().is_finished() {
            assert!(hours < 221, "still building after {hours} h");
            life.build(3_600.0).unwrap();
            hours += 1;
            assert_eq!(
                life.humans.registry.get_human("Gem-D").unwrap().labour_met,
                Some(life.labour.met("carpentry_general").unwrap())
            );
        }
        assert_eq!(hours, 220, "one builder, 220 person-hours");
        assert!(*life.labour_kcal.get("Gem-D").unwrap() > 0.0);
        // Done: the saw is put away and no more wood is taken.
        let left = life.materials.stock_kg(Material::Wood);
        life.build(3_600.0).unwrap();
        assert_eq!(life.materials.stock_kg(Material::Wood), left);
        let saw = life
            .energy
            .loads
            .iter()
            .find(|l| l.name == BUILDING_SAW)
            .unwrap();
        assert!(!saw.in_use);
        // With the shed up the builder splits the rest into firewood (D63):
        // 500 kg/m³ over 2.33 labour-hours per solid m³, about 215 kg/h.
        let per_hour: f64 = 500.0 / 2.33;
        assert!(
            (life.split_wood_kg - per_hour.min(left)).abs() < 1e-6,
            "{} kg split",
            life.split_wood_kg
        );
        assert_eq!(
            life.humans.registry.get_human("Gem-D").unwrap().labour_met,
            Some(life.labour.met("chopping_splitting_wood").unwrap())
        );
        for _ in 0..(left / per_hour).ceil() as usize {
            life.build(3_600.0).unwrap();
        }
        assert!((life.split_wood_kg - left).abs() < 1e-6, "all split");
        life.build(3_600.0).unwrap();
        assert!(
            (life.split_wood_kg - left).abs() < 1e-6,
            "no more than the store"
        );
        // Kept and hashed.
        assert_eq!(life.snapshot().firewood_shed, life.firewood_shed);
        assert_eq!(life.snapshot().split_wood_kg, life.split_wood_kg);
        let digest = life.state_digest();
        life.firewood_shed.as_mut().unwrap().worked_s += 1.0;
        assert_ne!(life.state_digest(), digest);
        let digest = life.state_digest();
        life.split_wood_kg -= 1.0;
        assert_ne!(life.state_digest(), digest);
    }

    /// A picked-over cell takes longer to search (R3, Holling 1959): with
    /// half its crop left, the same meal's search time doubles; its
    /// handling time does not change.
    #[test]
    fn a_picked_over_cell_takes_longer_to_search() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        practise_everyone(&mut life, Task::Foraging);
        let medium = DomainLevel::Medium;
        let (rows, cols) = (life.domain.rows(medium), life.domain.cols(medium));
        let stands = life.standing_cell("Gem-D", rows, cols);
        let cell = cells_around(stands, FORAGE_RADIUS_CELLS, rows, cols)
            .into_iter()
            .find(|c| life.ecology.edible_kgc_m2(*c) > 0.0 && life.forage_scarcity(*c) == 1.0)
            .expect("a cell in fruit");
        let owed = 1_000.0 * super::super::materials::respired_carbon_kg_per_kcal();
        life.plan_forage("Gem-D", stands, cell, owed).unwrap();
        let full = life.foraging.remove("Gem-D").unwrap();

        let i = life
            .ecology
            .biomass_kgc_m2
            .grid_to_linear_index(cell.0, cell.1);
        let edible = life.ecology.edible.as_mut().unwrap();
        edible.kgc_m2[i] /= 2.0;
        assert!((life.forage_scarcity(cell) - 2.0).abs() < 1e-9);
        life.plan_forage("Gem-D", stands, cell, owed).unwrap();
        let half = life.foraging.remove("Gem-D").unwrap();

        // forage_s = handling × (1 + 0.5 × scarcity): 1.5 h for 1 h of
        // handling in a full crop, 2 h with half of it left.
        let handling = full.forage_s / 1.5;
        assert!((half.forage_s - handling * 2.0).abs() < 1e-6 * half.forage_s);
        assert_eq!(half.out_s, full.out_s);

        // Whatever somebody away from home owes, the day ends.
        let there = life
            .forage_trip("Gem-D", (0, 0), (0, 0), 1_000.0 * owed, 2.0)
            .unwrap()
            .unwrap();
        assert!(!there.from_home);
        assert!(
            (there.forage_s - LONGEST_PICKING_S).abs() < 1e-3,
            "{}",
            there.forage_s
        );
    }

    /// People drink with their meals (de Castro 1988), no faster than they
    /// can swallow, and the body gets back exactly the share that was drunk.
    #[test]
    fn people_drink_with_their_meals_and_get_what_they_drank() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        let person = life.humans.registry.get_human_mut("Gem-D").unwrap();
        person.economy_action.kind = crate::humans::ActionKind::Rest;
        person.needs.hydration = 0.8;
        life.lost_since_drink.insert("Gem-D".into(), 1.5);
        let hydration = |life: &IslandLife| {
            life.humans
                .registry
                .get_human("Gem-D")
                .unwrap()
                .needs
                .hydration
        };

        life.drink_with_meals(60.0).unwrap();
        assert_eq!(life.lost_since_drink["Gem-D"], 1.5, "no meal, no drink");
        assert_eq!(hydration(&life), 0.8);

        life.feed_body("Gem-D", 0.1, 0.1);
        life.drink_with_meals(60.0).unwrap();
        // A minute at 10 mL/s is 0.6 kg: two fifths of what was owed.
        assert!((life.lost_since_drink["Gem-D"] - 0.9).abs() < 1e-9);
        assert!((life.water_drunk_kg["Gem-D"] - 0.6).abs() < 1e-9);
        assert!((hydration(&life) - 0.88).abs() < 1e-9);

        life.drink_with_meals(60.0).unwrap();
        assert!(
            (life.lost_since_drink["Gem-D"] - 0.9).abs() < 1e-9,
            "the meal is over"
        );
    }

    /// The water in a meal counts against what they lost, and never for more
    /// than that. Somebody the heat has worn out puts their job down.
    #[test]
    fn food_holds_water_and_the_overheated_stop_work() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        life.lost_since_drink.insert("Gem-D".into(), 1.0);
        life.water_from_food("Gem-D", Material::PlantFood, 0.8);
        assert!((life.lost_since_drink["Gem-D"] - 0.4).abs() < 1e-9);
        life.water_from_food("Gem-D", Material::PlantFood, 5.0);
        assert_eq!(life.lost_since_drink["Gem-D"], 0.0);

        life.actions.active.insert(
            "Gem-D".into(),
            super::super::actions::ActiveTimedAction {
                inhabitant_id: "Gem-D".into(),
                provider: super::super::actions::ActionProviderTag::Native,
                started_tick: 0,
                kind: super::super::actions::ActiveTimedActionKind::DocumentArrears,
                duration_s: 3_600.0,
                worked_s: 0.0,
                met: 1.5,
                carried_kg: 0.0,
            },
        );
        let mut person = life.humans.registry.get_human("Gem-D").unwrap().clone();
        person.needs.thirst = 0.0;
        person.needs.hunger = 0.0;
        let does = |person: &crate::humans::HumanBeing| {
            life.actions.decision_override(person).unwrap().kind
        };
        person.needs.hot = 0.9;
        assert_ne!(does(&person), crate::humans::ActionKind::Rest);
        person.needs.hot = 1.0;
        assert_eq!(does(&person), crate::humans::ActionKind::Rest);
    }

    /// What a person burnt and has not eaten back reaches their body: a week
    /// of rising debt is a week without the food to build muscle.
    #[test]
    fn a_week_of_hunger_reaches_the_body_that_trains() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        life.admit_physiques();
        let per_kcal = super::super::materials::respired_carbon_kg_per_kcal();
        for day in 1..=7_u32 {
            life.sim_time_s = (life.physiques.day + 1) * 86_400;
            life.respired_since_meal
                .insert("Gem-D".into(), f64::from(day) * 600.0 * per_kcal);
            life.respired_since_meal.insert("Gem-K".into(), 0.0);
            life.close_physique_days();
        }
        let deficit = |id: &str| life.physiques.fitness[id].energy_deficit_kcal();
        assert!(
            (deficit("Gem-D") - 600.0).abs() < 1e-6,
            "{}",
            deficit("Gem-D")
        );
        assert_eq!(deficit("Gem-K"), 0.0);
        let models = &life.physique_models.training;
        assert_eq!(models.lean_gain_share(deficit("Gem-D")), 0.0);
        assert_eq!(models.lean_gain_share(deficit("Gem-K")), 1.0);
    }

    /// A founder who goes to eat first gathers the meal (R3): nothing is
    /// eaten when they set out, the trip takes the meal's food energy over
    /// the pack's return rate plus the search for it at the foraging MET,
    /// and the meal is eaten
    /// when the work is done.
    #[test]
    fn a_meal_is_gathered_at_the_packs_return_rate_before_it_is_eaten() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        // With the farm's shop open they would buy their food.
        life.stall_models = None;
        // The packs' rates are a practised hand's (R11).
        practise_everyone(&mut life, Task::Foraging);
        life.humans
            .registry
            .get_human_mut("Gem-D")
            .unwrap()
            .economy_action
            .kind = crate::humans::ActionKind::SeekFood;
        // A day's worth of carbon owed: about 2,500 kcal.
        let kcal = 2_500.0;
        let owed = kcal * super::super::materials::respired_carbon_kg_per_kcal();
        life.respired_since_meal.insert("Gem-D".into(), owed);
        let audits = life.audits_closed;

        life.meals(60.0).unwrap();
        let trip = life
            .foraging
            .get("Gem-D")
            .expect("a trip to gather food")
            .clone();
        assert_eq!(life.respired_since_meal["Gem-D"], owed, "nothing eaten yet");
        let rate = life
            .labour
            .library()
            .item(
                crate::validation::ReferenceDomain::Ecology,
                "forage_return_rate_acorns",
            )
            .and_then(|i| i.central())
            .unwrap();
        assert_eq!(rate, 821.0, "Kelly's acorns, collecting, shelling, boiling");
        let search = life
            .labour
            .library()
            .item(
                crate::validation::ReferenceDomain::Ecology,
                "forage_search_per_handling_fruit",
            )
            .and_then(|i| i.central())
            .unwrap();
        assert_eq!(search, 0.5, "O'Connell and Hawkes's Solanum fruit trips");
        // What they owe, and a day's food for the house besides.
        let per_kcal = super::super::materials::respired_carbon_kg_per_kcal();
        assert!(trip.kgc > owed);
        let handling_s = trip.kgc / per_kcal / rate * 3_600.0;
        assert!((trip.forage_s - handling_s * 1.5).abs() < 1e-6 * trip.forage_s);
        // Choosing to eat again while out does not start a second trip.
        life.meals(60.0).unwrap();
        assert_eq!(life.foraging["Gem-D"], trip);

        let foraging_met = life.labour.met(FORAGING_ACTIVITY).unwrap();
        let minute = 60.0;
        let mut worked = 0.0;
        while life.foraging.contains_key("Gem-D") {
            assert!(worked < trip.out_s + trip.forage_s + trip.back_s + minute);
            life.foraging_step(minute).unwrap();
            worked += minute;
            let met = life.humans.registry.get_human("Gem-D").unwrap().labour_met;
            assert!(met == Some(foraging_met) || met == Some(WALKING_MET));
        }
        assert!(worked >= trip.out_s + trip.forage_s + trip.back_s);
        // Then they sit down to it, for as long as a meal takes: a day's
        // food in about an hour.
        assert_eq!(life.respired_since_meal["Gem-D"], owed);
        let expected = owed / life.eats_kgc("Gem-D", 60.0).unwrap();
        let mut minutes = 0.0;
        while life.respired_since_meal["Gem-D"] > 0.0 && minutes < 120.0 {
            life.meals(60.0).unwrap();
            minutes += 1.0;
        }
        assert!((expected - minutes).abs() <= 1.0, "ate for {minutes}");
        assert!((30.0..=110.0).contains(&minutes), "ate for {minutes}");
        assert!(
            life.respired_since_meal["Gem-D"] < 1e-9,
            "the meal was eaten: {} kg C still owed",
            life.respired_since_meal["Gem-D"]
        );
        assert!(life.audits_closed > audits, "the meal closed its books");
        assert!(
            *life.labour_kcal.get("Gem-D").unwrap() > 0.0,
            "gathering cost energy"
        );
        println!(
            "{kcal} kcal gathered in {:.1} h of foraging and {:.1} h walking",
            trip.forage_s / 3_600.0,
            (trip.out_s + trip.back_s) / 3_600.0
        );
    }

    /// At home the household shares a food store (R3, R2): one founder's
    /// trip gathers what everyone at home owes and carries it back, the
    /// other waits for it rather than setting out too, and then eats from
    /// the store without a trip. A trip carries no more than the
    /// forager's sustainable load.
    #[test]
    fn a_trip_from_home_fills_the_store_and_the_household_eats_from_it() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
        // With the farm's shop open they would buy their food.
        life.stall_models = None;
        // The packs' rates are a practised hand's (R11).
        practise_everyone(&mut life, Task::Foraging);
        let (rows, cols) = (
            life.domain.rows(DomainLevel::Medium),
            life.domain.cols(DomainLevel::Medium),
        );
        for id in ["Gem-D", "Gem-K"] {
            assert!(
                life.at_home(life.standing_cell(id, rows, cols)),
                "{id} at home"
            );
        }
        let per_kcal = super::super::materials::respired_carbon_kg_per_kcal();
        let (d_owes, k_owes) = (2_000.0 * per_kcal, 1_500.0 * per_kcal);
        life.respired_since_meal.insert("Gem-D".into(), d_owes);
        life.respired_since_meal.insert("Gem-K".into(), k_owes);
        let eat = |life: &mut IslandLife, id: &str, choice: crate::humans::ActionKind| {
            life.humans
                .registry
                .get_human_mut(id)
                .unwrap()
                .economy_action
                .kind = choice;
        };
        eat(&mut life, "Gem-D", crate::humans::ActionKind::SeekFood);
        eat(&mut life, "Gem-K", crate::humans::ActionKind::Rest);
        assert_eq!(life.pantry_kg(), 0.0);
        life.meals(60.0).unwrap();
        let trip = life.foraging.get("Gem-D").expect("Gem-D goes out").clone();
        let day = life.household_day_kgc(rows, cols).unwrap();
        assert!(day > 0.0);
        assert!(trip.from_home);
        assert!(
            (trip.kgc - (d_owes + k_owes + day)).abs() < 1e-12,
            "for both of them, and a day's food besides"
        );
        let carbon_per_kg = composition(Material::PlantFood).carbon_per_kg;
        assert!((trip.load_kg - trip.kgc / carbon_per_kg).abs() < 1e-9);
        assert!(trip.back_s >= trip.out_s, "the way home is carried");

        // Gem-K, hungry while Gem-D is out, waits for the food.
        eat(&mut life, "Gem-K", crate::humans::ActionKind::SeekFood);
        life.meals(60.0).unwrap();
        assert!(!life.foraging.contains_key("Gem-K"), "a second trip");
        let shortfalls = life.shortfalls.food;

        while life.foraging.contains_key("Gem-D") {
            life.foraging_step(600.0).unwrap();
        }
        let stored = life.pantry_kg();
        assert!(
            (stored - trip.kgc / carbon_per_kg).abs() < 1e-9,
            "the store holds what was brought: {stored} kg"
        );

        // Both eat from the store without a trip while it is well filled.
        eat(&mut life, "Gem-D", crate::humans::ActionKind::SeekFood);
        for _ in 0..120 {
            life.meals(60.0).unwrap();
        }
        assert!(life.respired_since_meal["Gem-K"] < 1e-9, "Gem-K ate");
        assert!(life.respired_since_meal["Gem-D"] < 1e-9, "Gem-D ate");
        assert_eq!(life.shortfalls.food, shortfalls);
        assert!(life.foraging.is_empty(), "there is food in the house");
        let left = life.pantry_kg() * carbon_per_kg;
        assert!((left - day).abs() < 1e-9, "a day's food left");

        // When it runs low, whoever saw it finishes their meal and then goes
        // out for more.
        life.respired_since_meal.insert("Gem-K".into(), 0.6 * day);
        let mut minutes = 0;
        while life.foraging.is_empty() && minutes < 120 {
            assert!(life.respired_since_meal["Gem-K"] > 0.0);
            life.meals(60.0).unwrap();
            minutes += 1;
        }
        assert!(minutes > 5, "a meal in {minutes} minutes");
        assert!(life.respired_since_meal["Gem-K"] < 1e-9, "finished first");
        assert!(life.foraging["Gem-K"].from_home, "then went out for more");
        life.foraging.clear();

        // A household owing more than one person can carry gets one load.
        life.respired_since_meal
            .insert("Gem-D".into(), 1.0e6 * per_kcal);
        eat(&mut life, "Gem-K", crate::humans::ActionKind::Rest);
        while life.foraging.is_empty() {
            life.meals(3_600.0).unwrap();
        }
        let trip = life.foraging.get("Gem-D").expect("out again").clone();
        let body = LabourBody::from_human(life.humans.registry.get_human("Gem-D").unwrap());
        let most = life.labour.sustainable_load_kg(&body).unwrap();
        assert!(
            (trip.load_kg - most).abs() < 1e-9,
            "{} kg of {most}",
            trip.load_kg
        );
    }

    /// A dead founder's unspent hour and unpaid meal are dropped rather than
    /// carried for the rest of the run.
    ///
    /// Both maps are hashed into the state digest and `hourly()` only clears
    /// the living, so without this every death the island ever has would
    /// leave a permanent entry behind — growing the maps without bound and
    /// hashing state that stopped meaning anything the moment its owner
    /// died. Found in review on PR #3.
    #[test]
    fn the_dead_stop_accumulating_hours_and_meals() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");

        // Two hours so both accumulators have something in them: the sleep
        // tally fills every substep, the meal debt on the hour.
        life.advance(2 * 3_600).unwrap();
        assert!(
            life.respired_since_meal.contains_key("Gem-K"),
            "nobody respired, so there is nothing to test"
        );
        assert!(life.lost_since_drink.contains_key("Gem-K"));

        life.humans
            .registry
            .get_human_mut("Gem-K")
            .unwrap()
            .profile
            .status = mk_core::human::HumanStatus::Dead;
        life.advance(life.scenario.cadences.human_seconds).unwrap();

        assert!(
            !life.sleep_seconds.contains_key("Gem-K"),
            "a dead founder is still banking hours"
        );
        assert!(
            !life.respired_since_meal.contains_key("Gem-K"),
            "a dead founder is still owed a meal"
        );
        assert!(
            !life.lost_since_drink.contains_key("Gem-K"),
            "a dead founder is still owed a drink"
        );
        // And the living are untouched.
        assert!(life.sleep_seconds.contains_key("Gem-D"));
    }

    #[test]
    fn both_home_activities_are_named_in_the_reference_packs() {
        // A typo here would not fail to compile; it would fail the tick at
        // runtime, so the names are checked against the pack itself.
        let table = LabourTable::load_default().expect("the labour packs load");
        let asleep = table
            .met(ASLEEP_ACTIVITY)
            .expect("sleeping is in the packs");
        let awake = table
            .met(AWAKE_AT_HOME_ACTIVITY)
            .expect("sitting quietly is in the packs");
        assert!(
            asleep < awake,
            "sleeping ({asleep}) should cost less than sitting quietly ({awake})"
        );
        table
            .met(FORAGING_ACTIVITY)
            .expect("foraging is in the packs");
    }
}
