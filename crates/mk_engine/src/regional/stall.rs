//! The town's stall: potatoes and lamb for wages.
//!
//! Gem-D and Gem-K's Gem Estate Farm grows potatoes by hand on the town's
//! own cell and sells them from a stall with an honesty box, so nobody has
//! to stand behind it. Potatoes come first because the island counts plant
//! food at 75% water, close to a potato; a kilogram of flour is not.
//!
//! - **Growing** is [`FoodTimberEstate`] with nothing but potatoes in it: the
//!   crop gets only as far as the grower's paid hours take it, and leaves the
//!   living biomass of the town's cell. Yield, seed kept back and hours are
//!   those of smallholders who work by hand (`hand_grown_potatoes`).
//! - **The flock** grazes the same cell: the smallest closed flock that keeps
//!   clear of inbreeding (`minimum_breeding_flock`), on the daily feed of a
//!   ewe through her year (`sheep_dm_intake_by_stage`). What it eats leaves
//!   the cell's plants; half is dung and the rest is breathed out. Once a
//!   year the lambs not kept for the flock are killed and go on the stall.
//!   Its hours are the grower's, with the garden's.
//! - **Stock** is `Material::PlantFood` in the island's one ledger, held by
//!   the farm, then by whoever bought it (`SocietyState::holdings`). What
//!   nobody holds is the founders' pantry, as before.
//! - **Buying** takes a shopping trip's time and is paid at Stats NZ's
//!   average retail prices. Shoppers buy potatoes, and lamb for one of the
//!   days they shop for when they can spare the money or the potatoes have
//!   run out. A household eats from whatever any of its living
//!   members has bought.
//!
//! The harvest is spread evenly over the year. Potatoes go bad slowly on the
//! stall, in larders and in the pantry (`potatoes_lost_in_store`); lamb does
//! not.

use std::collections::{BTreeMap, BTreeSet};

use mk_core::flux::{FluxEntry, FluxKind, Ledger, Reservoir};
use mk_core::human::HumanStatus;
use mk_island::DomainLevel;
use serde::{Deserialize, Serialize};

use super::ecology::RegionalEcologyState;
use super::economy::money::{Cents, Holder, CENTS_PER_DOLLAR};
use super::embodiment::{CognitionProvider, MINIMUM_ADULT_CONSENT_AGE_YEARS};
use super::fauna::FAECES_FRACTION;
use super::industry::farm::{Crop, CROPS};
use super::industry::food_processing::Product;
use super::industry::food_timber_estate::{
    EnterpriseModels, EstateLand, FoodTimberEstate, MinimalStartConfig,
};
use super::labour::{LabourBody, LabourError};
use super::life::{mother_of, ForageTrip, IslandLife, IslandLifeError};
use super::materials::{composition, Material};
use super::town::{self, Opening};
use crate::conservation::O2_PER_CARBON;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// What one grower digs, plants and lifts by hand (ha). A choice: the hours
/// it takes fill most of a working year.
const HA_PER_GROWER: f64 = 1.0;

/// How much more the farm is laid out to grow than everybody would eat on
/// quiet days, for hard work, what goes bad and a poor spell. A choice.
const TO_SPARE: f64 = 1.25;

/// Hours of garden work that must be waiting before the grower goes in for
/// it. Once at it they finish what there is. A choice.
const WORTH_GOING_FOR_H: f64 = 1.0;

/// Days of food a household's shopper brings home. A choice.
const SHOPPING_DAYS: f64 = 3.0;

/// The least anyone buys: about one potato (kg). A choice.
const SMALLEST_SALE_KG: f64 = 0.2;

/// Less food than this in a larder or the pantry is crumbs and rounding.
const CRUMBS_KG: f64 = 1.0e-3;
const PANTRY_ROUNDING_KG: f64 = 1.0e-6;

/// The garden's harvest is brought in once an hour.
const GARDEN_STEP_S: u64 = 3_600;

/// What is kept in a town larder, in the order it is eaten.
const FOODS: [Material; 2] = [Material::Meat, Material::PlantFood];

const HOURS_PER_MAN_DAY: f64 = 8.0;

const HOURS_PER_MONTH: f64 = 365.25 / 12.0 * 24.0;

/// The stages of a ewe's year, taken to be equally long.
const EWES_YEAR: [&str; 5] = [
    "ewe_mating",
    "ewe_mid_pregnancy_maintenance",
    "ewe_6_weeks_pre_lamb",
    "ewes_and_lambs",
    "ewe_summer_maintenance",
];

