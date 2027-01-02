//! The estate farm's shop: potatoes, meat and milk for wages.
//!
//! Gem-D's Gem Estate Farm grows potatoes by hand on their own
//! land and sells them from a stall with an honesty box, so nobody has to
//! stand behind it. Potatoes come first because the island counts plant
//! food at 75% water, close to a potato; a kilogram of flour is not.
//!
//! - **Growing** is [`FoodTimberEstate`] with nothing but potatoes in it: the
//!   crop gets only as far as the grower's paid hours take it, and leaves the
//!   living biomass of the farm's cell. Yield, seed kept back and hours are
//!   those of smallholders who work by hand (`hand_grown_potatoes`).
//! - **The flock** grazes the same cell: the smallest closed flock that keeps
//!   clear of inbreeding (`minimum_breeding_flock`), on the daily feed of a
//!   ewe through her year (`sheep_dm_intake_by_stage`). What it eats leaves
//!   the cell's plants; half is dung and the rest is breathed out. Once a
//!   year the lambs not kept for the flock are killed and go on the stall.
//!   Its hours are the staff's, with the garden's.
//! - **Cattle and pigs** (owner, 2026-10-13) are bred and killed to order:
//!   a closed herd of each, of the size the flock is, raises no more than the
//!   town will eat, and an animal is killed when the shop runs low. Some of
//!   the cows are milked. Cattle graze; pigs eat barley the farm grows with
//!   the estate's tractor, on the estate's diesel (`feed_the_stock`).
//! - **Stock** is `Material::PlantFood` in the island's one ledger, held by
//!   the farm, then by whoever bought it (`SocietyState::holdings`). What
//!   nobody holds is the founders' pantry, as before.
//! - **Buying** takes a shopping trip's time and is paid at Stats NZ's
//!   average retail prices. Shoppers buy potatoes, some milk, and meat for
//!   one of the days they shop for, when they can spare the money or the
//!   potatoes have run out. A household eats from whatever any of its living
//!   members has bought.
//!
//! Potatoes are planted from August to December and dug from December to
//! March by the sun's own year (`potato_season_nz`); the island starts late in
//! March, with the last harvest in store. Potatoes go bad slowly on the
//! stall, in larders and in the pantry (`potatoes_lost_in_store`); milk goes
//! off in days, and meat is kept frozen (`food_keeps`).

use std::collections::{BTreeMap, BTreeSet};

use mk_core::flux::{FluxEntry, FluxKind, Ledger, Reservoir};
use mk_core::human::HumanStatus;
use mk_island::DomainLevel;
use serde::{Deserialize, Serialize};

use super::ecology::RegionalEcologyState;
use super::economy::money::{Cents, Holder, CENTS_PER_DOLLAR};
use super::embodiment::{CognitionProvider, MINIMUM_ADULT_CONSENT_AGE_YEARS};
use super::energy::FuelKind;
use super::fauna::FAECES_FRACTION;
use super::industry::farm::{Crop, CROPS};
use super::industry::food_processing::Product;
use super::industry::food_timber_estate::{
    CropYear, EnterpriseModels, EstateLand, FoodTimberEstate, MinimalStartConfig, YEAR_S,
};
use super::industry::livestock::{hold_back, Cohort, Order};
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
const FOODS: [Material; 4] = [
    Material::Milk,
    Material::Meat,
    Material::Vegetables,
    Material::PlantFood,
];

/// The vegetables grown, as much of one as of the other. A choice.
const VEGETABLES: [Crop; 2] = [Crop::Onions, Crop::Pumpkins];

/// The part of a shopping that is milk, by the carbon in it: about half a
/// litre a day for each of the household. A choice.
const MILK_SHARE: f64 = 0.1;

/// The fewest cows milked, so there is milk while one is dry. A choice.
const FEWEST_MILKED: f64 = 2.0;

/// How much of a year's feed is in the barn when the farm opens. A choice.
const FEED_AT_THE_START_YEARS: f64 = 0.5;

/// Midsummer's day on a calendar whose year starts at 0 and has 12 months:
/// 21 December.
const MIDSUMMER_MONTH: f64 = 11.0 + 20.0 / 31.0;

/// How old the calves are that come with the herd (months). A choice.
const FIRST_CALVES_MONTHS: f64 = 12.0;

const HOURS_PER_MAN_DAY: f64 = 8.0;

const DAY_S: u64 = 86_400;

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
    /// Barley in the barn, for the pigs (kg).
    #[serde(default)]
    pub feed_kg: f64,
}

/// What the garden yields and the stall charges.
#[derive(Debug, Clone, PartialEq)]
pub struct StallModels {
    pub garden: EnterpriseModels,
    pub cents_per_kg: f64,
    /// What a kilogram of any meat costs: the mean of lamb, beef and pork.
    pub meat_cents_per_kg: f64,
    pub milk_cents_per_kg: f64,
    /// What a kilogram of vegetables costs: the mean of onions and pumpkin.
    pub vegetable_cents_per_kg: f64,
    /// Vegetables each of a household wants in a day (kg).
    pub vegetables_kg_per_day: f64,
    /// Females and males of the smallest closed herd, of each kind.
    pub ewes: f64,
    pub rams: f64,
    /// Dry matter a dairy cow and one of the other cattle eat in a day (kg).
    pub milked_cow_kg_dm_per_day: f64,
    pub cattle_kg_dm_per_day: f64,
    /// Barley a sow or a boar, and a growing pig, eat in a day (kg).
    pub sow_kg_per_day: f64,
    pub pig_kg_per_day: f64,
    pub barley_kg_per_ha: f64,
    /// Diesel a hectare of grain takes, from ploughing to harvest.
    pub diesel_l_per_ha: f64,
    /// The part of the milk and of the frozen meat that goes off in an hour.
    pub milk_off_per_h: f64,
    pub meat_off_per_h: f64,
    /// Dry matter one of the flock eats in a day (kg).
    pub sheep_kg_dm_per_day: f64,
    pub shopping_s: f64,
    pub seasons: Vec<Season>,
    /// The part of the vegetables in store that goes bad in an hour.
    pub vegetables_off_per_h: f64,
    /// The part of the potatoes in store that goes bad in an hour.
    pub going_bad_per_h: f64,
}

