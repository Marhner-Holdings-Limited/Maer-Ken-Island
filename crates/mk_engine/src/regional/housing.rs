//! The town's homes: a roof, power from the town's hydro plant, and the
//! rent and power bills that come with them (Phase 4b Tasks 3, 7 and 8).
//!
//! Every founding household has a home of its own on the town's cell, let to
//! it by the founders' Gem Homes. The homes were built before the simulation
//! began, like the founders' estate.
//!
//! - **Power** comes from the town-sized plant sited on the estate's river
//!   (`property::EstateHydro::town`) down a line to the town. A home draws
//!   the average New Zealand connection's electricity
//!   (`household_electricity_kwh_per_icp_2024`) while anyone lives in it and
//!   it is connected; its meter turns only for what the plant delivers.
//! - **Bills** come once a month: rent and the power metered. Rent is a
//!   quarter of what the household was paid that month
//!   (`income_related_rent_share_nz_2026`; owner, 2026-12-28), and never more
//!   than the national median (`median_weekly_rent_nz_2026_09`). The adults
//!   of a household pay between them, but keep back a month's food first.
//! - **Falling behind**: power is cut after a month with nothing paid (the
//!   owner's rule). Rent a month overdue is written up by whoever keeps Gem
//!   Homes' books. Nobody is ever put out by the world: that takes a person
//!   who chooses to do it (`TimedActionRequest::EvictTenant`), and a
//!   write-up to do it from. The home stays empty and the debt stays theirs:
//!   once they have paid it off, and are being paid again, they rent it back.
//!
//! Water is piped to them from the river ([`super::town_water`]).

use std::collections::{BTreeMap, BTreeSet};

use mk_core::human::{BiologicalSex, HumanStatus};
use mk_island::DomainLevel;
use serde::{Deserialize, Serialize};

use super::bottled_gas::HomeGas;
use super::economy::enterprise::PAY_PERIOD_S;
use super::economy::island::Tenancy;
use super::economy::market::Meters;
use super::economy::money::{annuity_instalment, BillingAccount, Cents, Holder, CENTS_PER_DOLLAR};
use super::embodiment::{CognitionProvider, MINIMUM_ADULT_CONSENT_AGE_YEARS};
use super::energy::HydroSupply;
use super::home_fires::HomeFire;
use super::hydrology::{discharge_m3_s, Diversion};
use super::industry::grid::Line;
use super::industry::hydro_sites::{site_for_powerhouse, site_on_same_river, HydroSite};
use super::labour::LabourError;
use super::life::{answers_the_body, IslandLife, IslandLifeError, EMPTY_POT_KG};
use super::materials::{composition, Material};
use super::town;
use crate::humans::feelings;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

pub(super) const SECONDS_PER_YEAR: f64 = 365.25 * 86_400.0;
const SECONDS_PER_WEEK: f64 = 7.0 * 86_400.0;

/// How much more than its homes draw a new plant for the town is built for. A
/// choice, as for the farm's food.
const POWER_TO_SPARE: f64 = 1.25;

/// The plant is throttled by halves, never below a sixteenth of its flow. A
/// choice; what is left over goes to its ballast load.
const THROTTLE_STEPS: u32 = 4;

/// What a home costs and uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HousingModels {
    /// What the home would let for: the most anybody is charged.
    pub market_rent_cents_per_week: f64,
    /// The share of a household's pay that goes on rent.
    pub rent_share_of_pay: f64,
    /// Average draw of an occupied, connected home (kW): its lights and
    /// appliances, since the log burner cooks, heats and warms the water.
    pub home_kw: f64,
    /// Time it takes to prepare a person's food for a day (s), and the
    /// effort (MET).
    pub cooking_s_per_person_day: f64,
    pub cooking_met: f64,
}

impl HousingModels {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let point = |key: &str| {
            library
                .item(ReferenceDomain::Industry, key)
                .and_then(|i| i.point())
                .ok_or_else(|| format!("industry/{key} is missing"))
        };
        Ok(Self {
            market_rent_cents_per_week: point("median_weekly_rent_nz_2026_09")?
                * CENTS_PER_DOLLAR as f64,
            rent_share_of_pay: point("income_related_rent_share_nz_2026")?,
            home_kw: point("household_electricity_kwh_per_icp_2024")?
                * Self::lights_and_appliances(library)?
                * 3_600.0
                / SECONDS_PER_YEAR,
            cooking_s_per_person_day: library
                .item(ReferenceDomain::Industry, "food_preparation")
                .and_then(|i| i.table())
                .and_then(|t| t.get("everybody", "hours"))
                .ok_or("industry/food_preparation is missing")?
                * 3_600.0,
            cooking_met: point("cooking_met")?,
        })
    }

    /// The share of a house's electricity that is not for heating, hot water
    /// or cooking (HEEP), taking all the cooking HEEP measured as electric.
    fn lights_and_appliances(library: &ReferenceLibrary) -> Result<f64, String> {
        let share = |key: &str, row: &str, column: &str| {
            library
                .item(ReferenceDomain::Industry, key)
                .and_then(|i| i.table())
                .and_then(|t| t.get(row, column))
                .map(|percent| percent / 100.0)
                .ok_or_else(|| format!("industry/{key}/{row} is missing"))
        };
        let of_all = |row: &str| share("heep_end_use_split", row, "Share (%)");
        let kept = of_all("Lighting")? + of_all("Refrigeration")? + of_all("Other appliances")?;
        let on_wood = of_all("Range (cooking)")?
            + of_all("Space heating")?
                * share("heep_space_heating_fuel", "Electricity", "Share (%)")?
            + of_all("Hot water")? * share("heep_water_heating_fuel", "Electricity", "Share (%)")?;
        Ok(kept / (kept + on_wood))
    }

    /// The month's rent for a household paid `earned` in it.
    pub fn rent_cents_per_month(&self, month_s: u64, earned: Cents) -> Cents {
        let market = self.market_rent_cents_per_week * month_s as f64 / SECONDS_PER_WEEK;
        (earned.max(0) as f64 * self.rent_share_of_pay)
            .min(market)
            .round() as Cents
    }
}

