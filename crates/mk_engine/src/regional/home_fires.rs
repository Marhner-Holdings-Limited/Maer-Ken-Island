//! Every home in the town and every cottage on the estate starts with a log
//! burner with a wetback, like the founders' house (owner, 2026-10-23; D106).
//!
//! It cooks, heats the water and, when somebody is up at home and cold, the
//! living room, at the same measured rates as the founders' ([`WoodBurnerSpec`]).
//! Electricity runs the lights and appliances. Gem Forestry fells, splits and
//! brings each home its firewood, which goes with the home. A home that has
//! run out is as cold as it is outdoors, and eats its food as it is, unless
//! its people have bought a bottle of gas.

use std::collections::{BTreeMap, BTreeSet};

use mk_core::human::HumanStatus;
use mk_island::DomainLevel;
use serde::{Deserialize, Serialize};

use super::housing::TownHome;
use super::labour::LabourError;
use super::life::{IslandLife, IslandLifeError};
use super::materials::Material;
use super::wood_burner::WoodBurnerSpec;

/// Days of firewood a home's woodstore holds. A choice, as for the founders'.
const WOODSTORE_DAYS: f64 = 56.0;
/// A home with fewer days' wood than this needs some at once. A choice.
const LOW_DAYS: f64 = 7.0;

/// A home's log burner. Its wood is the home's holding in the books.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HomeFire {
    /// Whether the living room is being kept warm.
    pub heating: bool,
    /// Wood burned so far (kg).
    pub burned_kg: f64,
    /// Time somebody has been at home without the wood wanted (s).
    pub cold_s: f64,
}