/// The potato garden and its books of work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stall {
    pub garden: FoodTimberEstate,
}

/// What the garden yields and the stall charges.
#[derive(Debug, Clone, PartialEq)]
pub struct StallModels {
    pub garden: EnterpriseModels,
    pub cents_per_kg: f64,
    pub lamb_cents_per_kg: f64,
    pub ewes: f64,
    pub rams: f64,
    /// Dry matter one of the flock eats in a day (kg).
    pub sheep_kg_dm_per_day: f64,
    pub shopping_s: f64,
    /// The part of the potatoes in store that goes bad in an hour.
    pub going_bad_per_h: f64,
}

impl StallModels {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let central = |key: &str| {
            library
                .item(ReferenceDomain::Industry, key)
                .and_then(|i| i.central())
                .ok_or_else(|| format!("industry/{key} is missing"))
        };
        let by_hand = |row: &str| {
            library
                .item(ReferenceDomain::Industry, "hand_grown_potatoes")
                .and_then(|i| i.table())
                .and_then(|t| t.get(row, "per_ha"))
                .ok_or_else(|| format!("industry/hand_grown_potatoes/{row} is missing"))
        };
        let cell = |key: &str, row: &str, column: &str| {
            library
                .item(ReferenceDomain::Industry, key)
                .and_then(|i| i.table())
                .and_then(|t| t.get(row, column))
                .ok_or_else(|| format!("industry/{key}/{row}/{column} is missing"))
        };
        let mut sheep_kg_dm_per_day = 0.0;
        for stage in EWES_YEAR {
            sheep_kg_dm_per_day +=
                cell("sheep_dm_intake_by_stage", stage, "kg_dm_per_day")? / EWES_YEAR.len() as f64;
        }
        let mut garden = EnterpriseModels::from_reference(library).map_err(|e| e.to_string())?;
        let potatoes = CROPS
            .iter()
            .position(|c| *c == Crop::Potatoes)
            .expect("potatoes are a crop");
        // Next year's seed goes back in the ground.
        garden.farm.crop_kg_per_ha[potatoes] = by_hand("yield_kg")? - by_hand("seed_kg")?;
        garden.labour.potatoes_ha = by_hand("labour_man_days")? * HOURS_PER_MAN_DAY;
        let lost = cell("potatoes_lost_in_store", "lost", "value")?;
        let months = cell("potatoes_lost_in_store", "months", "value")?;
        Ok(Self {
            garden,
            cents_per_kg: central("potatoes_retail_nz_2026_06")? * CENTS_PER_DOLLAR as f64,
            lamb_cents_per_kg: central("lamb_retail_nz_2026_06")? * CENTS_PER_DOLLAR as f64,
            ewes: cell("minimum_breeding_flock", "females", "head")?,
            rams: cell("minimum_breeding_flock", "males", "head")?,
            sheep_kg_dm_per_day,
            shopping_s: central("grocery_shopping_minutes_per_trip")? * 60.0,
            going_bad_per_h: -(1.0 - lost).ln() / (months * HOURS_PER_MONTH),
        })
    }
}

impl StallModels {
    /// How many growers it takes to feed `mouths`, each needing `day_kgc` of
    /// food a day (kg C; owner, 2026-12-31: the farm feeds the island).
    pub fn growers_for(&self, mouths: usize, day_kgc: f64) -> u32 {
        let potatoes = CROPS
            .iter()
            .position(|c| *c == Crop::Potatoes)
            .expect("potatoes are a crop");
        let grown_kgc = HA_PER_GROWER
            * self.garden.farm.crop_kg_per_ha[potatoes]
            * composition(Material::PlantFood).carbon_per_kg;
        let eaten_kgc = mouths as f64 * day_kgc * 365.25;
        (TO_SPARE * eaten_kgc / grown_kgc).ceil().max(1.0) as u32
    }
}

/// The farm's jobs: a supervisor, and its growers.
pub fn openings(growers: u32) -> Vec<Opening> {
    let farm = |role: &str, staff| Opening {
        enterprise: town::ESTATE_FARM.to_string(),
        role: role.to_string(),
        staff,
    };
    vec![farm(town::SUPERVISOR, 1), farm("grower", growers)]
}