/// Buying a home, and what the bank asks of whoever does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HomeSaleModels {
    /// What a home sells for on the market: the most anybody is asked for.
    pub market_price_cents: Cents,
    /// What one sells for here, in years of the middle household's pay.
    pub years_of_pay: f64,
    /// The most the bank lends of the price, 0 to 1.
    pub max_loan_to_value: f64,
    /// The most it lends of a year's gross pay.
    pub max_debt_to_income: f64,
}

/// How long a mortgage runs. A choice: 30 years is the usual longest term.
const MORTGAGE_MONTHS: u32 = 360;

impl HomeSaleModels {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let point = |key: &str| {
            library
                .item(ReferenceDomain::Industry, key)
                .and_then(|i| i.point())
                .ok_or_else(|| format!("industry/{key} is missing"))
        };
        Ok(Self {
            market_price_cents: (point("median_house_price_nz_2025_12")? * CENTS_PER_DOLLAR as f64)
                .round() as Cents,
            years_of_pay: point("affordable_median_multiple")?,
            max_loan_to_value: point("owner_occupier_loan_to_value_limit_2025")?,
            max_debt_to_income: point("owner_occupier_debt_to_income_limit_2024")?,
        })
    }

    /// What a home sells for where households are paid `yearly_pay`, each.
    /// Nobody having been paid, it is what the market asks.
    pub fn price_cents(&self, mut yearly_pay: Vec<f64>) -> Cents {
        yearly_pay.retain(|pay| *pay > 0.0);
        if yearly_pay.is_empty() {
            return self.market_price_cents;
        }
        yearly_pay.sort_by(f64::total_cmp);
        let half = yearly_pay.len() / 2;
        let middle = if yearly_pay.len() % 2 == 1 {
            yearly_pay[half]
        } else {
            (yearly_pay[half - 1] + yearly_pay[half]) / 2.0
        };
        ((middle * self.years_of_pay).round() as Cents).min(self.market_price_cents)
    }

    /// What somebody holding `held` and earning `yearly_pay` would have to
    /// borrow to buy at `price`, or None if the bank would refuse them.
    pub fn loan_cents(&self, price: Cents, held: Cents, yearly_pay: f64) -> Option<Cents> {
        let loan = (price - held.max(0)).max(0);
        let allowed =
            (price as f64 * self.max_loan_to_value).min(yearly_pay * self.max_debt_to_income);
        (loan as f64 <= allowed).then_some(loan)
    }
}

/// One household's home.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TownHome {
    /// The founding household it was let to (`town-<n>`).
    pub household: String,
    pub bedrooms: u8,
    pub tenancy: Tenancy,
    pub meters: Meters,
    pub power_bill: BillingAccount,
    /// Water and wastewater.
    pub water_bill: BillingAccount,
    /// Consultations with the doctor its people have come to need.
    pub care_due: f64,
    /// What is left in the bottle of gas its people bought to cook on.
    #[serde(default)]
    pub gas: HomeGas,
    /// Its log burner, which every home starts with.
    #[serde(default)]
    pub fire: HomeFire,
    /// What is on the cooker, or cooked and not yet eaten.
    #[serde(default, skip_serializing_if = "TownKitchen::is_bare")]
    pub kitchen: TownKitchen,
    /// Who bought it from the founders, if anybody has: it pays no rent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// A cottage on the founders' estate, which goes with the job: no rent,
    /// its power and water paid for by Gem-D, and not for sale (owner, 2026-10-13 and 2026-12-31).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_estate: bool,
}

impl TownHome {
    /// Let it to `tenant`, who starts with nothing owed.
    pub(super) fn let_afresh(&mut self, tenant: &str) {
        self.tenancy = Tenancy::new(self.tenancy.house_label.clone(), tenant, 0);
        self.power_bill = BillingAccount::new();
        self.water_bill = BillingAccount::new();
        self.care_due = 0.0;
    }
}

/// Food in a town home between the larder and the table (kg C, since a meal
/// may be of potatoes or of meat).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TownKitchen {
    pub cooked_kgc: f64,
    pub on_the_cooker: Option<TownDish>,
}

/// Food being cooked in a town home.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TownDish {
    pub food_kgc: f64,
    /// Work it still needs (s).
    pub left_s: f64,
    /// When somebody last saw to it, so that two cooks are no quicker.
    pub tended_at_s: u64,
}

impl TownKitchen {
    fn is_bare(&self) -> bool {
        *self == Self::default()
    }
}

/// The town's plant and the line from it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TownPower {
    pub supply: HydroSupply,
    /// Water going through it now (m^3/s).
    pub taken_m3_s: f64,
    /// Totals since it was switched on (kWh).
    pub generated_kwh: f64,
    pub sold_kwh: f64,
    pub line_loss_kwh: f64,
    pub ballast_kwh: f64,
    pub unmet_kwh: f64,
    /// How worn the turbine is.
    pub wear: super::industry::hydro::HydroPlantState,
}

/// Every home in the town.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TownHousing {
    pub homes: Vec<TownHome>,
    pub power: Option<TownPower>,
    /// Households put out of their home that friends have taken in, by whose
    /// home they are staying in.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub guests: BTreeMap<String, String>,
    /// Those who live somewhere else than the household they came or were
    /// born into, by the household whose home it was (D93).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub moved: BTreeMap<String, String>,
    /// Cleaning and washing waiting to be done at the founders' house (s).
    #[serde(default, skip_serializing_if = "nothing_waiting")]
    pub(super) founders_housework_s: f64,
    /// Work waiting for the town's own staff (s), by the business it is at.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) work_waiting_s: BTreeMap<String, f64>,
    /// Hours put into the home the forester is building.
    #[serde(default, skip_serializing_if = "nothing_waiting")]
    pub home_built_h: f64,
}

fn nothing_waiting(s: &f64) -> bool {
    *s == 0.0
}

impl TownHousing {
    /// Whose home `household` lives in: the friends' who took it in, or its
    /// own.
    pub(super) fn under_whose_roof<'a>(&'a self, household: &'a str) -> &'a str {
        self.guests.get(household).map_or(household, String::as_str)
    }

    pub fn home(&self, label: &str) -> Option<&TownHome> {
        self.homes.iter().find(|h| h.tenancy.house_label == label)
    }

