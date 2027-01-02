//! Coordinated food, livestock, timber, and fishery chains on the estate
//! (Phase 4b Task 7b).
//!
//! [`FoodTimberEstate`] runs the estate's [`Farm`], [`Stock`], [`Plantation`],
//! [`SawmillModel`], [`Builder`], and optional [`FishStock`] together under one
//! deterministic, serializable state. Chains start small (minimum breeding
//! stock and minimal land/mill capacity) and grow via explicit expansion
//! methods (`expand_farm`, `expand_livestock`, `expand_plantation`,
//! `expand_sawmill`) as profits allow.
//!
//! Every kilogram of harvested crop/milk, every tonne of fish, and every cubic
//! metre and tonne of carbon of felled timber is tracked and auditable via
//! [`FoodTimberEstate::verify_conservation`].

use std::collections::BTreeMap;

use mk_core::flux::Ledger;
use serde::{Deserialize, Serialize};

use super::construction::{Builder, HouseModel};
use super::farm::{Crop, Farm, FarmModel};
use super::fishery::{FishStock, FisheryError, FisheryModel, Resilience};
use super::food_processing::{ProcessingModel, Product, DAIRY};
use super::forestry::{Plantation, PlantationModel, Stand};
use super::livestock::{LivestockModel, Meat, Stock};
use super::petroleum::MissingReference;
use super::sawmill::SawmillModel;
use crate::regional::ecology::RegionalEcologyState;
use crate::regional::economy::island::{IslandEconomy, IslandEconomyError};
use crate::regional::economy::money::{split_by_share, Cents, Holder, MoneyError};
use crate::regional::materials::{composition, Material, MaterialError, MaterialLedger};
use crate::validation::{ReferenceDomain, ReferenceLibrary};

pub const YEAR_S: f64 = 365.25 * 86_400.0;

/// Farm work can be caught up for this long; work later than that is lost,
/// with what it would have produced. A structural assumption, not a
/// measured figure.
pub const CATCH_UP_S: f64 = 7.0 * 86_400.0;

/// Hours of work the farm takes in a year (Defra 2024 Standard Labour
/// Requirements), per hectare of crop or head of stock.
#[derive(Debug, Clone, PartialEq)]
pub struct FarmLabour {
    pub cereals_ha: f64,
    pub potatoes_ha: f64,
    pub onions_ha: f64,
    pub pumpkins_ha: f64,
    /// Any other vegetable.
    pub vegetables_ha: f64,
    pub dairy_cow: f64,
    pub beef_cow: f64,
    pub other_cattle: f64,
    pub ewe: f64,
    pub sow: f64,
    pub growing_pig: f64,
}

impl FarmLabour {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, MissingReference> {
        const KEY: &str = "standard_labour_requirements_2024";
        let table = library
            .item(ReferenceDomain::Industry, KEY)
            .and_then(|i| i.table())
            .ok_or_else(|| MissingReference(KEY.into()))?;
        let hours = |row: &str| {
            table
                .get(row, "hours_per_year")
                .ok_or_else(|| MissingReference(format!("{KEY}/{row}")))
        };
        Ok(Self {
            cereals_ha: hours("cereals")?,
            potatoes_ha: hours("maincrop_potatoes")?,
            onions_ha: hours("outdoor_vegetables")?,
            pumpkins_ha: hours("outdoor_vegetables")?,
            vegetables_ha: hours("outdoor_vegetables")?,
            dairy_cow: hours("dairy_cows")?,
            beef_cow: hours("beef_cows")?,
            other_cattle: hours("other_cattle")?,
            ewe: hours("lowland_ewes_and_rams")?,
            sow: hours("sows")?,
            growing_pig: hours("finishing_and_rearing_pigs")?,
        })
    }

    pub(crate) fn crop_ha(&self, crop: Crop) -> f64 {
        match crop {
            Crop::Wheat | Crop::Barley | Crop::MaizeGrain | Crop::Oats => self.cereals_ha,
            Crop::Potatoes => self.potatoes_ha,
            Crop::Onions => self.onions_ha,
            Crop::Pumpkins => self.pumpkins_ha,
            Crop::Cabbages | Crop::Carrots => self.vegetables_ha,
        }
    }
}

/// The land the estate stands on: what it yields leaves this cell's living
/// biomass.
pub struct EstateLand<'a> {
    pub ecology: &'a mut RegionalEcologyState,
    pub cell: (usize, usize),
    pub cell_area_m2: f64,
}

/// Minimal-start structural parameters (not empirical constants).
///
/// Farms and breeding herds start at minimal viable scale (1 ha dairy, 1 ha
/// wheat, one breeding pair each of sheep, cattle, and pigs, and a 1 ha/class
/// plantation) and expand via explicit owner/enterprise decisions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MinimalStartConfig {
    pub dairy_ha: f64,
    pub crops_ha: Vec<(Crop, f64)>,
    pub ewes: f64,
    pub cows: f64,
    pub sows: f64,
    pub plantation_ha: f64,
    pub sawmill_capacity_m3_per_year: f64,
    pub dairy_product: Product,
    pub fishery: Option<(Resilience, f64)>,
}