/// The months of the year, from 0, in which a crop is planted and harvested:
/// when each starts and how long it goes on.
#[derive(Debug, Clone, PartialEq)]
pub struct Season {
    pub crop: Crop,
    pub planting: (f64, f64),
    pub harvest: (f64, f64),
}

fn place_of(crop: Crop) -> usize {
    CROPS
        .iter()
        .position(|c| *c == crop)
        .expect("every crop is listed")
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
        let potatoes = place_of(Crop::Potatoes);
        let barley_kg_per_ha = garden.farm.crop_kg_per_ha(Crop::Barley);
        // Next year's seed goes back in the ground.
        garden.farm.crop_kg_per_ha[potatoes] = by_hand("yield_kg")? - by_hand("seed_kg")?;
        garden.labour.potatoes_ha = by_hand("labour_man_days")? * HOURS_PER_MAN_DAY;
        let by_hand = |crop: &str, column: &str| cell("hand_grown_vegetables", crop, column);
        garden.farm.crop_kg_per_ha[place_of(Crop::Onions)] = by_hand("onions", "yield_kg")?;
        garden.farm.crop_kg_per_ha[place_of(Crop::Pumpkins)] = by_hand("pumpkins", "yield_kg")?;
        garden.labour.onions_ha = by_hand("onions", "labour_man_days")? * HOURS_PER_MAN_DAY;
        garden.labour.pumpkins_ha = by_hand("pumpkins", "labour_man_days")? * HOURS_PER_MAN_DAY;
        let months = |key: &str, from: (&str, &str), to: (&str, &str)| {
            let first = cell(key, from.0, from.1)? - 1.0;
            let last = cell(key, to.0, to.1)?;
            Ok::<_, String>((first, (last - first).rem_euclid(12.0)))
        };
        let potato_months = |job: &str| {
            months(
                "potato_season_nz",
                (job, "first_month"),
                (job, "last_month"),
            )
        };
        let mut seasons = vec![Season {
            crop: Crop::Potatoes,
            planting: potato_months("plant")?,
            harvest: potato_months("harvest")?,
        }];
        for (crop, row) in VEGETABLES.into_iter().zip(["onions", "pumpkins"]) {
            let of = |first, last| months("vegetable_season_nz", (row, first), (row, last));
            seasons.push(Season {
                crop,
                planting: of("first_sown", "last_sown")?,
                harvest: of("first_harvest", "last_harvest")?,
            });
        }
        let lost = cell("potatoes_lost_in_store", "lost", "value")?;
        let store_months = cell("potatoes_lost_in_store", "months", "value")?;
        Ok(Self {
            garden,
            cents_per_kg: central("potatoes_retail_nz_2026_06")? * CENTS_PER_DOLLAR as f64,
            meat_cents_per_kg: (central("lamb_retail_nz_2026_06")?
                + central("beef_mince_retail_nz_2026_02")?
                + central("roasting_pork_retail_nz_2026_07")?)
                / 3.0
                * CENTS_PER_DOLLAR as f64,
            milk_cents_per_kg: central("milk_retail_nz_2026_06")? * CENTS_PER_DOLLAR as f64
                / central("whole_milk_kg_per_l")?,
            ewes: cell("minimum_breeding_flock", "females", "head")?,
            rams: cell("minimum_breeding_flock", "males", "head")?,
            sheep_kg_dm_per_day,
            milked_cow_kg_dm_per_day: central("dairy_cow_peak_dm_intake")?,
            cattle_kg_dm_per_day: central("beef_cattle_dm_intake_example")?,
            sow_kg_per_day: central("sow_feed_per_year")? / 365.25,
            pig_kg_per_day: central("pig_grow_finish_feed_intake")?,
            barley_kg_per_ha,
            diesel_l_per_ha: central("wheat_diesel_per_ha_canterbury")?,
            milk_off_per_h: 1.0 / (central("raw_milk_keeps_days")? * 24.0),
            meat_off_per_h: 1.0 / (central("frozen_meat_keeps_months")? * HOURS_PER_MONTH),
            seasons,
            vegetable_cents_per_kg: (central("onions_retail_nz_2026_06")?
                + central("pumpkins_retail_nz_2026_06")?)
                / 2.0
                * CENTS_PER_DOLLAR as f64,
            vegetables_kg_per_day: central("vegetables_recommended_per_day")?,
            vegetables_off_per_h: -(1.0 - central("pumpkins_lost_in_store")?).ln() / (120.0 * 24.0),
            shopping_s: central("grocery_shopping_minutes_per_trip")? * 60.0,
            going_bad_per_h: -(1.0 - lost).ln() / (store_months * HOURS_PER_MONTH),
        })
    }
}

impl StallModels {
    /// How many growers it takes to feed people who need `day_kgc` of food a
    /// day between them, with one crop every `year_s` (kg C; owner,
    /// 2026-12-31: the farm feeds the island).
    pub fn growers_for(&self, day_kgc: f64, year_s: f64) -> u32 {
        let potatoes = place_of(Crop::Potatoes);
        let grown_kgc = HA_PER_GROWER
            * self.garden.farm.crop_kg_per_ha[potatoes]
            * composition(Material::PlantFood).carbon_per_kg;
        let eaten_kgc = day_kgc * year_s / DAY_S as f64;
        (TO_SPARE * eaten_kgc / grown_kgc).ceil().max(1.0) as u32
    }