    /// Carbon in the homes' gas bottles (kg C).
    pub(super) fn gas_kgc(&self) -> f64 {
        self.homes.iter().map(|h| h.gas.kgc).sum()
    }
}

impl TownPower {
    fn new(supply: HydroSupply, wear: super::industry::hydro::HydroPlantState) -> Self {
        Self {
            supply,
            taken_m3_s: 0.0,
            generated_kwh: 0.0,
            sold_kwh: 0.0,
            line_loss_kwh: 0.0,
            ballast_kwh: 0.0,
            unmet_kwh: 0.0,
            wear,
        }
    }

    /// Run for `hours` on the river's present flow to serve `demand_kw` at
    /// the town. Returns the share of the demand that arrived, 0 to 1.
    fn run(&mut self, river_m3_s: f64, demand_kw: f64, hours: f64) -> f64 {
        self.supply.river_m3_s = river_m3_s;
        self.taken_m3_s = 0.0;
        if demand_kw <= 0.0 || hours <= 0.0 {
            return 0.0;
        }
        let design = &self.supply.site.design;
        let mut flow = self.supply.diverted_m3_s();
        for _ in 0..THROTTLE_STEPS {
            let less = 0.5 * flow;
            if self.supply.line.delivered_kw(design.output_kw(less)) < demand_kw {
                break;
            }
            flow = less;
        }
        let generated_kw = design.output_kw(flow);
        let sent_kw = self
            .supply
            .line
            .sent_for_kw(demand_kw)
            .map_or(generated_kw, |kw| kw.min(generated_kw));
        let arrived_kw = self.supply.line.delivered_kw(sent_kw).min(demand_kw);
        if generated_kw > 0.0 {
            self.wear.runs_for(hours);
        }
        self.taken_m3_s = if generated_kw > 0.0 { flow } else { 0.0 };
        self.generated_kwh += generated_kw * hours;
        self.sold_kwh += arrived_kw * hours;
        self.line_loss_kwh += (sent_kw - arrived_kw).max(0.0) * hours;
        self.ballast_kwh += (generated_kw - sent_kw) * hours;
        self.unmet_kwh += (demand_kw - arrived_kw) * hours;
        arrived_kw / demand_kw
    }

    /// The water it takes out of the river between intake and tailrace.
    pub(super) fn diversion(&self, cols: usize) -> Diversion {
        let (ir, ic) = self.supply.site.intake_cell;
        let (tr, tc) = self.supply.site.powerhouse_cell;
        Diversion {
            intake: (ir * cols + ic) as u32,
            tailrace: (tr * cols + tc) as u32,
            flow_m3_s: self.taken_m3_s,
        }
    }
}

fn missing(what: String) -> IslandLifeError {
    IslandLifeError::Labour(LabourError::MissingReference(what))
}

impl IslandLife {
    pub(super) fn housing_models(&self) -> Result<HousingModels, IslandLifeError> {
        HousingModels::from_reference(self.labour.library()).map_err(missing)
    }

    /// Where a plant of `target_kw` would go on the river `near` is on: with
    /// the same powerhouse if that will do.
    fn site_for_the_town(&self, near: &HydroSite, target_kw: f64) -> Option<HydroSite> {
        let (land, domain) = (&self.physical, &self.domain);
        site_for_powerhouse(land, domain, near.powerhouse_cell, target_kw)
            .or_else(|| site_on_same_river(land, domain, near, target_kw))
    }

    /// The plant at `site` and a line from it to the town at `cell`.
    fn supply_from(&self, site: HydroSite, cell: (usize, usize)) -> HydroSupply {
        let medium = DomainLevel::Medium;
        let (r, c) = site.powerhouse_cell;
        let (px, py) = self.domain.cell_center_m(medium, r, c);
        let (tx, ty) = self.domain.cell_center_m(medium, cell.0, cell.1);
        let length_km = (px - tx).hypot(py - ty) / 1_000.0;
        HydroSupply {
            line: Line::design(0, 1, site.design.rated_kw, length_km),
            site,
            river_m3_s: 0.0,
        }
    }

    /// The plant the town has outgrown its own for: one on the same river
    /// with a quarter more than its homes would draw. None while the one it
    /// has is enough, or if the river will not carry a bigger one.
    pub(super) fn bigger_plant_wanted(&self) -> Result<Option<HydroSupply>, IslandLifeError> {
        let Some((housing, cell)) = self.housing.as_ref().zip(self.town_cell) else {
            return Ok(None);
        };
        let Some(power) = housing.power.as_ref() else {
            return Ok(None);
        };
        let lived_in = self.town_households();
        let homes = housing
            .homes
            .iter()
            .filter(|h| lived_in.contains_key(&h.household))
            .count();
        let drawn_kw = homes as f64 * self.housing_models()?.home_kw;
        let now = &power.supply;
        if now.line.delivered_kw(now.site.design.rated_kw) >= drawn_kw {
            return Ok(None);
        }
        let target_kw = POWER_TO_SPARE * drawn_kw;
        Ok(self
            .site_for_the_town(&now.site, target_kw)
            .map(|site| self.supply_from(site, cell))
            .filter(|new| new.line.delivered_kw(new.site.design.rated_kw) > drawn_kw))
    }