impl Default for MinimalStartConfig {
    fn default() -> Self {
        Self {
            dairy_ha: 1.0,
            crops_ha: vec![(Crop::Wheat, 1.0)],
            ewes: 2.0,
            cows: 2.0,
            sows: 2.0,
            plantation_ha: 29.0,
            sawmill_capacity_m3_per_year: 500.0,
            dairy_product: Product::Butter,
            fishery: None,
        }
    }
}

/// All reference-backed models required to step [`FoodTimberEstate`].
#[derive(Debug, Clone, PartialEq)]
pub struct EnterpriseModels {
    pub farm: FarmModel,
    pub livestock: LivestockModel,
    pub processing: ProcessingModel,
    pub forestry: PlantationModel,
    pub sawmill: SawmillModel,
    pub house: HouseModel,
    pub fishery: FisheryModel,
    pub labour: FarmLabour,
}

impl EnterpriseModels {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, MissingReference> {
        Ok(Self {
            farm: FarmModel::from_reference(library)?,
            livestock: LivestockModel::from_reference(library)?,
            processing: ProcessingModel::from_reference(library)?,
            forestry: PlantationModel::from_reference(library)?,
            sawmill: SawmillModel::from_reference(library)?,
            house: HouseModel::from_reference(library)?,
            fishery: FisheryModel::from_reference(library)?,
            labour: FarmLabour::from_reference(library)?,
        })
    }

    pub fn load_default() -> Result<Self, MissingReference> {
        let library = ReferenceLibrary::load(&crate::validation::default_reference_dir())
            .map_err(|e| MissingReference(e.to_string()))?;
        Self::from_reference(&library)
    }
}

/// Errors returned by [`FoodTimberEstate`] operations.
#[derive(Debug, Clone, PartialEq)]
pub enum EstateError {
    InvalidInput(&'static str),
    Fishery(FisheryError),
    Material(MaterialError),
    Economy(IslandEconomyError),
    ConservationViolation(String),
}

impl std::fmt::Display for EstateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidInput(msg) => f.write_str(msg),
            Self::Fishery(err) => write!(f, "fishery error: {err}"),
            Self::Material(err) => write!(f, "material error: {err:?}"),
            Self::Economy(err) => write!(f, "economy error: {err:?}"),
            Self::ConservationViolation(msg) => write!(f, "conservation violation: {msg}"),
        }
    }
}

impl std::error::Error for EstateError {}

impl From<FisheryError> for EstateError {
    fn from(err: FisheryError) -> Self {
        Self::Fishery(err)
    }
}

impl From<MaterialError> for EstateError {
    fn from(err: MaterialError) -> Self {
        Self::Material(err)
    }
}

impl From<IslandEconomyError> for EstateError {
    fn from(err: IslandEconomyError) -> Self {
        Self::Economy(err)
    }
}

impl From<MoneyError> for EstateError {
    fn from(err: MoneyError) -> Self {
        Self::Economy(IslandEconomyError::Money(err))
    }
}

/// Pricing and counterparty configuration for settling estate harvests into `IslandEconomy`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EstateMarketSettlement {
    pub enterprise_name: String,
    /// Optional individual buyer; when `None`, the estate's owners pay.
    pub buyer_id: Option<String>,
    pub plant_food_cents_per_kg: f64,
    pub meat_cents_per_kg: f64,
    pub wood_cents_per_kg: f64,
}

/// Result of stepping [`FoodTimberEstate`] and settling outputs into
/// [`MaterialLedger`] and optionally [`IslandEconomy`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EstateSettlementReport {
    pub step: EstateStep,
    pub soil_npp_modifier: f64,
    pub plant_food_settled_kg: f64,
    pub meat_settled_kg: f64,
    #[serde(default)]
    pub milk_settled_kg: f64,
    #[serde(default)]
    pub vegetables_settled_kg: f64,
    pub fish_settled_kg: f64,
    pub wood_settled_kg: f64,
    pub revenue_cents: Cents,
}

/// Summary of one [`FoodTimberEstate::step`] execution.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EstateStep {
    pub dt_s: f64,
    pub milk_kg: f64,
    pub crops_harvested_kg: f64,
    pub meat_produced: Meat,
    pub logs_felled_m3: f64,
    pub logs_felled_carbon_t: f64,
    pub logs_sawn_m3: f64,
    pub sawnwood_m3: f64,
    pub houses_built: u32,
    pub fish_landed_t: f64,
}

/// Conservation check report across food mass, timber volume, timber carbon,
/// and fishery stock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConservationReport {
    pub food_input_kg: f64,
    pub food_accounted_kg: f64,
    pub food_residual_kg: f64,
    pub timber_felled_m3: f64,
    pub timber_accounted_m3: f64,
    pub timber_volume_residual_m3: f64,
    pub timber_felled_carbon_t: f64,
    pub timber_accounted_carbon_t: f64,
    pub timber_carbon_residual_t: f64,
}

/// Where a crop is in its year. Without one it is grown and harvested evenly
/// all year.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CropYear {
    /// How many times faster than over an even year the crop is made now; 0
    /// out of the growing season.
    pub growing: f64,
    /// The same for the work, which goes on all year.
    pub working: f64,
    /// Time left to dig the crop in (s), once it is ready.
    pub digging_left_s: Option<f64>,
    /// Between one harvest and the next planting.
    #[serde(default)]
    pub winter: bool,
    /// Grown and not yet dug.
    pub in_the_ground_kg: f64,
    /// How long the winter is (s), between one crop and the next, when the
    /// ground is dug over.
    pub winter_s: f64,
    /// The part of the ground dug over for the next crop.
    pub dug_over: f64,
    /// The part of its land left fallow this year, because there is enough in
    /// store: it grows nothing and takes no work.
    #[serde(default, skip_serializing_if = "nothing")]
    pub fallow: f64,
}