/// `eaten_kgc` of a cell's plants go through a flock: out as dung, and into
/// the air. The carbon of the meat is taken separately, when it is made.
fn graze(
    ecology: &mut RegionalEcologyState,
    cell: (usize, usize),
    cell_area_m2: f64,
    eaten_kgc: f64,
    ledger: &mut Ledger,
) {
    let standing = ecology.biomass_kgc_m2.get_mut(cell.0, cell.1);
    let eaten_kgc = eaten_kgc.min(*standing * cell_area_m2);
    if eaten_kgc.is_nan() || eaten_kgc <= 0.0 {
        return;
    }
    *standing = (*standing - eaten_kgc / cell_area_m2).max(0.0);
    let dung_kgc = eaten_kgc * FAECES_FRACTION;
    let breathed_kgc = eaten_kgc - dung_kgc;
    for (from, to, kg, kind) in [
        (
            Reservoir::BiomassCarbon,
            Reservoir::DetritusCarbon,
            dung_kgc,
            FluxKind::Carbon,
        ),
        (
            Reservoir::BiomassCarbon,
            Reservoir::AtmosCO2,
            breathed_kgc,
            FluxKind::Carbon,
        ),
        (
            Reservoir::AtmosO2,
            Reservoir::AtmosCO2,
            breathed_kgc * O2_PER_CARBON,
            FluxKind::Oxygen,
        ),
    ] {
        ledger.push(FluxEntry::new(from, to, kg, kind));
    }
}

fn missing(what: String) -> IslandLifeError {
    IslandLifeError::Labour(LabourError::MissingReference(what))
}

impl IslandLife {
    /// Break in the estate's garden, as much as `growers` can work.
    pub(super) fn open_stall(
        &mut self,
        models: StallModels,
        growers: u32,
    ) -> Result<(), IslandLifeError> {
        let mut garden = FoodTimberEstate::minimal_start(
            &models.garden,
            MinimalStartConfig {
                dairy_ha: 0.0,
                crops_ha: vec![(Crop::Potatoes, f64::from(growers) * HA_PER_GROWER)],
                ewes: models.ewes,
                cows: 0.0,
                sows: 0.0,
                plantation_ha: 0.0,
                sawmill_capacity_m3_per_year: 0.0,
                dairy_product: Product::Butter,
                fishery: None,
            },
        )
        .map_err(IslandLifeError::FoodTimber)?;
        garden.livestock.rams = models.rams;
        self.stall = Some(Stall { garden });
        self.stall_models = Some(models);
        Ok(())
    }

    /// The models of a stall that came out of a save.
    pub(super) fn load_stall_models(&mut self) -> Result<(), IslandLifeError> {
        if self.stall.is_some() && self.stall_models.is_none() {
            self.stall_models =
                Some(StallModels::from_reference(self.labour.library()).map_err(missing)?);
        }
        Ok(())
    }

    /// Whether `id` works in the garden and there is nothing in it worth
    /// their while now.
    pub(super) fn garden_is_tended(&self, id: &str) -> bool {
        let (Some(stall), Some(models), Some(farm)) = (
            self.stall.as_ref(),
            self.stall_models.as_ref(),
            self.money
                .as_ref()
                .and_then(|m| m.enterprise(town::ESTATE_FARM)),
        ) else {
            return false;
        };
        if !farm.staff.iter().any(|s| s.person == id) {
            return false;
        }
        let at_it = self
            .humans
            .registry
            .get_human(id)
            .is_some_and(|h| h.economy_action.kind == crate::humans::ActionKind::Work);
        let due_h = stall.garden.hours_due(&models.garden);
        if at_it {
            due_h <= 0.0
        } else {
            due_h < WORTH_GOING_FOR_H
        }
    }

    /// How far the soil's nutrients let `cell` grow, 0 to 1.
    pub(super) fn soil_growth_modifier(&self, cell: (usize, usize)) -> f64 {
        let index = cell.0 * self.domain.cols(DomainLevel::Medium) + cell.1;
        self.soil_nutrients
            .as_ref()
            .zip(self.ecology.soil.as_ref())
            .filter(|(nutrients, soil)| {
                index < soil.pools.len() && nutrients.reference_soc_kgc_m2.len() == soil.pools.len()
            })
            .map_or(1.0, |(nutrients, soil)| {
                nutrients.npp_nutrient_modifier(soil, index)
            })
    }