    /// Let a home to each of the town's founding households and connect the
    /// town's plant, on an island that has a town and no homes yet.
    pub(super) fn install_housing(&mut self) -> Result<(), IslandLifeError> {
        let Some(cell) = self.town_cell.filter(|_| self.housing.is_none()) else {
            return Ok(());
        };
        let staff = self.estate_households();
        let Some(money) = self.money.as_mut() else {
            return Ok(());
        };
        money.register_enterprise(town::HOMES);
        let mut households: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for id in &self.townsfolk {
            if let Some(n) = town::household_of(id)
                .and_then(|h| h.strip_prefix("town-"))
                .and_then(|n| n.parse().ok())
            {
                households.entry(n).or_default().push(id.clone());
            }
        }
        let homes: Vec<TownHome> = households
            .into_iter()
            .map(|(n, members)| TownHome {
                household: format!("town-{n}"),
                on_estate: staff.contains(&n),
                bedrooms: if staff.contains(&n) {
                    town::cottage_bedrooms_for(members.len())
                } else {
                    town::bedrooms_for(members.len())
                },
                // The household's worker was settled first.
                // Nobody has been paid yet; the first month's end sets the rent.
                tenancy: Tenancy::new(
                    if staff.contains(&n) {
                        town::cottage_label(n)
                    } else {
                        format!("Town House {n}")
                    },
                    format!("town-{n}-0"),
                    0,
                ),
                meters: Meters::default(),
                power_bill: BillingAccount::new(),
                water_bill: BillingAccount::new(),
                care_due: 0.0,
                gas: HomeGas::default(),
                fire: HomeFire::default(),
                kitchen: TownKitchen::default(),
                owner: None,
            })
            .collect();
        // Just big enough for the town there is (owner, 2026-11-28).
        let target_kw = POWER_TO_SPARE * homes.len() as f64 * self.housing_models()?.home_kw;
        let site = self.placed.hydro.as_ref().and_then(|h| h.town.as_ref());
        let site = site.map(|site| {
            self.site_for_the_town(site, target_kw)
                .unwrap_or_else(|| site.clone())
        });
        let wear = self.new_plant_wear()?;
        let power = site.map(|site| TownPower::new(self.supply_from(site, cell), wear));
        if let Some(money) = self.money.as_mut().filter(|_| power.is_some()) {
            money.register_enterprise(town::POWER);
        }
        self.housing = Some(TownHousing {
            homes,
            power,
            guests: BTreeMap::new(),
            moved: BTreeMap::new(),
            founders_housework_s: 0.0,
            work_waiting_s: BTreeMap::new(),
            home_built_h: 0.0,
        });
        Ok(())
    }

    /// Write down whose children the town's first children are: the couple
    /// whose household they came with (`town::settle` draws them from the
    /// mother's age). Without it nobody nurses them, they follow nobody and
    /// brother and sister are strangers. Islands founded before this was
    /// recorded get it within the hour. Returns whose were written down.
    pub(super) fn record_town_parentage(&mut self) -> Vec<String> {
        let mut born = Vec::new();
        for child in self.humans.registry.iter() {
            let id = child.agent_id();
            let member = id.rsplit_once('-').and_then(|(_, n)| n.parse::<u32>().ok());
            let (Some(household), Some(2..)) = (super::town::household_of(id), member) else {
                continue;
            };
            if child.parent_agent_ids().is_some() || child.profile.canonical_schema.is_none() {
                continue;
            }
            let couple = [format!("{household}-0"), format!("{household}-1")];
            let of_sex = |sex: BiologicalSex| {
                couple.iter().find(|p| {
                    self.humans
                        .registry
                        .get_human(p)
                        .is_some_and(|h| *h.biological_sex() == sex)
                })
            };
            if let (Some(father), Some(mother)) =
                (of_sex(BiologicalSex::Male), of_sex(BiologicalSex::Female))
            {
                born.push((id.to_string(), father.clone(), mother.clone()));
            }
        }
        let recorded = born.iter().map(|(id, _, _)| id.clone()).collect();
        for (id, father_id, mother_id) in born {
            let Some(child) = self.humans.registry.get_human_mut(&id) else {
                continue;
            };
            let birth_timestamp = child.profile.core_identity.birth_timestamp.clone();
            if let Some(schema) = child.profile.canonical_schema.as_mut() {
                schema
                    .reproductive_systems
                    .genetics_system
                    .birth_records
                    .push(mk_core::human::schema::BirthRecordSchema {
                        // Not `birth_`: that is for births on the island.
                        birth_id: format!("arrived_{id}"),
                        genotype_id: format!("genotype_{id}"),
                        father_id,
                        mother_id,
                        birth_timestamp,
                        agent_id: id,
                        mutations: Vec::new(),
                    });
            }
            child.reproduction.birth_record_count += 1;
        }
        recorded
    }

    /// Islands founded before that also gave the town's children the bodies
    /// of the adults they will be. Give each the body of its age, and the
    /// ledger the carbon of that body.
    pub(super) fn mend_old_town_children(&mut self) {
        for id in self.record_town_parentage() {
            let Some(child) = self.humans.registry.get_human_mut(&id) else {
                continue;
            };
            let age = child.development.age_years;
            if age >= crate::humans::growth::ADULT_AGE_YEARS {
                continue;
            }
            let sex = *child.biological_sex();
            let grown = crate::humans::body::BodySnapshot::from_profile(&child.profile);
            child.body.height_cm =
                grown.height_cm * crate::humans::growth::height_fraction(sex, age);
            child.body.weight_kg =
                grown.weight_kg * crate::humans::growth::weight_fraction(sex, age);
            child.refresh_phase11_layers();
            let weight_kg = child.body.weight_kg;
            self.materials.correct_body(&id, weight_kg);
        }
    }

    /// The living members of each town household, by household.
    pub fn town_households(&self) -> BTreeMap<String, Vec<String>> {
        let mut households: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for human in self.humans.registry.iter() {
            if !matches!(human.profile.status, HumanStatus::Alive) {
                continue;
            }
            if let Some(household) = self.town_household(human.agent_id()) {
                households
                    .entry(household)
                    .or_default()
                    .push(human.agent_id().to_string());
            }
        }
        for members in households.values_mut() {
            members.sort();
        }
        households
    }

    /// Everyone living who has a home in the town or a cottage on the estate,
    /// and the cell it stands on.
    pub(super) fn housed_in_town(&self) -> BTreeMap<String, (usize, usize)> {
        let Some(housing) = self.housing.as_ref() else {
            return BTreeMap::new();
        };
        let let_to: BTreeSet<&str> = housing
            .homes
            .iter()
            .filter(|h| !h.tenancy.evicted)
            .map(|h| h.household.as_str())
            .collect();
        self.town_households()
            .into_iter()
            .filter(|(household, _)| let_to.contains(housing.under_whose_roof(household)))
            .filter_map(|(household, members)| Some((self.household_cell(&household)?, members)))
            .flat_map(|(cell, members)| members.into_iter().map(move |id| (id, cell)))
            .collect()
    }