impl CropYear {
    /// The season as `now` has it, with what is in the ground carried over.
    pub fn becomes(&mut self, now: Self) {
        let winter_begins = self.digging_left_s.is_some() && now.digging_left_s.is_none();
        *self = Self {
            in_the_ground_kg: self.in_the_ground_kg,
            dug_over: if winter_begins { 0.0 } else { self.dug_over },
            fallow: self.fallow,
            ..now
        };
    }

    /// `kg` more, had it been an even year, in `dt_s` of work. Returns what
    /// was dug up meanwhile.
    pub(crate) fn grow_and_dig(&mut self, kg: f64, dt_s: f64) -> f64 {
        // Nothing grows where nobody dug the ground over.
        self.in_the_ground_kg += kg * self.growing * self.dug_over * (1.0 - self.fallow);
        match self.digging_left_s {
            Some(left_s) => {
                let dug = self.in_the_ground_kg * (dt_s / left_s.max(dt_s).max(1.0)).min(1.0);
                self.in_the_ground_kg -= dug;
                dug
            }
            None if self.winter => {
                // What nobody dug up in time rots where it grew.
                self.in_the_ground_kg = 0.0;
                self.dug_over = (self.dug_over + dt_s / self.winter_s.max(1.0)).min(1.0);
                0.0
            }
            None => 0.0,
        }
    }
}

/// Coordinated estate food, livestock, timber, and fishery chains.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoodTimberEstate {
    pub farm: Farm,
    pub livestock: Stock,
    pub plantation: Plantation,
    pub builder: Builder,
    pub fishery: Option<FishStock>,
    pub sawmill_capacity_m3_per_year: f64,
    pub dairy_product_choice: Product,
    pub raw_logs_m3: f64,
    pub raw_logs_carbon_t: f64,
    /// `[ChipsSlabs, Sawdust, Shavings, Shrinkage]` cumulative volume (m³).
    pub sawmill_residues_m3: [f64; 4],
    pub sawmill_residues_carbon_t: f64,
    pub grain_store_kg: BTreeMap<Crop, f64>,
    pub processed_food_kg: BTreeMap<Product, f64>,
    pub processing_loss_kg: f64,
    pub meat_store: Meat,
    pub fish_landed_t: f64,
    pub total_harvested_crop_kg: f64,
    pub total_harvested_milk_kg: f64,
    pub total_felled_m3: f64,
    pub total_felled_carbon_t: f64,
    /// Time the estate has been worked through: only worked time grows,
    /// milks, breeds and fells ([`FoodTimberEstate::step_and_settle`]).
    pub elapsed_s: f64,
    pub next_birth_s: f64,
    /// Hours worked on the farm since the last settled step.
    #[serde(default)]
    pub hours_worked: f64,
    /// How far the farm's work is behind, at most [`CATCH_UP_S`].
    #[serde(default)]
    pub behind_s: f64,
    /// Milk is sold fresh, not made into `dairy_product_choice`, and
    /// vegetables are sold by themselves, not counted with the plant food.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sells_fresh: bool,
    #[serde(default, skip_serializing_if = "nothing")]
    pub fresh_milk_kg: f64,
    #[serde(default, skip_serializing_if = "nothing")]
    pub fresh_vegetables_kg: f64,
    /// Land under grain for the pigs. The estate only counts its work.
    #[serde(default, skip_serializing_if = "nothing")]
    pub feed_ha: f64,
    /// The crops that have a season.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub seasons: BTreeMap<Crop, CropYear>,
}

fn nothing(amount: &f64) -> bool {
    *amount == 0.0
}

