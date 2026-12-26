//! The town's potato stall: food for wages.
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
//! - **Stock** is `Material::PlantFood` in the island's one ledger, held by
//!   the farm, then by whoever bought it (`SocietyState::holdings`). What
//!   nobody holds is the founders' pantry, as before.
//! - **Buying** takes a shopping trip's time and is paid at Stats NZ's
//!   average retail price. A household eats from whatever any of its living
//!   members has bought.
//!
//! The harvest is spread evenly over the year, and unsold potatoes keep.

use std::collections::BTreeSet;

use mk_core::human::HumanStatus;
use mk_island::DomainLevel;
use serde::{Deserialize, Serialize};

use super::economy::money::{Cents, Holder, CENTS_PER_DOLLAR};
use super::embodiment::{CognitionProvider, MINIMUM_ADULT_CONSENT_AGE_YEARS};
use super::industry::farm::{Crop, CROPS};
use super::industry::food_processing::Product;
use super::industry::food_timber_estate::{
    EnterpriseModels, EstateLand, FoodTimberEstate, MinimalStartConfig,
};
use super::labour::{LabourBody, LabourError};
use super::life::{mother_of, ForageTrip, IslandLife, IslandLifeError};
use super::materials::{composition, Material};
use super::town::{self, Opening};
use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// The garden's size: about what one person can work by hand and nine can
/// live on. A choice; the owner starts small and expands later.
const GARDEN_HA: f64 = 1.0;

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

const HOURS_PER_MAN_DAY: f64 = 8.0;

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
    pub shopping_s: f64,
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
        let mut garden = EnterpriseModels::from_reference(library).map_err(|e| e.to_string())?;
        let potatoes = CROPS
            .iter()
            .position(|c| *c == Crop::Potatoes)
            .expect("potatoes are a crop");
        // Next year's seed goes back in the ground.
        garden.farm.crop_kg_per_ha[potatoes] = by_hand("yield_kg")? - by_hand("seed_kg")?;
        garden.labour.potatoes_ha = by_hand("labour_man_days")? * HOURS_PER_MAN_DAY;
        Ok(Self {
            garden,
            cents_per_kg: central("potatoes_retail_nz_2026_06")? * CENTS_PER_DOLLAR as f64,
            shopping_s: central("grocery_shopping_minutes_per_trip")? * 60.0,
        })
    }
}

/// The farm's one job.
pub fn openings() -> Vec<Opening> {
    vec![Opening {
        enterprise: town::ESTATE_FARM.to_string(),
        role: "grower".to_string(),
        staff: 1,
    }]
}

fn missing(what: String) -> IslandLifeError {
    IslandLifeError::Labour(LabourError::MissingReference(what))
}