    /// The cell `household` lives on: the farm's for those in the estate's
    /// cottages, the town's for everybody else.
    pub(super) fn household_cell(&self, household: &str) -> Option<(usize, usize)> {
        let in_a_cottage = self.housing.as_ref().is_some_and(|housing| {
            let roof = housing.under_whose_roof(household);
            housing
                .homes
                .iter()
                .any(|h| h.household == roof && h.on_estate)
        });
        if in_a_cottage {
            self.farm_cell()
        } else {
            self.town_cell
        }
    }

    /// The cell `id` lives on; none for the founders' household, whose house
    /// stands on four ([`IslandLife::at_home`]).
    pub(super) fn home_cell(&self, id: &str) -> Option<(usize, usize)> {
        if !self.townsfolk.contains(id) {
            return None;
        }
        match self.town_household(id) {
            Some(household) => self.household_cell(&household),
            None => self.town_cell,
        }
    }

    /// Where the estate's farm is: the cell its staff's cottages stand on.
    pub fn farm_cell(&self) -> Option<(usize, usize)> {
        let at = self.staff_cottages.first()?.rect_m;
        let size = self.domain.cell_size_m(DomainLevel::Medium);
        let index = |low: f64, high: f64| (0.5 * (low + high) / size) as usize;
        Some((index(at.y0, at.y1), index(at.x0, at.x1)))
    }

    /// The founding households whose worker has a job on the estate.
    fn estate_households(&self) -> BTreeSet<u32> {
        self.money
            .iter()
            .flat_map(|m| &m.enterprises)
            .filter(|e| town::is_on_the_estate(&e.name))
            .flat_map(|e| &e.staff)
            .filter_map(|s| {
                town::household_of(&s.person)?
                    .strip_prefix("town-")?
                    .parse()
                    .ok()
            })
            .collect()
    }

    /// Where `enterprise`'s staff do their work.
    pub(super) fn workplace_of(&self, enterprise: &str) -> Option<(usize, usize)> {
        if town::is_on_the_estate(enterprise) {
            self.farm_cell()
        } else {
            self.town_cell
        }
    }

    /// Those whose home in the town has power.
    pub(super) fn town_homes_with_power(&self) -> BTreeSet<String> {
        let plant = self.housing.as_ref().is_some_and(|h| h.power.is_some());
        self.those_whose_home(|h| plant && h.power_bill.connected)
    }

    /// What `id`, sitting down at home in the town, can eat now of what is in
    /// the larder (kg C): what is cooked, or all of it as it is where they
    /// have nothing to cook with or no home. While there is none, they spend
    /// `dt_s` cooking for whoever of the household is in town, unless one of
    /// the others is at the cooker (D59).
    pub(super) fn cook_or_serve_in_town(
        &mut self,
        id: &str,
        dt_s: f64,
    ) -> Result<f64, IslandLifeError> {
        let household = self.town_household(id);
        let Some((index, roof, has_gas)) = self.housing.as_ref().and_then(|housing| {
            let household = household.as_deref()?;
            let roof = housing.under_whose_roof(household);
            let home = housing.homes.iter().find(|h| h.household == roof)?;
            let index = housing
                .homes
                .iter()
                .position(|h| h.household == household)?;
            (!home.tenancy.evicted).then(|| (index, roof.to_string(), home.gas.kg > 0.0))
        }) else {
            return Ok(f64::INFINITY);
        };
        let kitchen = |life: &Self| {
            life.housing
                .as_ref()
                .map(|h| h.homes[index].kitchen.clone())
        };
        let Some(before) = kitchen(self) else {
            return Ok(f64::INFINITY);
        };
        if before.cooked_kgc > EMPTY_POT_KG {
            return Ok(before.cooked_kgc);
        }
        let now = self.sim_time_s;
        let models = self.housing_models()?;
        let mut dish = match before.on_the_cooker {
            Some(dish) if dish.tended_at_s == now => return Ok(0.0),
            Some(dish) => dish,
            None => {
                let (food_kgc, days) = self.a_meal_in_town(id, models.cooking_s_per_person_day)?;
                if !has_gas {
                    let wood_kg = self.burner_spec()?.cooking_kg(days);
                    if self.home_firewood_kg(&roof) < wood_kg {
                        return Ok(f64::INFINITY);
                    }
                    self.burn_home_firewood(&roof, wood_kg)?;
                }
                TownDish {
                    food_kgc,
                    left_s: days * models.cooking_s_per_person_day,
                    tended_at_s: now,
                }
            }
        };
        let (worked_s, spent_s) = self.cooks_for(id, dish.left_s, dt_s);
        self.stands_cooking(id, models.cooking_met, spent_s, dt_s)?;
        dish.left_s -= worked_s;
        dish.tended_at_s = now;
        let done = dish.left_s <= 0.0;
        if done {
            self.has_cooked(id);
        }
        if let Some(housing) = self.housing.as_mut() {
            housing.homes[index].kitchen = if done {
                TownKitchen {
                    cooked_kgc: dish.food_kgc,
                    on_the_cooker: None,
                }
            } else {
                TownKitchen {
                    cooked_kgc: 0.0,
                    on_the_cooker: Some(dish),
                }
            };
        }
        Ok(0.0)
    }

    /// `eaten_kgc` of what was cooked at `id`'s home has gone.
    pub(super) fn off_the_table(&mut self, id: &str, eaten_kgc: f64) {
        let household = self.town_household(id);
        let homes = self.housing.iter_mut().flat_map(|h| &mut h.homes);
        for home in homes.filter(|h| Some(&h.household) == household.as_ref()) {
            home.kitchen.cooked_kgc = (home.kitchen.cooked_kgc - eaten_kgc).max(0.0);
        }
    }