impl FoodTimberEstate {
    /// Constructs a minimal-start estate from `config`.
    pub fn minimal_start(
        models: &EnterpriseModels,
        config: MinimalStartConfig,
    ) -> Result<Self, EstateError> {
        if !config.dairy_ha.is_finite()
            || config.dairy_ha < 0.0
            || !config.ewes.is_finite()
            || config.ewes < 0.0
            || !config.cows.is_finite()
            || config.cows < 0.0
            || !config.sows.is_finite()
            || config.sows < 0.0
            || !config.plantation_ha.is_finite()
            || config.plantation_ha < 0.0
            || !config.sawmill_capacity_m3_per_year.is_finite()
            || config.sawmill_capacity_m3_per_year < 0.0
        {
            return Err(EstateError::InvalidInput(
                "initial capacities must be finite and non-negative",
            ));
        }
        for &(_, ha) in &config.crops_ha {
            if !ha.is_finite() || ha < 0.0 {
                return Err(EstateError::InvalidInput(
                    "crop areas must be finite and non-negative",
                ));
            }
        }
        if !DAIRY.contains(&config.dairy_product) {
            return Err(EstateError::InvalidInput(
                "dairy_product must be a dairy product",
            ));
        }

        let fishery = match config.fishery {
            Some((resilience, k_t)) => Some(FishStock::unexploited(resilience, k_t)?),
            None => None,
        };

        let plantation = if config.plantation_ha > 0.0 {
            Plantation::even_aged_classes(&models.forestry, config.plantation_ha)
        } else {
            Plantation::default()
        };

        Ok(Self {
            farm: Farm {
                dairy_ha: config.dairy_ha,
                crops_ha: config.crops_ha,
            },
            livestock: Stock {
                ewes: config.ewes,
                rams: 0.0,
                cows: config.cows,
                calves: Vec::new(),
                sows: config.sows,
                piglets: Vec::new(),
                ..Stock::default()
            },
            plantation,
            builder: Builder::default(),
            fishery,
            sawmill_capacity_m3_per_year: config.sawmill_capacity_m3_per_year,
            dairy_product_choice: config.dairy_product,
            raw_logs_m3: 0.0,
            raw_logs_carbon_t: 0.0,
            sawmill_residues_m3: [0.0; 4],
            sawmill_residues_carbon_t: 0.0,
            grain_store_kg: BTreeMap::new(),
            processed_food_kg: BTreeMap::new(),
            processing_loss_kg: 0.0,
            meat_store: Meat::default(),
            fish_landed_t: 0.0,
            total_harvested_crop_kg: 0.0,
            total_harvested_milk_kg: 0.0,
            total_felled_m3: 0.0,
            total_felled_carbon_t: 0.0,
            elapsed_s: 0.0,
            next_birth_s: YEAR_S,
            hours_worked: 0.0,
            behind_s: 0.0,
            sells_fresh: false,
            fresh_milk_kg: 0.0,
            fresh_vegetables_kg: 0.0,
            feed_ha: 0.0,
            seasons: BTreeMap::new(),
        })
    }

    /// Hours of work the farm takes in a year at its present size, at the
    /// rate it takes them now.
    pub fn hours_per_year(&self, models: &EnterpriseModels) -> f64 {
        let l = &models.labour;
        let head = |young: &[super::livestock::Cohort]| young.iter().map(|c| c.head).sum::<f64>();
        self.farm.dairy_ha * models.farm.dairy_cows_per_ha * l.dairy_cow
            + self
                .farm
                .crops_ha
                .iter()
                .map(|&(crop, ha)| {
                    let pace = self
                        .seasons
                        .get(&crop)
                        .map_or(1.0, |s| s.working * (1.0 - s.fallow));
                    ha * l.crop_ha(crop) * pace
                })
                .sum::<f64>()
            + (self.livestock.ewes + self.livestock.rams) * l.ewe
            + self.livestock.cows * l.beef_cow
            + self.livestock.bulls * l.other_cattle
            + self.feed_ha * l.cereals_ha
            + head(&self.livestock.calves) * l.other_cattle
            + (self.livestock.sows + self.livestock.boars) * l.sow
            + head(&self.livestock.piglets) * l.growing_pig
    }

    /// Book `hours` of work on the farm toward its next step.
    pub fn record_work(&mut self, hours: f64) {
        self.hours_worked += hours;
    }

    /// Hours of farm work waiting to be done now.
    pub fn hours_due(&self, models: &EnterpriseModels) -> f64 {
        (self.behind_s / YEAR_S * self.hours_per_year(models) - self.hours_worked).max(0.0)
    }

    /// Use up the hours worked: how much of the time behind them, now
    /// `dt_s` longer, they cover. Hours past what there was to do are gone.
    fn work_through(&mut self, models: &EnterpriseModels, dt_s: f64) -> f64 {
        let hours = std::mem::take(&mut self.hours_worked);
        let due = self.behind_s + dt_s;
        let per_s = self.hours_per_year(models) / YEAR_S;
        let tended_s = if per_s > 0.0 {
            (hours / per_s).min(due)
        } else {
            due
        };
        self.behind_s = (due - tended_s).min(CATCH_UP_S);
        tended_s
    }

    /// Expands dairy and/or crop area as profits allow.
    pub fn expand_farm(
        &mut self,
        add_dairy_ha: f64,
        add_crops: &[(Crop, f64)],
    ) -> Result<(), EstateError> {
        if !add_dairy_ha.is_finite() || add_dairy_ha < 0.0 {
            return Err(EstateError::InvalidInput(
                "added dairy area must be finite and non-negative",
            ));
        }
        for &(_, ha) in add_crops {
            if !ha.is_finite() || ha < 0.0 {
                return Err(EstateError::InvalidInput(
                    "added crop area must be finite and non-negative",
                ));
            }
        }
        self.farm.dairy_ha += add_dairy_ha;
        for &(crop, add_ha) in add_crops {
            if add_ha == 0.0 {
                continue;
            }
            if let Some((_, existing)) = self.farm.crops_ha.iter_mut().find(|(c, _)| *c == crop) {
                *existing += add_ha;
            } else {
                self.farm.crops_ha.push((crop, add_ha));
            }
        }
        Ok(())
    }

    /// Expands breeding herds/flocks as profits and feed allow.
    pub fn expand_livestock(
        &mut self,
        add_ewes: f64,
        add_cows: f64,
        add_sows: f64,
    ) -> Result<(), EstateError> {
        if !add_ewes.is_finite()
            || add_ewes < 0.0
            || !add_cows.is_finite()
            || add_cows < 0.0
            || !add_sows.is_finite()
            || add_sows < 0.0
        {
            return Err(EstateError::InvalidInput(
                "added breeding stock must be finite and non-negative",
            ));
        }
        self.livestock.ewes += add_ewes;
        self.livestock.cows += add_cows;
        self.livestock.sows += add_sows;
        Ok(())
    }