    /// Once an hour, bring in what the garden's worked hours have grown and
    /// put it on the stall.
    pub(super) fn garden_step(&mut self, dt_s: u64) -> Result<(), IslandLifeError> {
        let hours =
            self.sim_time_s / GARDEN_STEP_S - self.sim_time_s.saturating_sub(dt_s) / GARDEN_STEP_S;
        let Some(cell) = self
            .farm_cell()
            .filter(|_| hours > 0 && self.stall.is_some() && self.stall_models.is_some())
        else {
            return Ok(());
        };
        let soil_modifier = self.soil_growth_modifier(cell);
        let cell_area_m2 = self.domain.cell_area_m2(DomainLevel::Medium);
        let mut brought_in = Ok((0.0, 0.0));
        self.audited(|life, ledger| {
            let (Some(stall), Some(models)) = (life.stall.as_mut(), life.stall_models.as_ref())
            else {
                return;
            };
            // The flock eats whether or not anyone is there to see to it.
            let flock = stall.garden.livestock.ewes + stall.garden.livestock.rams;
            let feed = composition(Material::PlantFood);
            let eaten_kgc = flock * models.sheep_kg_dm_per_day * hours as f64 / 24.0
                * feed.carbon_per_kg
                / (1.0 - feed.water_per_kg);
            graze(&mut life.ecology, cell, cell_area_m2, eaten_kgc, ledger);
            brought_in = stall
                .garden
                .step_and_settle(
                    &models.garden,
                    (hours * GARDEN_STEP_S) as f64,
                    0.0,
                    soil_modifier,
                    EstateLand {
                        ecology: &mut life.ecology,
                        cell,
                        cell_area_m2,
                    },
                    &mut life.materials,
                    ledger,
                    None,
                )
                .map(|report| (report.plant_food_settled_kg, report.meat_settled_kg));
        })?;
        let (potatoes_kg, lamb_kg) = brought_in.map_err(IslandLifeError::FoodTimber)?;
        self.society
            .credit_holding(town::ESTATE_FARM, Material::PlantFood, potatoes_kg);
        self.society
            .credit_holding(town::ESTATE_FARM, Material::Meat, lamb_kg);
        self.potatoes_gone_bad(hours).map(|_| ())
    }

    /// `hours` of the potatoes going bad, wherever they are kept. The
    /// pantry's gathered food goes at the same rate. Returns how much was
    /// thrown out (kg).
    pub fn potatoes_gone_bad(&mut self, hours: u64) -> Result<f64, IslandLifeError> {
        let Some(models) = self.stall_models.as_ref() else {
            return Ok(0.0);
        };
        let fraction = 1.0 - (-models.going_bad_per_h * hours as f64).exp();
        let pantry_kg = self.pantry_kg() * fraction;
        let gone_kg = pantry_kg
            + self
                .society
                .lose_share_of_holdings(Material::PlantFood, fraction);
        if gone_kg <= 0.0 {
            return Ok(0.0);
        }
        let mut thrown_out = Ok(());
        self.audited(|life, ledger| {
            thrown_out = life
                .materials
                .throw_out(Material::PlantFood, gone_kg, ledger);
        })?;
        thrown_out.map_err(|e| IslandLifeError::Audit(e.to_string()))?;
        Ok(gone_kg)
    }

    /// The founders' pantry: the plant food nobody else holds (kg).
    pub(super) fn pantry_kg(&self) -> f64 {
        let kg = self.materials.stock_kg(Material::PlantFood)
            - self.society.total_attributed_kg(Material::PlantFood);
        if kg > PANTRY_ROUNDING_KG {
            kg
        } else {
            0.0
        }
    }

    /// Lamb on the stall (kg).
    pub fn stall_lamb_kg(&self) -> f64 {
        self.society.holding(town::ESTATE_FARM, Material::Meat)
    }

    /// Potatoes on the stall (kg).
    pub fn stall_kg(&self) -> f64 {
        self.society.holding(town::ESTATE_FARM, Material::PlantFood)
    }

    /// The town household `id` belongs to: the one they moved to, their own
    /// from the founding, or their mother's. The founders' house has none.
    pub(super) fn town_household(&self, id: &str) -> Option<String> {
        let mut id = id.to_string();
        let mut seen = BTreeSet::new();
        while seen.insert(id.clone()) {
            if let Some(home) = self.housing.as_ref().and_then(|h| h.moved.get(&id)) {
                return Some(home.clone());
            }
            if let Some(household) = town::household_of(&id) {
                return Some(household.to_string());
            }
            id = mother_of(self.humans.registry.get_human(&id)?)?;
        }
        None
    }