impl IslandLife {
    pub(super) fn burner_spec(&self) -> Result<WoodBurnerSpec, IslandLifeError> {
        WoodBurnerSpec::from_reference(self.labour.library())
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))
    }

    /// Split firewood at the home listed under `household` (kg).
    pub fn home_firewood_kg(&self, household: &str) -> f64 {
        self.society.holding(household, Material::Wood)
    }

    /// Wood the home of `people` goes through in a day, on average (kg).
    fn firewood_a_day_kg(spec: &WoodBurnerSpec, people: usize) -> f64 {
        spec.cooking_kg(people as f64) + (spec.burn_kg_per_s() + spec.heating_kg_per_s()) * 86_400.0
    }

    /// Each home somebody lives in, with the wood it has, and what it uses in
    /// a day (kg).
    fn homes_with_firewood(&self) -> Result<Vec<(String, f64, f64)>, IslandLifeError> {
        let Some(housing) = self.housing.as_ref() else {
            return Ok(Vec::new());
        };
        let spec = self.burner_spec()?;
        let mut people: BTreeMap<String, usize> = BTreeMap::new();
        for (household, members) in self.town_households() {
            *people
                .entry(housing.under_whose_roof(&household).to_string())
                .or_default() += members.len();
        }
        Ok(housing
            .homes
            .iter()
            .filter(|h| !h.tenancy.evicted)
            .filter_map(|h| {
                let a_day = Self::firewood_a_day_kg(&spec, *people.get(&h.household)?);
                let has = self.home_firewood_kg(&h.household);
                Some((h.household.clone(), has, a_day))
            })
            .collect())
    }

    /// The home with the fewest days' wood left, and what it has room for
    /// (kg).
    pub(super) fn next_for_firewood(&self) -> Result<Option<(String, f64)>, IslandLifeError> {
        Ok(self
            .homes_with_firewood()?
            .into_iter()
            .filter(|(_, has, a_day)| *has < WOODSTORE_DAYS * a_day)
            .min_by(|a, b| (a.1 / a.2).total_cmp(&(b.1 / b.2)))
            .map(|(home, has, a_day)| (home, WOODSTORE_DAYS * a_day - has)))
    }

    /// Firewood the homes' woodstores have room for (kg).
    pub(super) fn homes_short_of_firewood_kg(&self) -> Result<f64, IslandLifeError> {
        Ok(self
            .homes_with_firewood()?
            .iter()
            .map(|(_, has, a_day)| (WOODSTORE_DAYS * a_day - has).max(0.0))
            .sum())
    }

    /// Fill the woodstores of the homes the island starts with, out of the
    /// town's own trees: the homes stand from the start, and so does this.
    pub(super) fn stock_the_first_woodstores(&mut self) -> Result<(), IslandLifeError> {
        let Some(cell) = self.town_cell else {
            return Ok(());
        };
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        for (home, has, a_day) in self.homes_with_firewood()? {
            let short_kg = (WOODSTORE_DAYS * a_day - has).max(0.0);
            let mut felled_kg = 0.0;
            self.audited(|life, ledger| {
                let (wood, trees) = (Material::Wood, &mut life.ecology);
                felled_kg = life
                    .materials
                    .gather_biotic(wood, short_kg, trees, cell, area, ledger)
                    .unwrap_or(0.0);
            })?;
            self.society
                .credit_holding(&home, Material::Wood, felled_kg);
        }
        Ok(())
    }

    /// Whether some home is nearly out of firewood.
    pub(super) fn a_home_is_low_on_firewood(&self) -> bool {
        self.homes_with_firewood()
            .is_ok_and(|homes| homes.iter().any(|(_, has, a_day)| *has < LOW_DAYS * a_day))
    }

    /// Burn up to `wanted` kg of the wood at `household`'s home. Returns how
    /// much there was.
    pub(super) fn burn_home_firewood(
        &mut self,
        household: &str,
        wanted: f64,
    ) -> Result<f64, IslandLifeError> {
        let burned = wanted
            .min(self.home_firewood_kg(household))
            .min(self.materials.stock_kg(Material::Wood));
        if burned <= 0.0 {
            return Ok(0.0);
        }
        self.society
            .debit_holding(household, Material::Wood, burned)
            .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
        self.audited(|life, ledger| {
            life.materials
                .burn(Material::Wood, burned, ledger)
                .expect("no more than the store holds");
        })?;
        if let Some(home) = self.home_mut(household) {
            home.fire.burned_kg += burned;
        }
        Ok(burned)
    }

    fn home_mut(&mut self, household: &str) -> Option<&mut TownHome> {
        let homes = self.housing.iter_mut().flat_map(|h| &mut h.homes);
        homes.into_iter().find(|h| h.household == household)
    }

    /// `dt_s` of every home's burner: hot water while anybody is in, and the
    /// living room warm while somebody who is up would be cold.
    pub(super) fn home_fires_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let Some(housing) = self.housing.as_ref() else {
            return Ok(());
        };
        let spec = self.burner_spec()?;
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        // Whether anybody is in, and whether somebody is up.
        let mut in_at: BTreeMap<String, bool> = BTreeMap::new();
        for (household, members) in self.town_households() {
            let roof = housing.under_whose_roof(&household);
            let Some(cell) = self.household_cell(&household) else {
                continue;
            };
            for id in members {
                let Some(human) = self.humans.registry.get_human(&id) else {
                    continue;
                };
                if matches!(human.profile.status, HumanStatus::Alive)
                    && self.standing_cell(&id, rows, cols) == cell
                {
                    *in_at.entry(roof.to_string()).or_default() |= !human.circadian.asleep;
                }
            }
        }
        // It is as cold in every unheated home on a cell.
        let mut rooms: BTreeMap<(usize, usize), (bool, f64)> = BTreeMap::new();
        for cell in [self.town_cell, self.farm_cell()].into_iter().flatten() {
            let heating = spec.heating_kwh(self.fire_room_m2(), self.outdoors_c_at(cell), dt_s);
            rooms.insert(cell, (self.a_cold_room_at(cell), heating));
        }
        let homes: Vec<(String, bool)> = housing
            .homes
            .iter()
            .map(|h| (h.household.clone(), h.tenancy.evicted))
            .collect();
        for (household, evicted) in homes {
            let up = in_at.get(&household).filter(|_| !evicted);
            let (cold, room_kwh) = self
                .household_cell(&household)
                .and_then(|cell| rooms.get(&cell).copied())
                .unwrap_or_default();
            let heating = cold && up == Some(&true);
            let mut wanted = 0.0;
            if up.is_some() {
                wanted += spec.burn_kg_per_s() * dt_s;
            }
            if heating {
                wanted += room_kwh / spec.wood_kwh_per_kg;
            }
            let burned = self.burn_home_firewood(&household, wanted)?;
            let enough = burned >= wanted * (1.0 - 1e-9);
            if let Some(home) = self.home_mut(&household) {
                home.fire.heating = heating && enough;
                if !enough {
                    home.fire.cold_s += dt_s;
                }
            }
        }
        Ok(())
    }

    /// Those whose home in the town or on the estate `is` so.
    pub(super) fn those_whose_home(&self, is: impl Fn(&TownHome) -> bool) -> BTreeSet<String> {
        let Some(housing) = self.housing.as_ref() else {
            return BTreeSet::new();
        };
        let so: BTreeSet<&str> = housing
            .homes
            .iter()
            .filter(|h| !h.tenancy.evicted && is(h))
            .map(|h| h.household.as_str())
            .collect();
        self.town_households()
            .into_iter()
            .filter(|(household, _)| so.contains(housing.under_whose_roof(household)))
            .flat_map(|(_, members)| members)
            .collect()
    }
}