    /// A meal for everyone of `id`'s household who is in the town and owed
    /// one: how much food it is (kg C), with what they will burn while it
    /// cooks and they eat it, and how many people's food for a day that is.
    fn a_meal_in_town(&self, id: &str, cooking_s: f64) -> Result<(f64, f64), IslandLifeError> {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let household = self.town_household(id);
        let mut members = household
            .and_then(|h| self.town_households().remove(&h))
            .unwrap_or_default();
        members.retain(|m| Some(self.standing_cell(m, rows, cols)) == self.home_cell(m));
        let (mut owed_kgc, mut days, mut day_kgc) = (0.0, 0.0, 0.0);
        for member in &members {
            let owed = self.respired_since_meal.get(member).copied().unwrap_or(0.0);
            let a_day = self.quiet_day_kgc(member)?;
            owed_kgc += owed;
            day_kgc += a_day;
            days += owed / a_day.max(f64::MIN_POSITIVE);
        }
        let people = members.len().max(1) as f64;
        let eating_s = crate::humans::needs::EATING_MINUTES_PER_DAY * 60.0;
        // As in the founders' house: they go on burning until they have eaten.
        let more = (days * cooking_s + days / people * eating_s) / 86_400.0;
        Ok((owed_kgc + day_kgc * more, days + people * more))
    }