    fn living(&self) -> impl Iterator<Item = &str> {
        self.humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, HumanStatus::Alive))
            .map(|h| h.agent_id())
    }

    fn has_food_at_home(&self, id: &str) -> bool {
        FOODS
            .iter()
            .any(|food| self.society.holding(id, *food) >= CRUMBS_KG)
    }

    /// Whose food `id` eats at home in the town, and which: their own, or
    /// that of someone living in the same household, meat first.
    pub(super) fn larder_for(&self, id: &str) -> Option<(String, Material)> {
        let household = self.town_household(id);
        FOODS.iter().find_map(|food| {
            let has = |id: &str| self.society.holding(id, *food) >= CRUMBS_KG;
            if has(id) {
                return Some((id.to_string(), *food));
            }
            household.as_ref()?;
            self.living()
                .filter(|other| has(other))
                .find(|other| self.town_household(other) == household)
                .map(|other| (other.to_string(), *food))
        })
    }

    /// What `id` would come away from the stall with now, wanting `kgc` of
    /// food: kilograms of potatoes and of lamb.
    fn basket_kg(&self, id: &str, kgc: f64) -> Result<(f64, f64), IslandLifeError> {
        let (Some(models), Some(money)) = (self.stall_models.as_ref(), self.money.as_ref()) else {
            return Ok((0.0, 0.0));
        };
        let cents = money.ledger.balance(&Holder::Person(id.to_string())).max(0) as f64;
        let potato_kgc = composition(Material::PlantFood).carbon_per_kg;
        let lamb_kgc = composition(Material::Meat).carbon_per_kg;
        let mut potatoes = (kgc / potato_kgc)
            .min(self.stall_kg())
            .min(cents / models.cents_per_kg);
        // The founders' pantry keeps no meat.
        if !self.townsfolk.contains(id) || self.stall_lamb_kg() < SMALLEST_SALE_KG {
            return Ok((potatoes, 0.0));
        }
        let mut lamb = 0.0;
        if potatoes < SMALLEST_SALE_KG && self.stall_kg() < SMALLEST_SALE_KG {
            // Nothing else to be had.
            potatoes = 0.0;
            lamb = (kgc / lamb_kgc).min(cents / models.lamb_cents_per_kg);
        } else {
            let members = self
                .town_household(id)
                .and_then(|household| self.town_households().remove(&household))
                .unwrap_or_default();
            let spare = cents - self.month_of_food_cents(&members, money.month_s)? as f64;
            let treat = (kgc / SHOPPING_DAYS / lamb_kgc)
                .min(self.stall_lamb_kg())
                .min(spare / models.lamb_cents_per_kg);
            if treat >= SMALLEST_SALE_KG {
                lamb = treat;
                potatoes = (potatoes - treat * lamb_kgc / potato_kgc).max(0.0);
            }
        }
        Ok((potatoes, lamb.min(self.stall_lamb_kg())))
    }

    /// Whether `id` could pay for the least anyone buys of something there.
    fn can_afford_food(&self, id: &str) -> bool {
        let (Some(models), Some(money)) = (self.stall_models.as_ref(), self.money.as_ref()) else {
            return false;
        };
        let cents = money.ledger.balance(&Holder::Person(id.to_string())) as f64;
        let least = |stock_kg: f64, cents_per_kg: f64| {
            stock_kg >= SMALLEST_SALE_KG && cents >= SMALLEST_SALE_KG * cents_per_kg
        };
        least(self.stall_kg(), models.cents_per_kg)
            || (self.townsfolk.contains(id)
                && least(self.stall_lamb_kg(), models.lamb_cents_per_kg))
    }

    /// Whether `id` may go shopping and can pay for something. Minors do not
    /// move money, and an external agent's is spent only when it chooses to
    /// buy.
    pub(super) fn can_buy_food(&self, id: &str) -> bool {
        self.humans.registry.get_human(id).is_some_and(|h| {
            h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS
                && (matches!(self.cognition_provider(id), CognitionProvider::Native)
                    || h.economy_action.kind == crate::humans::ActionKind::Buy)
        }) && self.can_afford_food(id)
    }

    /// The townspeople who can count on a meal in the town.
    pub(super) fn provided_for(&self) -> BTreeMap<String, (usize, usize)> {
        let stocked: BTreeSet<String> = self
            .living()
            .filter(|id| self.has_food_at_home(id))
            .filter_map(|id| self.town_household(id))
            .collect();
        self.townsfolk
            .iter()
            .filter(|id| {
                self.has_food_at_home(id)
                    || self.can_buy_food(id)
                    || (!stocked.is_empty()
                        && self
                            .town_household(id)
                            .is_some_and(|household| stocked.contains(&household)))
            })
            .filter_map(|id| Some((id.clone(), self.home_cell(id)?)))
            .collect()
    }

    /// `id`'s trip to the stall from `stands` and back, for some days' food
    /// for their household, or as much as there is, they can pay for and can
    /// carry. None if that is nothing, or too far.
    pub(super) fn shopping_trip(
        &self,
        id: &str,
        stands: (usize, usize),
    ) -> Result<Option<ForageTrip>, IslandLifeError> {
        let (Some(stall), Some(models), Some(human)) = (
            self.farm_cell(),
            self.stall_models.as_ref(),
            self.humans.registry.get_human(id),
        ) else {
            return Ok(None);
        };
        if !self.can_buy_food(id) || !self.within_a_days_walk(stands, stall) {
            return Ok(None);
        }
        let household = self.town_household(id);
        let mut day_kgc = 0.0;
        for member in self
            .living()
            .filter(|other| self.town_household(other) == household)
        {
            day_kgc += self.quiet_day_kgc(member)?;
        }
        let carbon_per_kg = composition(Material::PlantFood).carbon_per_kg;
        let body = LabourBody::from_human(human);
        let most_kg = self
            .labour
            .sustainable_load_kg(&body)
            .map_err(IslandLifeError::Labour)?;
        let wanted_kgc = (SHOPPING_DAYS * day_kgc)
            .clamp(SMALLEST_SALE_KG * carbon_per_kg, most_kg * carbon_per_kg);
        let (potatoes, lamb) = self.basket_kg(id, wanted_kgc)?;
        let load_kg = potatoes + lamb;
        // For those who live beside it the walk is part of the shopping.
        let (mut out_s, mut back_s) = (0.0, 0.0);
        if stands != stall {
            let here = self.place_m(stands);
            let there = self
                .domain
                .cell_center_m(DomainLevel::Medium, stall.0, stall.1);
            let distance_m = (there.0 - here.0).hypot(there.1 - here.1);
            let walk = |ascent_m: f64, load_kg: f64| {
                self.labour
                    .walking_time_s(&body, distance_m, ascent_m, load_kg)
                    .map_err(IslandLifeError::Labour)
            };
            out_s = walk(self.climb_m(here, there), 0.0)?;
            back_s = walk(self.climb_m(there, here), load_kg)?;
        }
        let strength = human.strength();
        Ok(Some(ForageTrip {
            cell: stall,
            kgc: wanted_kgc,
            out_s: out_s / strength,
            forage_s: models.shopping_s / strength,
            back_s: back_s / strength,
            worked_s: 0.0,
            from_home: false,
            load_kg,
            eaten_kgc: 0.0,
            eating: false,
            buying: true,
            looking: false,
        }))
    }

    /// `id` is back from the stall, having paid for up to `wanted_kgc` of
    /// food: less if others got there first. Food for the founders' house
    /// goes into its pantry; a townsperson's is theirs.
    pub(super) fn buy_food(&mut self, id: &str, wanted_kgc: f64) -> Result<(), IslandLifeError> {
        let (potatoes, lamb) = self.basket_kg(id, wanted_kgc)?;
        let now_s = self.sim_time_s;
        let mut bought = false;
        for (food, kg, name) in [
            (Material::PlantFood, potatoes, "potatoes"),
            (Material::Meat, lamb, "lamb"),
        ] {
            let (Some(models), Some(money)) = (self.stall_models.as_ref(), self.money.as_mut())
            else {
                return Ok(());
            };
            let cents_per_kg = if food == Material::Meat {
                models.lamb_cents_per_kg
            } else {
                models.cents_per_kg
            };
            let buyer = Holder::Person(id.to_string());
            let cents = ((kg * cents_per_kg).round() as Cents).min(money.ledger.balance(&buyer));
            if kg < CRUMBS_KG || cents <= 0 {
                continue;
            }
            let seller = Holder::Enterprise(town::ESTATE_FARM.to_string());
            money
                .ledger
                .transfer(now_s, &buyer, &seller, cents, name)
                .map_err(|e| IslandLifeError::Economy(e.into()))?;
            money
                .register_enterprise(town::ESTATE_FARM)
                .book_income(cents);
            self.society
                .debit_holding(town::ESTATE_FARM, food, kg)
                .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
            if self.townsfolk.contains(id) {
                self.society.credit_holding(id, food, kg);
            }
            bought = true;
        }
        if !bought {
            self.shortfalls.sold_out += 1;
        }
        Ok(())
    }
}