    /// Plants a new stand of `add_ha` at the current simulation year.
    pub fn expand_plantation(&mut self, add_ha: f64) -> Result<(), EstateError> {
        if !add_ha.is_finite() || add_ha < 0.0 {
            return Err(EstateError::InvalidInput(
                "added plantation area must be finite and non-negative",
            ));
        }
        if add_ha > 0.0 {
            self.plantation.stands.push(Stand {
                area_ha: add_ha,
                planted_year: self.elapsed_s / YEAR_S,
            });
        }
        Ok(())
    }

    /// Expands annual sawmill throughput capacity (m³ roundwood / year).
    pub fn expand_sawmill(&mut self, add_m3_per_year: f64) -> Result<(), EstateError> {
        if !add_m3_per_year.is_finite() || add_m3_per_year < 0.0 {
            return Err(EstateError::InvalidInput(
                "added sawmill capacity must be finite and non-negative",
            ));
        }
        self.sawmill_capacity_m3_per_year += add_m3_per_year;
        Ok(())
    }

    /// Advances all chains by `dt_s` seconds of fully worked time. This is
    /// the chain's arithmetic alone; the island uses
    /// [`FoodTimberEstate::step_and_settle`], which needs work and land.
    pub fn step(
        &mut self,
        models: &EnterpriseModels,
        dt_s: f64,
        fish_wanted_t: f64,
    ) -> Result<EstateStep, EstateError> {
        let (step, _) = self.step_internal(models, dt_s, dt_s, fish_wanted_t, 1.0)?;
        Ok(step)
    }

    /// Advances all chains deterministically by `dt_s` seconds, scaling primary
    /// farm crop and milk productivity by `soil_npp_modifier` in `[0.0, 1.0]`.
    pub fn step_with_soil_modifier(
        &mut self,
        models: &EnterpriseModels,
        dt_s: f64,
        fish_wanted_t: f64,
        soil_npp_modifier: f64,
    ) -> Result<EstateStep, EstateError> {
        let (step, _) = self.step_internal(models, dt_s, dt_s, fish_wanted_t, soil_npp_modifier)?;
        Ok(step)
    }

    /// Atomically advance [`FoodTimberEstate`], settle newly produced `PlantFood`,
    /// `Meat` (livestock + landed fish), and `Wood` into `materials` and `ledger`,
    /// verify estate conservation, and optionally settle market proceeds in
    /// `IslandEconomy`.
    ///
    /// The farm gets only as far as the hours booked with
    /// [`FoodTimberEstate::record_work`] take it, and what it yields leaves
    /// the living biomass of `land`. If the land does not hold that much,
    /// nothing is harvested and the work is lost.
    #[allow(clippy::too_many_arguments)]
    pub fn step_and_settle(
        &mut self,
        models: &EnterpriseModels,
        dt_s: f64,
        fish_wanted_t: f64,
        soil_npp_modifier: f64,
        land: EstateLand<'_>,
        materials: &mut MaterialLedger,
        ledger: &mut Ledger,
        market: Option<(&mut IslandEconomy, u64, &EstateMarketSettlement)>,
    ) -> Result<EstateSettlementReport, EstateError> {
        let EstateLand {
            ecology,
            cell,
            cell_area_m2,
        } = land;
        let standing = *ecology.biomass_kgc_m2.get(cell.0, cell.1);
        let settled = self.settle(
            models,
            dt_s,
            fish_wanted_t,
            soil_npp_modifier,
            EstateLand {
                ecology: &mut *ecology,
                cell,
                cell_area_m2,
            },
            materials,
            ledger,
            market,
        );
        if settled.is_err() {
            *ecology.biomass_kgc_m2.get_mut(cell.0, cell.1) = standing;
        }
        settled
    }