    /// The part of the potato ground to leave fallow, once the last crop is in
    /// and there is `store_kg` of it, for people who eat `eaten_kg` a day. A
    /// full crop is `crop_kg`. What is still good when the next one comes in
    /// and that crop must together see them through a year, with the usual to
    /// spare.
    fn fallow(&self, store_kg: f64, crop_kg: f64, eaten_kg: f64, year_s: f64) -> f64 {
        let potatoes = self.seasons.iter().find(|s| s.crop == Crop::Potatoes);
        let digging_months = potatoes.map_or(0.0, |s| s.harvest.1);
        // To the middle of the next harvest.
        let hours = (12.0 - digging_months / 2.0) / 12.0 * year_s / 3_600.0;
        let off = self.going_bad_per_h;
        let good = (-off * hours).exp();
        let left_kg = store_kg * good - eaten_kg / 24.0 * (1.0 - good) / off;
        let wanted_kg = TO_SPARE * eaten_kg * year_s / DAY_S as f64 - left_kg.max(0.0);
        (1.0 - wanted_kg / crop_kg).clamp(0.0, 1.0)
    }

    /// What the cows, pigs and barley come to for a town that eats
    /// `town_day_kgc` of food a day (kg C).
    fn stock_for(&self, town_day_kgc: f64) -> StockPlan {
        let year_kgc = town_day_kgc * 365.25;
        let herd = &self.garden.livestock;
        let milk_kg = MILK_SHARE * year_kgc / composition(Material::Milk).carbon_per_kg;
        let milked = (TO_SPARE * milk_kg / self.garden.farm.milk_kg_per_cow)
            .ceil()
            .clamp(FEWEST_MILKED, self.ewes);
        // Meat is one day's food in each shopping; the flock gives its part.
        let lamb_kg =
            self.ewes * (herd.lambs_per_ewe - herd.ewe_replacement) * herd.lamb_carcass_kg;
        let meat_kg = year_kgc / SHOPPING_DAYS / composition(Material::Meat).carbon_per_kg;
        let half_kg = 0.5 * (meat_kg - lamb_kg).max(0.0);
        let pigs_per_year = half_kg / herd.pig_carcass_kg;
        let fed_kg_per_day = (self.ewes + self.rams) * self.sow_kg_per_day
            + pigs_per_year * herd.pig_finish_months / 12.0 * self.pig_kg_per_day;
        StockPlan {
            milked,
            cattle_per_year: half_kg / herd.steer_carcass_kg,
            pigs_per_year,
            feed_ha: TO_SPARE * fed_kg_per_day * 365.25 / self.barley_kg_per_ha,
            feed_kg_per_year: fed_kg_per_day * 365.25,
        }
    }

    /// Hectares of each vegetable that see `mouths` through from one harvest
    /// to the next, `year_s` later, with what goes bad meanwhile.
    fn vegetable_ha(&self, mouths: f64, year_s: f64) -> [(Crop, f64); 2] {
        let hours = year_s / 3_600.0;
        let off = self.vegetables_off_per_h;
        let eaten_kg = mouths * self.vegetables_kg_per_day * hours / 24.0;
        let grown_kg = eaten_kg * ((off * hours).exp() - 1.0) / (off * hours);
        VEGETABLES.map(|crop| {
            let kg = grown_kg / VEGETABLES.len() as f64;
            (crop, kg / self.garden.farm.crop_kg_per_ha(crop))
        })
    }

    /// Bring `seasons` up to `month` of a year of `year_s`.
    fn turn_the_seasons(&self, seasons: &mut BTreeMap<Crop, CropYear>, month: f64, year_s: f64) {
        for season in &self.seasons {
            let now = season.at(month, year_s);
            seasons.entry(season.crop).or_default().becomes(now);
        }
    }
}

impl Season {
    /// Where the crop is in its year of `year_s` at `month`, had the ground
    /// been dug over as the winter went.
    fn at(&self, month: f64, year_s: f64) -> CropYear {
        // How far into a season it is, if it is one (months).
        let into = |(starts, months): (f64, f64)| {
            let into = (month - starts).rem_euclid(12.0);
            (into < months).then_some(into)
        };
        let month_s = year_s / 12.0;
        let (planting, harvest) = (into(self.planting), into(self.harvest));
        let both_end = self.harvest.0 + self.harvest.1;
        let winter = (self.planting.0 - both_end).rem_euclid(12.0);
        let wintering = into((both_end.rem_euclid(12.0), winter));
        CropYear {
            growing: planting.map_or(0.0, |_| YEAR_S / (self.planting.1 * month_s)),
            working: YEAR_S / year_s,
            digging_left_s: harvest.map(|into| (self.harvest.1 - into) * month_s),
            winter_s: winter * month_s,
            winter: wintering.is_some(),
            dug_over: match wintering {
                Some(gone) => gone / winter,
                None if harvest.is_some() => 0.0,
                None => 1.0,
            },
            ..CropYear::default()
        }
    }
}

impl StallModels {
    /// How many hands the animals, their feed and the `mouths`' vegetables
    /// need, each with as many hours to do as a grower.
    pub fn stock_hands_for(&self, town_day_kgc: f64, mouths: f64, year_s: f64) -> u32 {
        let plan = self.stock_for(town_day_kgc);
        let l = &self.garden.labour;
        let hours = (self.ewes + self.rams) * (l.ewe + l.sow)
            + plan.milked * l.dairy_cow
            + (self.ewes - plan.milked) * l.beef_cow
            + self.rams * l.other_cattle
            + plan.feed_ha * l.cereals_ha
            + self
                .vegetable_ha(mouths, year_s)
                .iter()
                .map(|(crop, ha)| ha * l.crop_ha(*crop))
                .sum::<f64>();
        (hours / (HA_PER_GROWER * l.potatoes_ha)).ceil().max(1.0) as u32
    }
}

/// The size of the farm's herds for a town.
struct StockPlan {
    milked: f64,
    cattle_per_year: f64,
    pigs_per_year: f64,
    feed_ha: f64,
    feed_kg_per_year: f64,
}

/// The farm's jobs: a supervisor, its growers, and those who see to the
/// animals.
pub fn openings(growers: u32, stock_hands: u32) -> Vec<Opening> {
    let farm = |role: &str, staff| Opening {
        enterprise: town::ESTATE_FARM.to_string(),
        role: role.to_string(),
        staff,
    };
    vec![
        farm(town::SUPERVISOR, 1),
        farm("grower", growers),
        farm("stock hand", stock_hands),
    ]
}