impl IslandLife {
    /// Break in the garden of a newly founded town.
    pub(super) fn open_stall(&mut self) -> Result<(), IslandLifeError> {
        let models = StallModels::from_reference(self.labour.library()).map_err(missing)?;
        let garden = FoodTimberEstate::minimal_start(
            &models.garden,
            MinimalStartConfig {
                dairy_ha: 0.0,
                crops_ha: vec![(Crop::Potatoes, GARDEN_HA)],
                ewes: 0.0,
                cows: 0.0,
                sows: 0.0,
                plantation_ha: 0.0,
                sawmill_capacity_m3_per_year: 0.0,
                dairy_product: Product::Butter,
                fishery: None,
            },
        )
        .map_err(IslandLifeError::FoodTimber)?;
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

    /// Whether `id` is the garden's grower and there is nothing in it worth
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
            .town_cell
            .filter(|_| hours > 0 && self.stall.is_some() && self.stall_models.is_some())
        else {
            return Ok(());
        };
        let soil_modifier = self.soil_growth_modifier(cell);
        let cell_area_m2 = self.domain.cell_area_m2(DomainLevel::Medium);
        let mut brought_in = Ok(0.0);
        self.audited(|life, ledger| {
            let (Some(stall), Some(models)) = (life.stall.as_mut(), life.stall_models.as_ref())
            else {
                return;
            };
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
                .map(|report| report.plant_food_settled_kg);
        })?;
        let kg = brought_in.map_err(IslandLifeError::FoodTimber)?;
        self.society
            .credit_holding(town::ESTATE_FARM, Material::PlantFood, kg);
        Ok(())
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

    /// Food on the stall (kg).
    pub fn stall_kg(&self) -> f64 {
        self.society.holding(town::ESTATE_FARM, Material::PlantFood)
    }

    /// The town household `id` belongs to: their own from the founding, or
    /// their mother's. The founders' house has none.
    fn town_household(&self, id: &str) -> Option<String> {
        let mut id = id.to_string();
        let mut seen = BTreeSet::new();
        while seen.insert(id.clone()) {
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
        self.society.holding(id, Material::PlantFood) >= CRUMBS_KG
    }

    /// Whose food `id` eats at home in the town: their own, or that of
    /// someone living in the same household.
    pub(super) fn larder_for(&self, id: &str) -> Option<String> {
        if self.has_food_at_home(id) {
            return Some(id.to_string());
        }
        let household = self.town_household(id)?;
        self.living()
            .filter(|other| self.has_food_at_home(other))
            .find(|other| self.town_household(other).as_ref() == Some(&household))
            .map(str::to_string)
    }

    /// The most `id` could buy now (kg).
    fn can_afford_kg(&self, id: &str) -> f64 {
        let (Some(models), Some(money)) = (self.stall_models.as_ref(), self.money.as_ref()) else {
            return 0.0;
        };
        let cents = money.ledger.balance(&Holder::Person(id.to_string())).max(0);
        self.stall_kg().min(cents as f64 / models.cents_per_kg)
    }

    /// Whether `id` may go shopping and can pay for something. Minors do not
    /// move money, and an external agent's is spent only when it chooses to
    /// buy.
    pub(super) fn can_buy_food(&self, id: &str) -> bool {
        self.humans.registry.get_human(id).is_some_and(|h| {
            h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS
                && (matches!(self.cognition_provider(id), CognitionProvider::Native)
                    || h.economy_action.kind == crate::humans::ActionKind::Buy)
        }) && self.can_afford_kg(id) >= SMALLEST_SALE_KG
    }

    /// The townspeople who can count on a meal in the town.
    pub(super) fn provided_for(&self) -> BTreeSet<String> {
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
            .cloned()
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
        let (Some(town), Some(models), Some(human)) = (
            self.town_cell,
            self.stall_models.as_ref(),
            self.humans.registry.get_human(id),
        ) else {
            return Ok(None);
        };
        if !self.can_buy_food(id) || !self.within_a_days_walk(stands, town) {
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
        let load_kg = (SHOPPING_DAYS * day_kgc / carbon_per_kg)
            .max(SMALLEST_SALE_KG)
            .min(self.can_afford_kg(id))
            .min(
                self.labour
                    .sustainable_load_kg(&body)
                    .map_err(IslandLifeError::Labour)?,
            );
        // Within the town the walk is part of the shopping.
        let (mut out_s, mut back_s) = (0.0, 0.0);
        if stands != town {
            let here = self.place_m(stands);
            let there = self
                .domain
                .cell_center_m(DomainLevel::Medium, town.0, town.1);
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
            cell: town,
            kgc: load_kg * carbon_per_kg,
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

    /// `id` is back from the stall, having paid for up to `wanted_kg`: less
    /// if others got there first. Food for the founders' house goes into its
    /// pantry; a townsperson's is theirs.
    pub(super) fn buy_food(&mut self, id: &str, wanted_kg: f64) -> Result<(), IslandLifeError> {
        let kg = wanted_kg.min(self.can_afford_kg(id));
        let now_s = self.sim_time_s;
        let (Some(models), Some(money)) = (self.stall_models.as_ref(), self.money.as_mut()) else {
            return Ok(());
        };
        let buyer = Holder::Person(id.to_string());
        let cents = ((kg * models.cents_per_kg).round() as Cents).min(money.ledger.balance(&buyer));
        if kg < CRUMBS_KG || cents <= 0 {
            self.shortfalls.food += 1;
            return Ok(());
        }
        let seller = Holder::Enterprise(town::ESTATE_FARM.to_string());
        money
            .ledger
            .transfer(now_s, &buyer, &seller, cents, "potatoes")
            .map_err(|e| IslandLifeError::Economy(e.into()))?;
        money
            .register_enterprise(town::ESTATE_FARM)
            .book_income(cents);
        self.society
            .debit_holding(town::ESTATE_FARM, Material::PlantFood, kg)
            .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
        if self.townsfolk.contains(id) {
            self.society.credit_holding(id, Material::PlantFood, kg);
        }
        Ok(())
    }
}