    #[allow(clippy::too_many_arguments)]
    fn settle(
        &mut self,
        models: &EnterpriseModels,
        dt_s: f64,
        fish_wanted_t: f64,
        soil_npp_modifier: f64,
        land: EstateLand<'_>,
        materials: &mut MaterialLedger,
        ledger: &mut Ledger,
        market: Option<(&mut IslandEconomy, u64, &EstateMarketSettlement)>,
    ) -> Result<EstateSettlementReport, EstateError> {
        if let Some((economy, _, cfg)) = market.as_ref() {
            if !cfg.plant_food_cents_per_kg.is_finite()
                || cfg.plant_food_cents_per_kg < 0.0
                || !cfg.meat_cents_per_kg.is_finite()
                || cfg.meat_cents_per_kg < 0.0
                || !cfg.wood_cents_per_kg.is_finite()
                || cfg.wood_cents_per_kg < 0.0
            {
                return Err(EstateError::InvalidInput(
                    "settlement prices must be finite and non-negative",
                ));
            }
            if economy.enterprise(&cfg.enterprise_name).is_none() {
                return Err(EstateError::Economy(IslandEconomyError::UnknownEnterprise(
                    cfg.enterprise_name.clone(),
                )));
            }
        }

        if !dt_s.is_finite() || dt_s < 0.0 || !self.hours_worked.is_finite() {
            return Err(EstateError::InvalidInput(
                "dt_s and hours worked must be finite and non-negative",
            ));
        }
        let mut worked = self.clone();
        let tended_s = worked.work_through(models, dt_s);
        let run = |tended_s: f64| {
            let mut estate = worked.clone();
            let (step, plant_kg) =
                estate.step_internal(models, tended_s, dt_s, fish_wanted_t, soil_npp_modifier)?;
            let meat = &step.meat_produced;
            let kgc = plant_kg * composition(Material::PlantFood).carbon_per_kg
                + (meat.lamb_kg + meat.beef_kg + meat.pork_kg)
                    * composition(Material::Meat).carbon_per_kg
                + (estate.fresh_milk_kg - worked.fresh_milk_kg)
                    * composition(Material::Milk).carbon_per_kg
                + (estate.fresh_vegetables_kg - worked.fresh_vegetables_kg)
                    * composition(Material::Vegetables).carbon_per_kg
                + step.logs_felled_carbon_t * 1_000.0;
            Ok::<_, EstateError>((estate, step, plant_kg, kgc))
        };
        let held_kgc =
            *land.ecology.biomass_kgc_m2.get(land.cell.0, land.cell.1) * land.cell_area_m2;
        let mut ran = run(tended_s)?;
        if ran.3 > held_kgc {
            ran = run(0.0)?;
        }
        let (next_estate, step, plant_food_settled_kg, _) = ran;
        next_estate.verify_conservation(models)?;

        let mut next_materials = materials.clone();
        let mut next_ledger = ledger.clone();
        if plant_food_settled_kg > 0.0 {
            next_materials.gather_biotic(
                Material::PlantFood,
                plant_food_settled_kg,
                land.ecology,
                land.cell,
                land.cell_area_m2,
                &mut next_ledger,
            )?;
        }
        let vegetables_settled_kg = next_estate.fresh_vegetables_kg - self.fresh_vegetables_kg;
        if vegetables_settled_kg > 0.0 {
            next_materials.gather_biotic(
                Material::Vegetables,
                vegetables_settled_kg,
                land.ecology,
                land.cell,
                land.cell_area_m2,
                &mut next_ledger,
            )?;
        }
        let livestock_meat_kg =
            step.meat_produced.lamb_kg + step.meat_produced.beef_kg + step.meat_produced.pork_kg;
        if livestock_meat_kg > 0.0 {
            next_materials.slaughter_farmed(
                livestock_meat_kg,
                land.ecology,
                land.cell,
                land.cell_area_m2,
                &mut next_ledger,
            )?;
        }
        let milk_settled_kg = next_estate.fresh_milk_kg - self.fresh_milk_kg;
        if milk_settled_kg > 0.0 {
            next_materials.milk_farmed(
                milk_settled_kg,
                land.ecology,
                land.cell,
                land.cell_area_m2,
                &mut next_ledger,
            )?;
        }
        let fish_settled_kg = step.fish_landed_t * 1_000.0;
        if fish_settled_kg > 0.0 {
            next_materials.land_fish(fish_settled_kg, &mut next_ledger)?;
        }
        let meat_settled_kg = livestock_meat_kg + fish_settled_kg;
        let wood_kgc = step.logs_felled_carbon_t * 1_000.0;
        let wood_settled_kg = if wood_kgc > 0.0 {
            let standing = land
                .ecology
                .biomass_kgc_m2
                .get_mut(land.cell.0, land.cell.1);
            *standing = (*standing - wood_kgc / land.cell_area_m2).max(0.0);
            next_materials.receive_felled_wood(wood_kgc, &mut next_ledger)
        } else {
            0.0
        };

        let revenue_cents = if let Some((economy, at_s, cfg)) = market {
            let food_cents = (plant_food_settled_kg * cfg.plant_food_cents_per_kg).round() as Cents;
            let meat_cents = (meat_settled_kg * cfg.meat_cents_per_kg).round() as Cents;
            let wood_cents = (wood_settled_kg * cfg.wood_cents_per_kg).round() as Cents;
            let total_cents = food_cents
                .checked_add(meat_cents)
                .and_then(|v| v.checked_add(wood_cents))
                .ok_or(EstateError::InvalidInput("settlement revenue overflow"))?;
            if total_cents > 0 {
                let seller = economy
                    .enterprise(&cfg.enterprise_name)
                    .expect("checked above")
                    .holder();
                let shares: Vec<(Holder, Cents)> = match cfg.buyer_id.as_deref() {
                    Some(buyer_id) => vec![(Holder::Person(buyer_id.to_string()), total_cents)],
                    None => split_by_share(total_cents, &economy.owners),
                };
                for (payer, share) in &shares {
                    let held = economy.ledger.balance(payer);
                    if held < *share {
                        return Err(EstateError::Economy(IslandEconomyError::Money(
                            MoneyError::Insufficient {
                                holder: payer.clone(),
                                held,
                                asked: *share,
                            },
                        )));
                    }
                }
                for (payer, share) in &shares {
                    if *share > 0 {
                        economy
                            .ledger
                            .transfer(at_s, payer, &seller, *share, "estate harvest")?;
                    }
                }
                if let Some(ent) = economy
                    .enterprises
                    .iter_mut()
                    .find(|e| e.name == cfg.enterprise_name)
                {
                    ent.book_income(total_cents);
                }
                economy.ledger.audit()?;
            }
            total_cents
        } else {
            0
        };

        *self = next_estate;
        *materials = next_materials;
        *ledger = next_ledger;

        Ok(EstateSettlementReport {
            step,
            soil_npp_modifier,
            plant_food_settled_kg,
            meat_settled_kg,
            milk_settled_kg,
            vegetables_settled_kg,
            fish_settled_kg,
            wood_settled_kg,
            revenue_cents,
        })
    }