/// `eaten_kgc` of a cell's plants, or what there is of it, go through a
/// flock: out as dung, and into the air. The carbon of the meat is taken
/// separately, when it is made. Returns what was there to eat.
fn graze(
    ecology: &mut RegionalEcologyState,
    cell: (usize, usize),
    cell_area_m2: f64,
    eaten_kgc: f64,
    ledger: &mut Ledger,
) -> f64 {
    let standing = ecology.biomass_kgc_m2.get_mut(cell.0, cell.1);
    let eaten_kgc = eaten_kgc.min(*standing * cell_area_m2);
    if eaten_kgc.is_nan() || eaten_kgc <= 0.0 {
        return 0.0;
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
    eaten_kgc
}

/// The cattle graze and the pigs eat barley from the barn, for `hours`. The
/// barley's carbon has stayed in the cell's plants until now. Calves and
/// piglets with nothing to eat do not grow, and the cows give less milk.
#[allow(clippy::too_many_arguments)]
fn feed_the_stock(
    stall: &mut Stall,
    models: &StallModels,
    ecology: &mut RegionalEcologyState,
    cell: (usize, usize),
    cell_area_m2: f64,
    hours: u64,
    ledger: &mut Ledger,
) {
    let days = hours as f64 / 24.0;
    let garden = &mut stall.garden;
    let milked = garden.farm.dairy_ha * models.garden.farm.dairy_cows_per_ha;
    let herd = &mut garden.livestock;
    let head = |young: &[Cohort]| young.iter().map(|c| c.head).sum::<f64>();
    let grass_kg = (milked * models.milked_cow_kg_dm_per_day
        + (herd.cows + herd.bulls + head(&herd.calves)) * models.cattle_kg_dm_per_day)
        * days;
    let wanted_kg = ((herd.sows + herd.boars) * models.sow_kg_per_day
        + head(&herd.piglets) * models.pig_kg_per_day)
        * days;
    let barley_kg = wanted_kg.min(stall.feed_kg);
    stall.feed_kg -= barley_kg;
    let share_missed = |had: f64, wanted: f64| {
        if wanted > 0.0 {
            (1.0 - had / wanted).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let hours_s = (hours * 3_600) as f64;
    let no_barley = share_missed(barley_kg, wanted_kg);
    hold_back(&mut herd.piglets, no_barley * hours_s);
    let plants = composition(Material::PlantFood);
    let kgc_per_kg_dm = plants.carbon_per_kg / (1.0 - plants.water_per_kg);
    let mut feed = |kg: f64| {
        let wanted_kgc = kg * kgc_per_kg_dm;
        let had_kgc = graze(ecology, cell, cell_area_m2, wanted_kgc, ledger);
        share_missed(had_kgc, wanted_kgc)
    };
    feed(barley_kg);
    let no_grass = feed(grass_kg);
    hold_back(&mut herd.calves, no_grass * hours_s);
    if let Some(order) = herd.order.as_mut() {
        order.hungry = no_barley > 0.0;
        order.short_of_grass = no_grass;
    }
}

/// Land laid out for potatoes, fallow or not (ha).
fn potato_ground_ha(garden: &FoodTimberEstate) -> f64 {
    let crops = garden.farm.crops_ha.iter();
    crops
        .filter(|(crop, _)| *crop == Crop::Potatoes)
        .map(|(_, ha)| ha)
        .sum()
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
        let year_s = self.canon.orbital_period_s;
        let mut crops_ha = vec![(Crop::Potatoes, f64::from(growers) * HA_PER_GROWER)];
        crops_ha.extend(models.vegetable_ha(self.townsfolk.len() as f64, year_s));
        let mut garden = FoodTimberEstate::minimal_start(
            &models.garden,
            MinimalStartConfig {
                dairy_ha: 0.0,
                crops_ha,
                ewes: models.ewes,
                cows: models.ewes,
                sows: models.ewes,
                plantation_ha: 0.0,
                sawmill_capacity_m3_per_year: 0.0,
                dairy_product: Product::Butter,
                fishery: None,
            },
        )
        .map_err(IslandLifeError::FoodTimber)?;
        let harvest = garden.farm.produce(&models.garden.farm, 1.0).crops_kg;
        let plan = models.stock_for(self.town_eats_kgc_per_day()?);
        let month_s = YEAR_S / 12.0;
        let stock = &mut garden.livestock;
        (stock.rams, stock.bulls, stock.boars) = (models.rams, models.rams, models.rams);
        // The herds come with last season's calves and pigs of every age.
        stock.calves = vec![Cohort {
            head: plan.cattle_per_year,
            born_s: -FIRST_CALVES_MONTHS * month_s,
        }];
        let finish_months = models.garden.livestock.pig_finish_months;
        stock.piglets = (0..=finish_months.floor() as u32)
            .rev()
            .map(|months| Cohort {
                head: plan.pigs_per_year / 12.0,
                born_s: -f64::from(months) * month_s,
            })
            .collect();
        garden.sells_fresh = true;
        let month = self.month_of_the_year();
        garden.seasons = models
            .seasons
            .iter()
            .map(|season| (season.crop, season.at(month, year_s)))
            .collect();
        self.stall = Some(Stall {
            garden,
            feed_kg: FEED_AT_THE_START_YEARS * plan.feed_kg_per_year,
        });
        self.stall_models = Some(models);
        for (crop, kg) in harvest {
            let food = match crop {
                Crop::Potatoes => Material::PlantFood,
                _ => Material::Vegetables,
            };
            self.bring_in_the_last_harvest(food, kg)?;
        }
        self.plan_the_stock()
    }

    /// The farm opens with the crop it grew before the island's clock began,
    /// dug out of its own ground like any other.
    fn bring_in_the_last_harvest(
        &mut self,
        food: Material,
        kg: f64,
    ) -> Result<(), IslandLifeError> {
        let Some(cell) = self.farm_cell() else {
            return Ok(());
        };
        let cell_area_m2 = self.domain.cell_area_m2(DomainLevel::Medium);
        let mut dug = Ok(0.0);
        self.audited(|life, ledger| {
            dug = life.materials.gather_biotic(
                food,
                kg,
                &mut life.ecology,
                cell,
                cell_area_m2,
                ledger,
            );
        })?;
        let dug_kg = dug.map_err(|e| IslandLifeError::Audit(e.to_string()))?;
        self.society.credit_holding(town::ESTATE_FARM, food, dug_kg);
        Ok(())
    }

    /// The month of the year where the island is, from 0 at the start of
    /// January in the south and of July in the north: midsummer is when the
    /// sun is furthest to the island's side of the equator.
    pub(super) fn month_of_the_year(&self) -> f64 {
        let orbit = crate::orbit::step_orbit(&self.canon, self.sim_time_s as f64);
        let round = orbit.mean_anomaly / std::f64::consts::TAU;
        let south = self.domain.profile().reference_latitude_deg < 0.0;
        let midsummer = if south { 0.75 } else { 0.25 };
        (MIDSUMMER_MONTH + 12.0 * (round - midsummer)).rem_euclid(12.0)
    }

    /// Food the town eats on a quiet day (kg C).
    fn town_eats_kgc_per_day(&self) -> Result<f64, IslandLifeError> {
        let mut day_kgc = 0.0;
        for id in self.living().filter(|id| self.townsfolk.contains(*id)) {
            day_kgc += self.quiet_day_kgc(id)?;
        }
        Ok(day_kgc)
    }

    /// Food everybody alive eats on a quiet day (kg C).
    fn everybody_eats_kgc_per_day(&self) -> Result<f64, IslandLifeError> {
        let mut day_kgc = 0.0;
        for id in self.living() {
            day_kgc += self.quiet_day_kgc(id)?;
        }
        Ok(day_kgc)
    }

    /// When there are more to feed than the farm was laid out for, dig
    /// another grower's plot and look for somebody to work it.
    fn break_in_more_ground(&mut self) -> Result<(), IslandLifeError> {
        let everybody_kgc = self.everybody_eats_kgc_per_day()?;
        let year_s = self.canon.orbital_period_s;
        let (Some(stall), Some(models), Some(farm)) = (
            self.stall.as_mut(),
            self.stall_models.as_ref(),
            self.money
                .iter_mut()
                .flat_map(|m| &mut m.enterprises)
                .find(|e| e.name == town::ESTATE_FARM),
        ) else {
            return Ok(());
        };
        let garden = &mut stall.garden;
        let dug_ha = potato_ground_ha(garden);
        let potatoes = garden.seasons.get(&Crop::Potatoes);
        if potatoes.is_some_and(|year| year.fallow * dug_ha >= HA_PER_GROWER) {
            // There is ground to spare already.
            return Ok(());
        }
        let wanted_ha = f64::from(models.growers_for(everybody_kgc, year_s)) * HA_PER_GROWER;
        // One plot at a time, and not while nobody will work the last one.
        let Some(hourly_cents) = farm.staff.iter().map(|s| s.hourly_cents).min() else {
            return Ok(());
        };
        if wanted_ha < dug_ha + HA_PER_GROWER || !farm.vacancies.is_empty() {
            return Ok(());
        }
        garden
            .expand_farm(0.0, &[(Crop::Potatoes, HA_PER_GROWER)])
            .map_err(IslandLifeError::FoodTimber)?;
        farm.open_post(hourly_cents);
        Ok(())
    }

    /// Set how many cows are milked, how much barley and vegetables are grown
    /// and how many young are raised, by who there is to feed. All but the
    /// young grow with the town, and do not shrink.
    fn plan_the_stock(&mut self) -> Result<(), IslandLifeError> {
        let day_kgc = self.town_eats_kgc_per_day()?;
        let mouths = self
            .living()
            .filter(|id| self.townsfolk.contains(*id))
            .count();
        let (Some(stall), Some(models)) = (self.stall.as_mut(), self.stall_models.as_ref()) else {
            return Ok(());
        };
        let wanted = models.vegetable_ha(mouths as f64, self.canon.orbital_period_s);
        for (crop, ha) in &mut stall.garden.farm.crops_ha {
            if let Some((_, wanted_ha)) = wanted.iter().find(|(c, _)| c == crop) {
                *ha = ha.max(*wanted_ha);
            }
        }
        let plan = models.stock_for(day_kgc);
        let garden = &mut stall.garden;
        let per_ha = models.garden.farm.dairy_cows_per_ha;
        let milked = plan.milked.max(garden.farm.dairy_ha * per_ha);
        garden.farm.dairy_ha = milked / per_ha;
        garden.livestock.cows = (models.ewes - milked).max(0.0);
        garden.feed_ha = garden.feed_ha.max(plan.feed_ha);
        let order = garden.livestock.order.get_or_insert_with(Order::default);
        order.cattle_per_year = plan.cattle_per_year;
        order.pigs_per_year = plan.pigs_per_year;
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
        if self.sim_time_s / DAY_S > self.sim_time_s.saturating_sub(dt_s) / DAY_S {
            self.plan_the_stock()?;
            self.break_in_more_ground()?;
        }
        let (month, year_s) = (self.month_of_the_year(), self.canon.orbital_period_s);
        let store_kg = self.stall_kg();
        let eaten_kg =
            self.everybody_eats_kgc_per_day()? / composition(Material::PlantFood).carbon_per_kg;
        if let (Some(stall), Some(models)) = (self.stall.as_mut(), self.stall_models.as_ref()) {
            let garden = &mut stall.garden;
            let is_winter = |garden: &FoodTimberEstate| {
                let potatoes = garden.seasons.get(&Crop::Potatoes);
                potatoes.is_some_and(|year| year.winter)
            };
            let was_winter = is_winter(garden);
            models.turn_the_seasons(&mut garden.seasons, month, year_s);
            // The last of the crop is in: how much to plant of the next.
            if !was_winter && is_winter(garden) {
                let crop_kg = potato_ground_ha(garden)
                    * models.garden.farm.crop_kg_per_ha(Crop::Potatoes)
                    * soil_modifier;
                if let Some(year) = garden.seasons.get_mut(&Crop::Potatoes) {
                    year.fallow = models.fallow(store_kg, crop_kg, eaten_kg, year_s);
                }
            }
        }
        // An animal is killed when the shop has less meat than a few days'.
        let low_kg = self.town_eats_kgc_per_day()? / composition(Material::Meat).carbon_per_kg;
        let shop_is_low = self.stall_meat_kg() < low_kg;
        let mut brought_in = Ok([0.0; 4]);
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
            let order = stall
                .garden
                .livestock
                .order
                .get_or_insert_with(Order::default);
            order.kill = shop_is_low;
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
                .map(|report| {
                    let tended_years = report.step.dt_s / YEAR_S;
                    // The tractor's work on the barley; none without diesel.
                    let diesel_l = stall.garden.feed_ha * models.diesel_l_per_ha * tended_years;
                    let burned_l = life
                        .energy
                        .burn_from_store(FuelKind::Diesel, diesel_l, ledger);
                    if burned_l > 0.0 {
                        stall.feed_kg += stall.garden.feed_ha
                            * models.barley_kg_per_ha
                            * tended_years
                            * soil_modifier
                            * (burned_l / diesel_l);
                    }
                    [
                        report.milk_settled_kg,
                        report.meat_settled_kg,
                        report.vegetables_settled_kg,
                        report.plant_food_settled_kg,
                    ]
                });
            feed_the_stock(
                stall,
                models,
                &mut life.ecology,
                cell,
                cell_area_m2,
                hours,
                ledger,
            );
        })?;
        let brought_in = brought_in.map_err(IslandLifeError::FoodTimber)?;
        for (food, kg) in FOODS.into_iter().zip(brought_in) {
            self.society.credit_holding(town::ESTATE_FARM, food, kg);
        }
        self.fresh_food_gone_off(hours)?;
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

    /// `hours` of the milk, the meat and the vegetables going off, wherever
    /// they are kept.
    fn fresh_food_gone_off(&mut self, hours: u64) -> Result<(), IslandLifeError> {
        let Some(models) = self.stall_models.as_ref() else {
            return Ok(());
        };
        let rates = [
            (Material::Milk, models.milk_off_per_h),
            (Material::Meat, models.meat_off_per_h),
            (Material::Vegetables, models.vegetables_off_per_h),
        ];
        for (food, per_h) in rates {
            let fraction = 1.0 - (-per_h * hours as f64).exp();
            let gone_kg = self.society.lose_share_of_holdings(food, fraction);
            if gone_kg <= 0.0 {
                continue;
            }
            let mut thrown_out = Ok(());
            self.audited(|life, ledger| {
                thrown_out = life.materials.throw_out(food, gone_kg, ledger);
            })?;
            thrown_out.map_err(|e| IslandLifeError::Audit(e.to_string()))?;
        }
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

    /// Milk in the shop (kg).
    pub fn stall_milk_kg(&self) -> f64 {
        self.society.holding(town::ESTATE_FARM, Material::Milk)
    }

    /// Onions and pumpkins in the shop (kg).
    pub fn stall_vegetables_kg(&self) -> f64 {
        self.society
            .holding(town::ESTATE_FARM, Material::Vegetables)
    }

    /// Meat in the shop (kg).
    pub fn stall_meat_kg(&self) -> f64 {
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

    pub(super) fn living(&self) -> impl Iterator<Item = &str> {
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

    /// What `id` would come away from the shop with now, wanting `kgc` of
    /// food: kilograms of each of [`FOODS`].
    fn basket_kg(&self, id: &str, kgc: f64) -> Result<[f64; 4], IslandLifeError> {
        let (Some(models), Some(money)) = (self.stall_models.as_ref(), self.money.as_ref()) else {
            return Ok([0.0; 4]);
        };
        let cents = money
            .ledger
            .balance(&Holder::Person(self.purse_of(id)))
            .max(0) as f64;
        let [milk_kgc, meat_kgc, vegetable_kgc, potato_kgc] =
            FOODS.map(|food| composition(food).carbon_per_kg);
        let (milk_stock, meat_stock) = (self.stall_milk_kg(), self.stall_meat_kg());
        let vegetable_stock = self.stall_vegetables_kg();
        // The founders' pantry keeps only potatoes and what they gather.
        if !self.townsfolk.contains(id) {
            let potatoes = (kgc / potato_kgc)
                .min(self.stall_kg())
                .min(cents / models.cents_per_kg);
            return Ok([0.0, 0.0, 0.0, potatoes]);
        }
        let sold = |kg: f64| if kg >= SMALLEST_SALE_KG { kg } else { 0.0 };
        if self.stall_kg() < SMALLEST_SALE_KG {
            // No potatoes to be had: meat, then milk, then vegetables.
            let meat = sold(
                (kgc / meat_kgc)
                    .min(meat_stock)
                    .min(cents / models.meat_cents_per_kg),
            );
            let milk = sold(
                ((kgc - meat * meat_kgc) / milk_kgc)
                    .min(milk_stock)
                    .min((cents - meat * models.meat_cents_per_kg) / models.milk_cents_per_kg),
            );
            let paid = meat * models.meat_cents_per_kg + milk * models.milk_cents_per_kg;
            let vegetables = sold(
                ((kgc - meat * meat_kgc - milk * milk_kgc) / vegetable_kgc)
                    .min(vegetable_stock)
                    .min((cents - paid) / models.vegetable_cents_per_kg),
            );
            return Ok([milk, meat, vegetables, 0.0]);
        }
        let members = self
            .town_household(id)
            .and_then(|household| self.town_households().remove(&household))
            .unwrap_or_default();
        let spare = cents - self.month_of_food_cents(&members, money.month_s)? as f64;
        let milk = sold(
            (MILK_SHARE * kgc / milk_kgc)
                .min(milk_stock)
                .min(spare / models.milk_cents_per_kg),
        );
        let spare = spare - milk * models.milk_cents_per_kg;
        let wanted_kg = members.len() as f64 * models.vegetables_kg_per_day * SHOPPING_DAYS;
        let vegetables = sold(
            wanted_kg
                .min((kgc - milk * milk_kgc) / vegetable_kgc)
                .min(vegetable_stock)
                .min(spare / models.vegetable_cents_per_kg),
        );
        let spare = spare - vegetables * models.vegetable_cents_per_kg;
        let meat = sold(
            (kgc / SHOPPING_DAYS / meat_kgc)
                .min(meat_stock)
                .min(spare / models.meat_cents_per_kg),
        );
        let paid = milk * models.milk_cents_per_kg
            + vegetables * models.vegetable_cents_per_kg
            + meat * models.meat_cents_per_kg;
        let others_kgc = milk * milk_kgc + meat * meat_kgc + vegetables * vegetable_kgc;
        let potatoes = ((kgc - others_kgc) / potato_kgc)
            .min(self.stall_kg())
            .min((cents - paid) / models.cents_per_kg)
            .max(0.0);
        Ok([milk, meat, vegetables, potatoes])
    }

    /// Whether `id` could pay for the least anyone buys of something there.
    fn can_afford_food(&self, id: &str) -> bool {
        let (Some(models), Some(money)) = (self.stall_models.as_ref(), self.money.as_ref()) else {
            return false;
        };
        let cents = money.ledger.balance(&Holder::Person(self.purse_of(id))) as f64;
        let least = |stock_kg: f64, cents_per_kg: f64| {
            stock_kg >= SMALLEST_SALE_KG && cents >= SMALLEST_SALE_KG * cents_per_kg
        };
        least(self.stall_kg(), models.cents_per_kg)
            || (self.townsfolk.contains(id)
                && (least(self.stall_meat_kg(), models.meat_cents_per_kg)
                    || least(self.stall_milk_kg(), models.milk_cents_per_kg)
                    || least(self.stall_vegetables_kg(), models.vegetable_cents_per_kg)))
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
        let load_kg = self.basket_kg(id, wanted_kgc)?.iter().sum();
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
        let basket = self.basket_kg(id, wanted_kgc)?;
        let now_s = self.sim_time_s;
        let buyer = Holder::Person(self.purse_of(id));
        let mut bought = false;
        for (food, kg) in FOODS.into_iter().zip(basket) {
            let (Some(models), Some(money)) = (self.stall_models.as_ref(), self.money.as_mut())
            else {
                return Ok(());
            };
            let (cents_per_kg, name) = match food {
                Material::Milk => (models.milk_cents_per_kg, "milk"),
                Material::Meat => (models.meat_cents_per_kg, "meat"),
                Material::Vegetables => (models.vegetable_cents_per_kg, "vegetables"),
                _ => (models.cents_per_kg, "potatoes"),
            };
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A farm worked all it wants makes one crop a year, all of it dug
    /// between December and March, and it takes the hours it should.
    #[test]
    fn potatoes_are_planted_in_spring_and_dug_by_the_end_of_summer() {
        let library = ReferenceLibrary::load(&crate::validation::default_reference_dir()).unwrap();
        let models = StallModels::from_reference(&library).unwrap();
        let config = MinimalStartConfig {
            dairy_ha: 0.0,
            crops_ha: vec![(Crop::Potatoes, 2.0)],
            ewes: 0.0,
            cows: 0.0,
            sows: 0.0,
            plantation_ha: 0.0,
            sawmill_capacity_m3_per_year: 0.0,
            dairy_product: Product::Butter,
            fishery: None,
        };
        let mut garden = FoodTimberEstate::minimal_start(&models.garden, config).unwrap();
        let year_s = 37_349_219.0;
        let steps = 12_000;
        let dt_s = year_s / f64::from(steps);
        let (mut hours, mut dug_by_month) = (0.0, [0.0; 12]);
        // From the start of April, when the last crop is in.
        for step in 0..steps {
            let month = (3.0 + 12.0 * f64::from(step) / f64::from(steps)) % 12.0;
            models.turn_the_seasons(&mut garden.seasons, month, year_s);
            hours += garden.hours_per_year(&models.garden) * dt_s / YEAR_S;
            let before = garden.total_harvested_crop_kg;
            garden.step(&models.garden, dt_s, 0.0).unwrap();
            dug_by_month[month as usize] += garden.total_harvested_crop_kg - before;
        }
        let crop = 2.0 * (10_730.0 - 1_592.1);
        let dug = garden.total_harvested_crop_kg;
        assert!((dug - crop).abs() < 0.01 * crop, "{dug} of {crop} kg");
        for (month, kg) in dug_by_month.iter().enumerate() {
            let season = month == 11 || month < 3;
            assert_eq!(*kg > 0.0, season, "{kg} kg in month {month}");
        }
        let labour = 2.0 * 154.19 * 8.0;
        assert!((hours - labour).abs() < 0.01 * labour, "{hours} h");

        // Ground nobody dug over in winter grows nothing.
        let mut idle = BTreeMap::new();
        models.turn_the_seasons(&mut idle, 8.0, year_s);
        let idle = &idle[&Crop::Potatoes];
        assert!(idle.growing > 1.0 && idle.dug_over == 0.0);
    }

    /// With a full store the farm plants less, and it never leaves itself
    /// short: year after year there is enough at the thinnest and the pile
    /// does not grow.
    #[test]
    fn the_farm_plants_only_what_the_store_will_be_short_of() {
        let library = ReferenceLibrary::load(&crate::validation::default_reference_dir()).unwrap();
        let models = StallModels::from_reference(&library).unwrap();
        let year_s = 37_349_219.0;
        let year_days = year_s / DAY_S as f64;
        let eaten_kg = 150.0;
        let crop_kg = TO_SPARE * eaten_kg * year_days;
        assert_eq!(models.fallow(0.0, crop_kg, eaten_kg, year_s), 0.0);
        assert_eq!(models.fallow(1.0e6, crop_kg, eaten_kg, year_s), 1.0);
        let some = models.fallow(1.2 * crop_kg, crop_kg, eaten_kg, year_s);
        assert!(some > 0.1 && some < 0.9, "{some}");

        // People who eat three quarters of what was reckoned on, and a store
        // that starts with a full crop.
        let good_a_day = (-models.going_bad_per_h * 24.0).exp();
        let (digging, mut store_kg) = (year_days / 3.0, crop_kg);
        for year in 0..20 {
            let planted = 1.0 - models.fallow(store_kg, crop_kg, eaten_kg, year_s);
            let mut least_kg = store_kg;
            for day in 0..year_days as u32 {
                store_kg = store_kg * good_a_day - 0.75 * eaten_kg;
                least_kg = least_kg.min(store_kg);
                if f64::from(day) >= year_days - digging {
                    store_kg += planted * crop_kg / digging;
                }
            }
            assert!(least_kg > 0.0, "year {year}: {least_kg} kg");
            assert!(store_kg < 1.25 * crop_kg, "year {year}: {store_kg} kg");
        }
    }

    /// Onions go in from May and come up in January; pumpkins are planted in
    /// spring. Both make a full crop, enough to last till the next.
    #[test]
    fn vegetables_keep_their_own_seasons_and_last_the_year() {
        let library = ReferenceLibrary::load(&crate::validation::default_reference_dir()).unwrap();
        let models = StallModels::from_reference(&library).unwrap();
        let year_s = 37_349_219.0;
        let planted = models.vegetable_ha(50.0, year_s);
        let (steps, mut dug) = (12_000, [[0.0; 12]; 2]);
        let dt_s = year_s / f64::from(steps);
        for (i, (crop, ha)) in planted.iter().enumerate() {
            let season = models.seasons.iter().find(|s| s.crop == *crop).unwrap();
            let mut year = season.at(3.0, year_s);
            for step in 0..steps {
                let month = (3.0 + 12.0 * f64::from(step) / f64::from(steps)) % 12.0;
                year.becomes(season.at(month, year_s));
                let even_kg = ha * models.garden.farm.crop_kg_per_ha(*crop) * dt_s / YEAR_S;
                dug[i][month as usize] += year.grow_and_dig(even_kg, dt_s);
            }
            let (got, full): (f64, _) = (
                dug[i].iter().sum(),
                ha * models.garden.farm.crop_kg_per_ha(*crop),
            );
            assert!(
                (got - full).abs() < 0.01 * full,
                "{crop:?}: {got} of {full} kg"
            );
        }
        for (month, (onions, pumpkins)) in dug[0].iter().zip(&dug[1]).enumerate() {
            assert_eq!(*onions > 0.0, month < 2, "onions in month {month}");
            assert_eq!(*pumpkins > 0.0, month < 3, "pumpkins in month {month}");
        }
        // Eaten at what people want, and going bad meanwhile, the store is
        // empty as the next crop comes in.
        let mut left: f64 = dug.iter().flatten().sum();
        let hours = (year_s / 3_600.0) as u32;
        for _ in 0..hours {
            left -= left * models.vegetables_off_per_h + 50.0 * models.vegetables_kg_per_day / 24.0;
        }
        assert!(
            left.abs() < 0.02 * dug.iter().flatten().sum::<f64>(),
            "{left} kg"
        );
    }

    /// On bare ground with an empty barn the cows dry up and the young stop
    /// growing; on grass and barley they do neither.
    #[test]
    fn animals_with_nothing_to_eat_give_no_milk_and_do_not_grow() {
        let mut life = super::super::illness::tests::island();
        let cell = life.farm_cell().expect("a farm");
        let calf = Cohort {
            head: 2.0,
            born_s: 0.0,
        };
        let garden = |life: &mut IslandLife| {
            let garden = &mut life.stall.as_mut().unwrap().garden;
            garden.livestock.calves = vec![calf.clone()];
            garden.livestock.piglets = vec![calf.clone()];
            garden.record_work(200.0);
        };
        let milk = |life: &IslandLife| life.stall.as_ref().unwrap().garden.total_harvested_milk_kg;
        let hour = |life: &mut IslandLife| {
            life.sim_time_s += GARDEN_STEP_S;
            life.garden_step(GARDEN_STEP_S).unwrap();
        };
        let before = milk(&life);
        garden(&mut life);
        hour(&mut life);
        assert!(milk(&life) > before, "they are milked");
        let fed = life.stall.as_ref().unwrap().garden.livestock.clone();
        assert_eq!(fed.order.unwrap().short_of_grass, 0.0);
        assert_eq!((fed.calves[0].born_s, fed.piglets[0].born_s), (0.0, 0.0));

        *life.ecology.biomass_kgc_m2.get_mut(cell.0, cell.1) = 0.0;
        life.stall.as_mut().unwrap().feed_kg = 0.0;
        life.stall.as_mut().unwrap().garden.feed_ha = 0.0;
        garden(&mut life);
        // The grass is found gone in the first hour.
        hour(&mut life);
        life.stall.as_mut().unwrap().garden.record_work(200.0);
        *life.ecology.biomass_kgc_m2.get_mut(cell.0, cell.1) = 0.0;
        let before = milk(&life);
        hour(&mut life);
        assert_eq!(milk(&life), before, "no grass, no milk");
        let hungry = &life.stall.as_ref().unwrap().garden.livestock;
        assert_eq!(hungry.calves[0].born_s, 7_200.0);
        assert!(hungry.order.unwrap().hungry);
    }

    #[test]
    fn the_island_starts_late_in_march_and_midsummer_is_in_december() {
        let mut life = super::super::illness::tests::island();
        let month = life.month_of_the_year();
        assert!((2.5..3.0).contains(&month), "{month}");
        life.sim_time_s = (0.75 * life.canon.orbital_period_s) as u64;
        let month = life.month_of_the_year();
        assert!((11.5..11.8).contains(&month), "{month}");
    }
}
