//! Bottled gas for the town's homes (Phase 4b Tasks 5 and 7).
//!
//! The gas plant's LPG is a product for sale: nobody is sent any. A home
//! cooks on electricity until one of its adults decides to fetch a 45 kg
//! bottle from the founders' petroleum business. They do so when it is
//! cheaper to cook on than the grid, or their power has been cut off, and
//! they can pay for it and still eat for a month. The bottle's rental for as
//! long as it lasts is paid with it.
//!
//! The gas then does the home's cooking (`household_cooking_energy`) until
//! the bottle is empty, and its carbon goes to the air as it burns.

use mk_core::flux::{FluxEntry, FluxKind, Reservoir};
use serde::{Deserialize, Serialize};

use super::economy::island::PETROLEUM;
use super::economy::money::{BillingAccount, Cents, Holder, CENTS_PER_DOLLAR};
use super::embodiment::{CognitionProvider, MINIMUM_ADULT_CONSENT_AGE_YEARS};
use super::housing::SECONDS_PER_YEAR;
use super::labour::LabourError;
use super::life::{answers_the_body, IslandLife, IslandLifeError};
use crate::conservation::O2_PER_CARBON;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// The gas left in a home's bottle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct HomeGas {
    pub kg: f64,
    /// Its carbon (kg C).
    pub kgc: f64,
}

/// What bottled gas costs and does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BottledGasModels {
    pub bottle_kg: f64,
    /// A bottle and its rental until it is empty.
    pub bottle_cents: Cents,
    pub mj_per_kg: f64,
    /// Average power a home cooks with (kW).
    pub cooking_kw: f64,
    /// Time taken to fetch one.
    pub errand_s: f64,
}

impl BottledGasModels {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let central = |key: &str| {
            library
                .item(ReferenceDomain::Industry, key)
                .and_then(|i| i.central())
                .ok_or_else(|| format!("industry/{key} is missing"))
        };
        let cell = |key: &str, row: &str| {
            library
                .item(ReferenceDomain::Industry, key)
                .and_then(|i| i.table())
                .and_then(|t| t.get(row, "value"))
                .ok_or_else(|| format!("industry/{key}/{row} is missing"))
        };
        let bottle_kg = cell("lpg_home_cylinders", "cylinder_kg")?;
        let mj_per_kg = cell("lpg_fuel_properties", "net_calorific_value_mj_per_kg")?;
        let cooking_kwh_per_year = central("household_cooking_energy")?;
        let lasts_months = bottle_kg * mj_per_kg / 3.6 / cooking_kwh_per_year * 12.0;
        let dollars = central("lpg_45kg_bottle_nz_2026_12")?
            + central("lpg_45kg_bottle_rental_nz_2026_12")? * lasts_months;
        Ok(Self {
            bottle_kg,
            bottle_cents: (dollars * CENTS_PER_DOLLAR as f64).round() as Cents,
            mj_per_kg,
            cooking_kw: cooking_kwh_per_year * 3_600.0 / SECONDS_PER_YEAR,
            errand_s: central("grocery_shopping_minutes_per_trip")? * 60.0,
        })
    }

    /// What cooking on it costs (cents/kWh).
    pub fn cents_per_kwh(&self) -> f64 {
        self.bottle_cents as f64 / (self.bottle_kg * self.mj_per_kg / 3.6)
    }
}