    /// An hour of the town's power: the plant serves the homes that are
    /// lived in and connected, and each one's meter turns.
    pub(super) fn town_power_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        if self.housing.as_ref().is_none_or(|h| h.power.is_none()) {
            return Ok(());
        }
        let home_kw = self.housing_models()?.home_kw;
        let lived_in = self.town_households();
        // Nobody has been round it for a week: it has shut itself down.
        let shut_down = self.is_neglected(town::POWER);
        let cols = self.domain.cols(DomainLevel::Medium);
        let Some(housing) = self.housing.as_mut() else {
            return Ok(());
        };
        let Some(power) = housing.power.as_mut() else {
            return Ok(());
        };
        let (r, c) = power.supply.site.intake_cell;
        let river = if shut_down {
            0.0
        } else if r * cols + c < self.physical.hydrology.runoff.data().len() {
            discharge_m3_s(&self.physical.hydrology, &self.domain, r, c)
        } else {
            0.0
        };
        let hours = dt_s / 3_600.0;
        let mut drawing: Vec<&mut TownHome> = housing
            .homes
            .iter_mut()
            .filter(|h| {
                h.power_bill.connected && !h.tenancy.evicted && lived_in.contains_key(&h.household)
            })
            .collect();
        let demand_kw = drawing.len() as f64 * home_kw;
        let served = power.run(river, demand_kw, hours);
        for home in &mut drawing {
            let kwh = home_kw * served * hours;
            home.meters.record_electricity(kwh);
        }
        Ok(())
    }

    /// Food for a month for `members` at the stall's price (cents): what a
    /// household keeps back before it pays its bills.
    pub(super) fn month_of_food_cents(
        &self,
        members: &[String],
        month_s: u64,
    ) -> Result<Cents, IslandLifeError> {
        let Some(stall) = self.stall_models.as_ref() else {
            return Ok(0);
        };
        let mut day_kgc = 0.0;
        for id in members {
            day_kgc += self.quiet_day_kgc(id)?;
        }
        let kg =
            day_kgc / composition(Material::PlantFood).carbon_per_kg * month_s as f64 / 86_400.0;
        Ok((kg * stall.cents_per_kg).ceil() as Cents)
    }

    /// Who pays for the power and water of the estate's cottages, which come
    /// with the job: the farm's owner, unless an external agent is them and
    /// so spends their money only when it chooses.
    fn who_provides_the_cottages(&self) -> Option<String> {
        let farm = self.money.as_ref()?.enterprise(town::ESTATE_FARM)?;
        let owners = farm.shareholders.iter().filter_map(|(who, _)| match who {
            Holder::Person(id) => Some(id),
            _ => None,
        });
        owners
            .filter(|id| matches!(self.cognition_provider(id), CognitionProvider::Native))
            .find(|id| {
                let owner = self.humans.registry.get_human(id);
                owner.is_some_and(|h| h.profile.status == HumanStatus::Alive)
            })
            .cloned()
    }

    /// At the end of a month, before the books close: bill every home its
    /// rent, power and water, and let its household pay what it can. Gem-D
    /// pays for the power and water of the estate's cottages.
    pub(super) fn bill_homes(&mut self) -> Result<(), IslandLifeError> {
        let Some((at_s, month_s)) = self
            .money
            .as_ref()
            .filter(|m| self.sim_time_s >= m.next_month_s)
            .map(|m| (m.next_month_s, m.month_s))
        else {
            return Ok(());
        };
        if self.housing.is_none() {
            return Ok(());
        }
        let households = self.town_households();
        let models = self.housing_models()?;
        let provider = self.who_provides_the_cottages();
        let mut bills = Vec::new();
        for (household, members) in &households {
            let payers: Vec<String> = members
                .iter()
                .filter(|id| {
                    // An external agent's money is spent only when it chooses.
                    matches!(self.cognition_provider(id), CognitionProvider::Native)
                        && self.humans.registry.get_human(id).is_some_and(|h| {
                            h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS
                        })
                })
                .cloned()
                .collect();
            let food = self.month_of_food_cents(members, month_s)?;
            let earned = self.paid_since(members, at_s.saturating_sub(month_s));
            // Nobody has been round for it.
            let rent = if self.is_neglected(town::HOMES) {
                0
            } else {
                models.rent_cents_per_month(month_s, earned)
            };
            bills.push((household.clone(), payers, food, rent, earned));
        }
        let (Some(housing), Some(money), Some(tariffs)) = (
            self.housing.as_mut(),
            self.money.as_mut(),
            self.tariffs.as_ref(),
        ) else {
            return Ok(());
        };
        let mut cut_off: Vec<(String, bool)> = Vec::new();
        let mut back_home: Vec<String> = Vec::new();
        for (household, payers, food, rent, earned) in bills {
            let Some(home) = housing.homes.iter_mut().find(|h| h.household == household) else {
                continue;
            };
            // Someone grown has to hold the tenancy.
            let Some(first) = payers.first() else {
                continue;
            };
            let held: Cents = payers
                .iter()
                .map(|id| money.ledger.balance(&Holder::Person(id.clone())).max(0))
                .sum();
            let mut budget = (held - food).max(0);
            if home.tenancy.evicted {
                for payer in &payers {
                    let debt = &mut home.tenancy.rent_billing;
                    budget -= money
                        .pay_bill(at_s, payer, debt, town::HOMES, budget)
                        .map_err(IslandLifeError::Economy)?;
                }
                if home.tenancy.rent_billing.owed == 0 && earned > 0 {
                    home.tenancy.evicted = false;
                    home.tenancy.evicted_by = None;
                    home.tenancy.arrears_notice = None;
                    home.tenancy.tenant = first.clone();
                    back_home.push(household);
                }
                continue;
            }
            if !payers.contains(&home.tenancy.tenant) {
                home.tenancy.tenant = first.clone();
            }
            if home.owner.is_none() && !home.on_estate {
                home.tenancy.rent_cents_per_month = rent;
                home.tenancy
                    .rent_billing
                    .bill(at_s, home.tenancy.rent_cents_per_month);
            }
            let had_power = home.power_bill.connected;
            let had_water = home.water_bill.connected;
            let used = home.meters.read(tariffs);
            home.power_bill.bill(at_s, used.electricity);
            home.water_bill.bill(at_s, used.water);
            if let Some(provider) = provider.as_ref().filter(|_| home.on_estate) {
                for (account, supplier) in [
                    (&mut home.power_bill, town::POWER),
                    (&mut home.water_bill, town::HOMES),
                ] {
                    let owed = account.owed;
                    money
                        .pay_bill(at_s, provider, account, supplier, owed)
                        .map_err(IslandLifeError::Economy)?;
                }
            }
            for payer in &payers {
                for (account, supplier) in [
                    (&mut home.tenancy.rent_billing, town::HOMES),
                    (&mut home.power_bill, town::POWER),
                    (&mut home.water_bill, town::HOMES),
                ] {
                    budget -= money
                        .pay_bill(at_s, payer, account, supplier, budget)
                        .map_err(IslandLifeError::Economy)?;
                }
            }
            home.tenancy.rent_billing.review(at_s, month_s);
            let on = home.power_bill.review(at_s, month_s);
            if on != had_power {
                cut_off.push((household.clone(), on));
            }
            let on = home.water_bill.review(at_s, month_s);
            if on != had_water {
                cut_off.push((household.clone(), on));
            }
            if home.tenancy.rent_billing.owed == 0 {
                home.tenancy.arrears_notice = None;
            }
        }
        for household in back_home {
            for id in households.get(&household).into_iter().flatten() {
                self.moves(id, feelings::HOME_AGAIN);
            }
        }
        for (household, on) in cut_off {
            let felt = if on {
                feelings::POWER_RESTORED
            } else {
                feelings::POWER_CUT
            };
            for id in households.get(&household).into_iter().flatten() {
                self.moves(id, felt);
            }
        }
        Ok(())
    }

    pub(super) fn home_sale_models(&self) -> Result<HomeSaleModels, IslandLifeError> {
        HomeSaleModels::from_reference(self.labour.library()).map_err(missing)
    }

    /// What the founders ask for a town home: so many years of what the
    /// town's middle household is paid before tax, from the payslips of the
    /// last year, or of as much of one as there has been.
    pub fn home_price_cents(&self) -> Result<Cents, IslandLifeError> {
        let models = self.home_sale_models()?;
        let since = self.sim_time_s.saturating_sub(SECONDS_PER_YEAR as u64);
        let mut household_of = BTreeMap::new();
        for (household, members) in self.town_households() {
            household_of.extend(members.into_iter().map(|id| (id, household.clone())));
        }
        let mut pay: BTreeMap<&str, f64> = BTreeMap::new();
        let mut first_s = self.sim_time_s;
        let slips = self.money.iter().flat_map(|m| &m.enterprises);
        for slip in slips.flat_map(|e| &e.payslips) {
            if slip.period_end_s <= since {
                continue;
            }
            first_s = first_s.min(slip.period_end_s);
            if let Some(household) = household_of.get(&slip.person) {
                *pay.entry(household).or_default() += slip.gross as f64;
            }
        }
        // The first payslip is for the fortnight before it.
        let covered_s = (self.sim_time_s - first_s + PAY_PERIOD_S).min(SECONDS_PER_YEAR as u64);
        let yearly = SECONDS_PER_YEAR / covered_s as f64;
        Ok(models.price_cents(pay.into_values().map(|paid| paid * yearly).collect()))
    }

    /// What reached `people` in wages after `since`.
    pub(super) fn paid_since(&self, people: &[String], since: u64) -> Cents {
        self.money
            .iter()
            .flat_map(|m| &m.enterprises)
            .flat_map(|e| &e.payslips)
            .filter(|slip| slip.period_end_s > since && people.contains(&slip.person))
            .map(|slip| slip.paid)
            .sum()
    }

    /// What `id` was paid before tax in the last year, from their payslips.
    fn yearly_pay_cents(&self, id: &str) -> f64 {
        let Some(money) = self.money.as_ref() else {
            return 0.0;
        };
        let since = self.sim_time_s.saturating_sub(SECONDS_PER_YEAR as u64);
        money
            .enterprises
            .iter()
            .flat_map(|e| &e.payslips)
            .filter(|slip| slip.person == id && slip.period_end_s > since)
            .map(|slip| slip.gross as f64)
            .sum()
    }

    /// What `id` would borrow to buy the home they live in from the founders,
    /// or None if they cannot: they are not grown or not free, their
    /// household owes rent or already owns it, or the bank would refuse them.
    /// A month's food for the household is never spent on the deposit.
    pub(super) fn home_loan_for(&self, id: &str) -> Result<Option<Cents>, IslandLifeError> {
        self.home_loan_at(id, self.home_price_cents()?)
    }

    fn home_loan_at(&self, id: &str, price: Cents) -> Result<Option<Cents>, IslandLifeError> {
        let (Some(household), Some(housing), Some(money)) = (
            self.town_household(id),
            self.housing.as_ref(),
            self.money.as_ref(),
        ) else {
            return Ok(None);
        };
        let grown = self
            .humans
            .registry
            .get_human(id)
            .is_some_and(|h| h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS);
        let for_sale = housing.homes.iter().any(|h| {
            h.household == household
                && h.owner.is_none()
                && !h.on_estate
                && !h.tenancy.evicted
                && h.tenancy.rent_billing.owed == 0
        });
        if !grown || !for_sale || !self.is_free_in_town(id) {
            return Ok(None);
        }
        let members = self
            .town_households()
            .remove(&household)
            .unwrap_or_default();
        let food = self.month_of_food_cents(&members, money.month_s)?;
        let held = money.ledger.balance(&Holder::Person(id.to_string())) - food;
        Ok(self
            .home_sale_models()?
            .loan_cents(price, held, self.yearly_pay_cents(id)))
    }

    /// Whoever of the town decides to buy the home they rent: they do when
    /// the bank would have them and their pay covers the instalments as well
    /// as the household's food.
    pub(super) fn home_buying_step(&mut self) -> Result<(), IslandLifeError> {
        if self.housing.is_none() {
            return Ok(());
        }
        let finance = self.finance_reference()?;
        let price = self.home_price_cents()?;
        for (_, members) in self.town_households() {
            for id in &members {
                let willing = matches!(self.cognition_provider(id), CognitionProvider::Native)
                    && self
                        .humans
                        .registry
                        .get_human(id)
                        .is_some_and(|h| !answers_the_body(h.economy_action.kind));
                if !willing {
                    continue;
                }
                let Some(loan) = self.home_loan_at(id, price)? else {
                    continue;
                };
                let month_s = self.money.as_ref().map_or(0, |m| m.month_s);
                let instalment = if loan > 0 {
                    annuity_instalment(loan, finance.lending_rate, MORTGAGE_MONTHS)
                } else {
                    0
                };
                let food = self.month_of_food_cents(&members, month_s)?;
                let monthly_pay = self.yearly_pay_cents(id) * month_s as f64 / SECONDS_PER_YEAR;
                if loan == 0 || (instalment + food) as f64 <= monthly_pay {
                    self.submit_native_timed_action(super::actions::NativeTimedActionCommand {
                        inhabitant_id: id.clone(),
                        request: super::actions::TimedActionRequest::BuyHome,
                    })
                    .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
                    break;
                }
            }
        }
        Ok(())
    }

    /// `id` signs for the home they rent. Returns its price, or nothing if
    /// the sale fell through while they were seeing to it.
    pub(super) fn buy_home(&mut self, id: &str) -> Result<Cents, IslandLifeError> {
        let Some(loan) = self.home_loan_for(id)? else {
            return Ok(0);
        };
        let price = self.home_price_cents()?;
        let household = self.town_household(id);
        let finance = self.finance_reference()?;
        let now_s = self.sim_time_s;
        let (Some(housing), Some(money)) = (self.housing.as_mut(), self.money.as_mut()) else {
            return Ok(0);
        };
        let Some(home) = housing
            .homes
            .iter_mut()
            .find(|h| Some(&h.household) == household.as_ref())
        else {
            return Ok(0);
        };
        // The bank lends what they are short of beyond the food money.
        if loan > 0 {
            money
                .ledger
                .lend(
                    now_s,
                    Holder::Person(id.to_string()),
                    loan,
                    finance.lending_rate,
                    MORTGAGE_MONTHS,
                )
                .map_err(|e| IslandLifeError::Economy(e.into()))?;
        }
        money
            .sell_home_to_villager(now_s, id, price, None, &finance, &home.tenancy.house_label)
            .map_err(IslandLifeError::Economy)?;
        home.owner = Some(id.to_string());
        home.tenancy.arrears_notice = None;
        Ok(price)
    }

    /// Homes whose rent is a month overdue and not yet written up.
    pub(super) fn arrears_to_document(&self) -> Vec<String> {
        let (Some(housing), Some(money)) = (self.housing.as_ref(), self.money.as_ref()) else {
            return Vec::new();
        };
        housing
            .homes
            .iter()
            .filter(|h| h.tenancy.arrears_notice.is_none())
            .filter(|h| {
                money
                    .document_delinquency(
                        self.sim_time_s,
                        "",
                        &h.tenancy,
                        &h.power_bill,
                        &h.water_bill,
                    )
                    .is_some()
            })
            .map(|h| h.tenancy.house_label.clone())
            .collect()
    }

    /// `accountant` has gone through Gem Homes' books: every home a month
    /// behind is written up. Returns how many were.
    pub(super) fn document_arrears(&mut self, accountant: &str) -> usize {
        let overdue = self.arrears_to_document();
        let now_s = self.sim_time_s;
        let (Some(housing), Some(money)) = (self.housing.as_mut(), self.money.as_ref()) else {
            return 0;
        };
        let mut written = 0;
        for home in housing
            .homes
            .iter_mut()
            .filter(|h| overdue.contains(&h.tenancy.house_label))
        {
            home.tenancy.arrears_notice = money.document_delinquency(
                now_s,
                accountant,
                &home.tenancy,
                &home.power_bill,
                &home.water_bill,
            );
            written += usize::from(home.tenancy.arrears_notice.is_some());
        }
        written
    }

    /// Whether `label` has an arrears write-up and still owes its rent.
    pub(super) fn may_be_evicted(&self, label: &str) -> bool {
        self.housing
            .as_ref()
            .and_then(|h| h.home(label))
            .is_some_and(|h| {
                !h.tenancy.evicted
                    && h.tenancy.arrears_notice.is_some()
                    && h.tenancy.rent_billing.owed > 0
            })
    }

    /// `manager` puts `label`'s household out, if its rent is still owing.
    pub(super) fn evict(&mut self, manager: &str, label: &str) -> bool {
        if !self.may_be_evicted(label) {
            return false;
        }
        let put_out = self
            .housing
            .as_ref()
            .and_then(|h| h.home(label))
            .and_then(|home| self.town_households().remove(&home.household))
            .unwrap_or_default();
        let (Some(housing), Some(money)) = (self.housing.as_mut(), self.money.as_ref()) else {
            return false;
        };
        let Some(home) = housing
            .homes
            .iter_mut()
            .find(|h| h.tenancy.house_label == label)
        else {
            return false;
        };
        let Some(notice) = home.tenancy.arrears_notice.clone() else {
            return false;
        };
        if !money.execute_eviction(manager, &notice, &mut home.tenancy) {
            return false;
        }
        for id in put_out {
            self.moves(&id, feelings::EVICTED);
            self.wrongs(manager, &id, feelings::WRONG_OF_EVICTION);
            self.wrongs(
                &notice.documented_by,
                &id,
                feelings::WRONG_OF_REPORTING_ARREARS,
            );
        }
        true
    }
}