    fn step_internal(
        &mut self,
        models: &EnterpriseModels,
        dt_s: f64,
        sea_dt_s: f64,
        fish_wanted_t: f64,
        soil_npp_modifier: f64,
    ) -> Result<(EstateStep, f64), EstateError> {
        if !dt_s.is_finite() || dt_s < 0.0 {
            return Err(EstateError::InvalidInput(
                "dt_s must be finite and non-negative",
            ));
        }
        if !fish_wanted_t.is_finite() || fish_wanted_t < 0.0 {
            return Err(EstateError::InvalidInput(
                "fish_wanted_t must be finite and non-negative",
            ));
        }
        if !soil_npp_modifier.is_finite() || !(0.0..=1.0).contains(&soil_npp_modifier) {
            return Err(EstateError::InvalidInput(
                "soil_npp_modifier must be finite and within [0, 1]",
            ));
        }

        // Validate fishery step first so an error leaves the estate untouched.
        let fish_catch_t = if let Some(stock) = &mut self.fishery {
            stock.fish(&models.fishery, fish_wanted_t, sea_dt_s)?
        } else {
            0.0
        };
        self.fish_landed_t += fish_catch_t;

        let next_s = self.elapsed_s + dt_s;
        let fraction_year = dt_s / YEAR_S;

        // 1. Farm harvest & first-stage food processing (modulated by soil nutrients).
        let mut harvest = self
            .farm
            .produce(&models.farm, fraction_year * soil_npp_modifier);
        // Cows make no milk out of grass they have not had.
        if let Some(order) = self.livestock.order {
            harvest.milk_kg *= 1.0 - order.short_of_grass.clamp(0.0, 1.0);
        }
        let mut crops_harvested_kg = 0.0;
        let mut plant_food_net_kg = 0.0;
        for (crop, kg) in harvest.crops_kg {
            let kg = match self.seasons.get_mut(&crop) {
                Some(year) => year.grow_and_dig(kg, dt_s),
                None => kg,
            };
            crops_harvested_kg += kg;
            self.total_harvested_crop_kg += kg;
            if self.sells_fresh && matches!(crop, Crop::Onions | Crop::Pumpkins) {
                self.fresh_vegetables_kg += kg;
                continue;
            }
            let milled = models.processing.mill(crop, kg);
            if milled.is_empty() {
                *self.grain_store_kg.entry(crop).or_insert(0.0) += kg;
                plant_food_net_kg += kg;
            } else {
                let mut milled_sum = 0.0;
                for (product, out_kg) in milled {
                    milled_sum += out_kg;
                    *self.processed_food_kg.entry(product).or_insert(0.0) += out_kg;
                }
                plant_food_net_kg += milled_sum;
                self.processing_loss_kg += (kg - milled_sum).max(0.0);
            }
        }
        self.total_harvested_milk_kg += harvest.milk_kg;
        if self.sells_fresh {
            self.fresh_milk_kg += harvest.milk_kg;
        } else {
            let dairy_out_kg = models
                .processing
                .dairy(self.dairy_product_choice, harvest.milk_kg);
            *self
                .processed_food_kg
                .entry(self.dairy_product_choice)
                .or_insert(0.0) += dairy_out_kg;
            plant_food_net_kg += dairy_out_kg;
            self.processing_loss_kg += (harvest.milk_kg - dairy_out_kg).max(0.0);
        }

        // 2. Livestock farrowing, seasonal births, and finishing.
        self.livestock.farrow(&models.livestock, dt_s, next_s);
        let mut meat_produced = Meat::default();
        while next_s + 1e-9 >= self.next_birth_s {
            let born_meat = self
                .livestock
                .birth_season(&models.livestock, self.next_birth_s);
            meat_produced.lamb_kg += born_meat.lamb_kg;
            meat_produced.beef_kg += born_meat.beef_kg;
            meat_produced.pork_kg += born_meat.pork_kg;
            self.next_birth_s += YEAR_S;
        }
        let finished = self.livestock.finish(&models.livestock, next_s);
        meat_produced.lamb_kg += finished.lamb_kg;
        meat_produced.beef_kg += finished.beef_kg;
        meat_produced.pork_kg += finished.pork_kg;
        self.meat_store.lamb_kg += meat_produced.lamb_kg;
        self.meat_store.beef_kg += meat_produced.beef_kg;
        self.meat_store.pork_kg += meat_produced.pork_kg;

        // 3. Forestry clearfell, capacity-bounded sawmilling, and building.
        let logs_felled_m3 = self.plantation.clearfell(&models.forestry, next_s / YEAR_S);
        let logs_felled_carbon_t = logs_felled_m3 * models.forestry.carbon_t_per_m3();
        self.raw_logs_m3 += logs_felled_m3;
        self.raw_logs_carbon_t += logs_felled_carbon_t;
        self.total_felled_m3 += logs_felled_m3;
        self.total_felled_carbon_t += logs_felled_carbon_t;

        let max_saw_m3 = self.sawmill_capacity_m3_per_year * fraction_year;
        let logs_sawn_m3 = self.raw_logs_m3.min(max_saw_m3);
        let mut sawnwood_m3 = 0.0;
        let mut houses_built = 0;
        if logs_sawn_m3 > 0.0 && self.raw_logs_m3 > 0.0 {
            let saw_carbon_t = if logs_sawn_m3 == self.raw_logs_m3 {
                let c = self.raw_logs_carbon_t;
                self.raw_logs_m3 = 0.0;
                self.raw_logs_carbon_t = 0.0;
                c
            } else {
                let frac = logs_sawn_m3 / self.raw_logs_m3;
                let c = self.raw_logs_carbon_t * frac;
                self.raw_logs_m3 -= logs_sawn_m3;
                self.raw_logs_carbon_t -= c;
                c
            };
            let out_m3 = models.sawmill.saw(logs_sawn_m3);
            let out_c = models.sawmill.carbon(saw_carbon_t);
            sawnwood_m3 = out_m3[0];
            self.builder.receive(out_m3[0], out_c[0]);
            houses_built = self.builder.build(&models.house);
            for (slot, vol) in self.sawmill_residues_m3.iter_mut().zip(&out_m3[1..5]) {
                *slot += *vol;
            }
            self.sawmill_residues_carbon_t += out_c[1..5].iter().sum::<f64>();
        }

        self.elapsed_s = next_s;

        Ok((
            EstateStep {
                dt_s,
                milk_kg: harvest.milk_kg,
                crops_harvested_kg,
                meat_produced,
                logs_felled_m3,
                logs_felled_carbon_t,
                logs_sawn_m3,
                sawnwood_m3,
                houses_built,
                fish_landed_t: fish_catch_t,
            },
            plant_food_net_kg,
        ))
    }