impl IslandLife {
    pub(super) fn bottled_gas_models(&self) -> Result<BottledGasModels, IslandLifeError> {
        BottledGasModels::from_reference(self.labour.library())
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))
    }

    /// Whether `id` could fetch a bottle now: grown, in the town and not
    /// busy, from a home with no gas left, able to pay, and there is a full
    /// bottle's worth at the depot.
    pub(super) fn can_buy_gas(&self, id: &str) -> Result<bool, IslandLifeError> {
        let models = self.bottled_gas_models()?;
        let in_stock = self
            .industry
            .as_ref()
            .is_some_and(|c| c.gas.lpg_t * 1_000.0 >= models.bottle_kg);
        let grown = self
            .humans
            .registry
            .get_human(id)
            .is_some_and(|h| h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS);
        let (Some(household), Some(housing), Some(money)) = (
            self.town_household(id),
            self.housing.as_ref(),
            self.money.as_ref(),
        ) else {
            return Ok(false);
        };
        let empty = housing
            .homes
            .iter()
            .any(|h| h.household == household && !h.tenancy.evicted && h.gas.kg <= 0.0);
        if !in_stock
            || !grown
            || !empty
            || money.enterprise(PETROLEUM).is_none()
            || !self.is_free_in_town(id)
        {
            return Ok(false);
        }
        let members = self
            .town_households()
            .remove(&household)
            .unwrap_or_default();
        if members.iter().any(|m| self.actions.fetching_gas(m)) {
            return Ok(false);
        }
        let food = self.month_of_food_cents(&members, money.month_s)?;
        let held = money.ledger.balance(&Holder::Person(id.to_string()));
        Ok(held - food >= models.bottle_cents)
    }

    /// An hour's cooking on bottled gas, and whoever decides to go for more.
    pub(super) fn home_gas_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        if self.housing.is_none() {
            return Ok(());
        }
        let models = self.bottled_gas_models()?;
        let households = self.town_households();
        let cooked_kg = models.cooking_kw * dt_s / 1_000.0 / models.mj_per_kg;
        self.audited(|life, ledger| {
            let Some(housing) = life.housing.as_mut() else {
                return;
            };
            for home in housing.homes.iter_mut().filter(|h| {
                h.gas.kg > 0.0 && !h.tenancy.evicted && households.contains_key(&h.household)
            }) {
                let burned = home.gas;
                if burned.kg > cooked_kg {
                    home.gas.kg -= cooked_kg;
                    home.gas.kgc = burned.kgc * home.gas.kg / burned.kg;
                } else {
                    home.gas = HomeGas::default();
                }
                let kgc = burned.kgc - home.gas.kgc;
                ledger.push(FluxEntry::new(
                    Reservoir::MaterialCarbon,
                    Reservoir::AtmosCO2,
                    kgc,
                    FluxKind::Carbon,
                ));
                ledger.push(FluxEntry::new(
                    Reservoir::AtmosO2,
                    Reservoir::AtmosCO2,
                    kgc * O2_PER_CARBON,
                    FluxKind::Oxygen,
                ));
            }
        })?;
        let cheaper = self
            .tariffs
            .as_ref()
            .is_some_and(|t| models.cents_per_kwh() < t.electricity_cents_per_kwh);
        for (household, members) in &households {
            let wants = self.housing.as_ref().is_some_and(|housing| {
                housing
                    .homes
                    .iter()
                    .any(|h| &h.household == household && (cheaper || !h.power_bill.connected))
            });
            if !wants {
                continue;
            }
            for id in members {
                let willing = matches!(self.cognition_provider(id), CognitionProvider::Native)
                    && self
                        .humans
                        .registry
                        .get_human(id)
                        .is_some_and(|h| !answers_the_body(h.economy_action.kind));
                if willing && self.can_buy_gas(id)? {
                    self.submit_native_timed_action(super::actions::NativeTimedActionCommand {
                        inhabitant_id: id.clone(),
                        request: super::actions::TimedActionRequest::BuyGas,
                    })
                    .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
                    break;
                }
            }
        }
        Ok(())
    }

    /// `id` is back with a bottle, having paid for it. Returns what they
    /// paid: nothing if the depot ran out or the money went elsewhere.
    pub(super) fn buy_gas(&mut self, id: &str) -> Result<Cents, IslandLifeError> {
        let models = self.bottled_gas_models()?;
        let price = models.bottle_cents;
        let household = self.town_household(id);
        let now_s = self.sim_time_s;
        let in_stock = self
            .industry
            .as_ref()
            .is_some_and(|c| c.gas.lpg_t * 1_000.0 >= models.bottle_kg);
        let housed = self.housing.as_ref().is_some_and(|h| {
            h.homes
                .iter()
                .any(|h| Some(&h.household) == household.as_ref() && !h.tenancy.evicted)
        });
        let Some(money) = self.money.as_mut().filter(|_| in_stock && housed) else {
            return Ok(0);
        };
        if money.ledger.balance(&Holder::Person(id.to_string())) < price {
            return Ok(0);
        }
        let mut account = BillingAccount::new();
        account.bill(now_s, price);
        let paid = money
            .pay_bill(now_s, id, &mut account, PETROLEUM, price)
            .map_err(IslandLifeError::Economy)?;
        self.audited(|life, _| {
            let (Some(chain), Some(housing)) = (life.industry.as_mut(), life.housing.as_mut())
            else {
                return;
            };
            if let Some(home) = housing
                .homes
                .iter_mut()
                .find(|h| Some(&h.household) == household.as_ref())
            {
                let (tonnes, kgc) = chain.gas.take_lpg(models.bottle_kg / 1_000.0);
                home.gas.kg += tonnes * 1_000.0;
                home.gas.kgc += kgc;
            }
        })?;
        Ok(paid)
    }
}