    /// Verifies strict food mass, timber volume, timber carbon, and fishery
    /// conservation across all estate stores.
    pub fn verify_conservation(
        &self,
        models: &EnterpriseModels,
    ) -> Result<ConservationReport, EstateError> {
        let food_input_kg = self.total_harvested_crop_kg + self.total_harvested_milk_kg;
        let food_accounted_kg = self.grain_store_kg.values().sum::<f64>()
            + self.processed_food_kg.values().sum::<f64>()
            + self.processing_loss_kg
            + self.fresh_milk_kg
            + self.fresh_vegetables_kg;
        let food_residual_kg = (food_accounted_kg - food_input_kg).abs();
        if food_residual_kg > 1e-7 * food_input_kg.max(1.0) {
            return Err(EstateError::ConservationViolation(format!(
                "food mass mismatch: input {food_input_kg} kg vs accounted {food_accounted_kg} kg"
            )));
        }

        let timber_felled_m3 = self.total_felled_m3;
        let sawn_used_m3 =
            self.builder.timber_m3 + (self.builder.houses as f64) * models.house.wall_framing_m3();
        let timber_accounted_m3 =
            self.raw_logs_m3 + sawn_used_m3 + self.sawmill_residues_m3.iter().sum::<f64>();
        let timber_volume_residual_m3 = (timber_accounted_m3 - timber_felled_m3).abs();
        if timber_volume_residual_m3 > 1e-7 * timber_felled_m3.max(1.0) {
            return Err(EstateError::ConservationViolation(format!(
                "timber volume mismatch: felled {timber_felled_m3} m³ vs accounted {timber_accounted_m3} m³"
            )));
        }

        let timber_felled_carbon_t = self.total_felled_carbon_t;
        let timber_accounted_carbon_t = self.raw_logs_carbon_t
            + self.sawmill_residues_carbon_t
            + self.builder.timber_carbon_t
            + self.builder.houses_carbon_t;
        let timber_carbon_residual_t = (timber_accounted_carbon_t - timber_felled_carbon_t).abs();
        if timber_carbon_residual_t > 1e-7 * timber_felled_carbon_t.max(1.0) {
            return Err(EstateError::ConservationViolation(format!(
                "timber carbon mismatch: felled {timber_felled_carbon_t} t C vs accounted {timber_accounted_carbon_t} t C"
            )));
        }

        if let Some(stock) = &self.fishery {
            if (self.fish_landed_t - stock.landed_t).abs() > 1e-9 * stock.landed_t.max(1.0) {
                return Err(EstateError::ConservationViolation(format!(
                    "fishery landed mismatch: estate {} t vs stock {} t",
                    self.fish_landed_t, stock.landed_t
                )));
            }
            if stock.biomass_t < 0.0 || stock.biomass_t > stock.k_t {
                return Err(EstateError::ConservationViolation(
                    "fishery biomass outside [0, k_t]".into(),
                ));
            }
        }

        Ok(ConservationReport {
            food_input_kg,
            food_accounted_kg,
            food_residual_kg,
            timber_felled_m3,
            timber_accounted_m3,
            timber_volume_residual_m3,
            timber_felled_carbon_t,
            timber_accounted_carbon_t,
            timber_carbon_residual_t,
        })
    }
}
