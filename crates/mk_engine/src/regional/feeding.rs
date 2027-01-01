//! Feeding small children (D50, D85).
//!
//! A child too young to find its own food ([`FED_BY_HAND_YEARS`]) eats only
//! what somebody beside it gives it. When everybody is asleep it cries until
//! somebody wakes ([`crate::humans::sleep`]). A
//! mother nurses hers until the cited mean age of weaning: the milk's carbon,
//! energy and water leave her body, and she has to eat and drink them back.
//! From the cited age of first solids they eat what the grown-ups eat, out
//! of the same stores, and have milk when there is none. A mother makes more
//! milk for more babies, up to the most measured, and a baby who falls a
//! day's milk behind is given what else there is. With no food in the
//! house, whoever looks after them goes out for some.
//!
//! A child whose carers have nothing goes hungry, and starves as anybody
//! does (`fixtures/reference/humans/feeding.json`).

use std::collections::BTreeSet;

use mk_core::human::{BiologicalSex, HumanStatus};
use mk_core::rng::{RngKey, SubsystemId};

use super::embodiment::{CognitionProvider, MINIMUM_ADULT_CONSENT_AGE_YEARS};
use super::labour::LabourError;
use super::life::{mother_of, IslandLife, IslandLifeError, HUNGRY, WATER_KG_PER_KCAL};
use super::materials::{composition, respired_carbon_kg_per_kcal, Material};
use crate::humans::lifecycle::FED_BY_HAND_YEARS;
use crate::humans::sleep::{cry_db, shout_db, Slumber};
use crate::validation::{ReferenceDomain, ReferenceLibrary};

const DAY_S: f64 = 86_400.0;
/// A breast that has not been emptied for this long is full. A choice.
const FULL_AFTER_S: f64 = DAY_S / 2.0;
/// Draws for who a cry wakes, numbered from here for each sleeper.
const CRY_EPOCH: u32 = 0x4352_0000;
/// Floor of a home in the town (m²): the average new dwelling consented in
/// 2025 (`industry/new_dwelling_floor_area_all_types`).
const TOWN_HOME_M2: f64 = 140.8;
/// How far apart two people anywhere in a square room are on average, as a
/// share of its side.
const APART_IN_A_SQUARE: f64 = 0.521_4;
/// Nobody sleeps nearer a child's mouth than this (m). A choice.
const BESIDE_M: f64 = 1.0;

/// The cited figures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FeedingModel {
    /// Carbon in a day's milk (kg C), as the carbon its energy respires to.
    pub milk_kgc_per_day: f64,
    /// The most any mother makes in a day, for three babies (kg C).
    pub most_milk_kgc_per_day: f64,
    /// The least milk (kg C) a mother starts another feed with.
    pub feed_kgc: f64,
    pub efficiency: f64,
    pub solids_from_years: f64,
    pub breastfed_years: f64,
}

impl FeedingModel {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, LabourError> {
        let point = |key: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .and_then(|item| item.point())
                .ok_or_else(|| LabourError::MissingReference(format!("humans/{key}")))
        };
        let kgc_per_g = point("milk_kj_per_g")? / 4.184 * respired_carbon_kg_per_kcal();
        let milk_kgc_per_day = point("milk_g_per_day")? * kgc_per_g;
        Ok(Self {
            milk_kgc_per_day,
            most_milk_kgc_per_day: point("most_milk_g_per_day")? * kgc_per_g,
            feed_kgc: milk_kgc_per_day / point("breastfeeds_per_day")?,
            efficiency: point("milk_energy_efficiency")?,
            solids_from_years: point("solids_from_months")? / 12.0,
            breastfed_years: point("breastfed_months")? / 12.0,
        })
    }
}

impl IslandLife {
    fn is_small_child(&self, id: &str) -> bool {
        self.humans.registry.get_human(id).is_some_and(|h| {
            matches!(h.profile.status, HumanStatus::Alive)
                && h.development.age_years < FED_BY_HAND_YEARS
        })
    }

    fn stands_at(&self, id: &str) -> (usize, usize) {
        let medium = mk_island::DomainLevel::Medium;
        self.standing_cell(id, self.domain.rows(medium), self.domain.cols(medium))
    }

    /// The grown-ups beside `child`, whoever is closest to it first: its
    /// mother, its father, its guardians, whoever shares its home, anyone.
    fn carers_of(&self, child: &str) -> Vec<String> {
        let cell = self.stands_at(child);
        let Some(human) = self.humans.registry.get_human(child) else {
            return Vec::new();
        };
        let (father, mother) = human.parent_agent_ids().unwrap_or_default();
        let guardians: BTreeSet<&String> = self
            .embodiments
            .by_account
            .values()
            .filter(|b| b.inhabitant_id == child)
            .flat_map(|b| &b.guardian_parent_ids)
            .collect();
        let household = self.town_household(child);
        let mut carers: Vec<(u8, String)> = self
            .humans
            .registry
            .iter()
            .filter(|h| {
                matches!(h.profile.status, HumanStatus::Alive)
                    && h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS
            })
            .map(|h| h.agent_id().to_string())
            .filter(|id| self.stands_at(id) == cell)
            .map(|id| {
                let closeness = if id == mother {
                    0
                } else if id == father {
                    1
                } else if guardians.contains(&id) {
                    2
                } else if self.town_household(&id) == household {
                    3
                } else {
                    4
                };
                (closeness, id)
            })
            .collect();
        carers.sort();
        carers.into_iter().map(|(_, id)| id).collect()
    }

    /// Plant carbon the small children `id` looks after owe their next meal.
    pub(super) fn small_children_owe_kgc(&self, id: &str) -> f64 {
        self.small_children_of(id)
            .iter()
            .filter_map(|child| self.respired_since_meal.get(child))
            .sum()
    }

    /// The small children beside `id` who have nobody closer there.
    pub(super) fn small_children_of(&self, id: &str) -> Vec<String> {
        let here = self.stands_at(id);
        let small: Vec<String> = self
            .humans
            .registry
            .iter()
            .map(|h| h.agent_id().to_string())
            .filter(|child| self.is_small_child(child) && self.stands_at(child) == here)
            .collect();
        small
            .into_iter()
            .filter(|child| self.carers_of(child).first().is_some_and(|c| c == id))
            .collect()
    }

    /// Women with a child still at the breast.
    fn nursing(&self) -> BTreeSet<String> {
        self.humans
            .registry
            .iter()
            .filter(|h| {
                matches!(h.profile.status, HumanStatus::Alive)
                    && h.development.age_years < self.feeding_model.breastfed_years
            })
            .filter_map(mother_of)
            .filter(|mother| {
                self.humans.registry.get_human(mother).is_some_and(|m| {
                    matches!(m.profile.status, HumanStatus::Alive)
                        && *m.biological_sex() == BiologicalSex::Female
                })
            })
            .collect()
    }

    /// Feed the small children who are hungry for `dt_s`. Returns who has to
    /// go out because there was nothing to give one.
    pub(super) fn feed_small_children(
        &mut self,
        dt_s: f64,
    ) -> Result<BTreeSet<String>, IslandLifeError> {
        let mut going_out = BTreeSet::new();
        let hungry: Vec<(String, f64)> = self
            .humans
            .registry
            .iter()
            .filter(|h| {
                matches!(h.profile.status, HumanStatus::Alive)
                    && h.development.age_years < FED_BY_HAND_YEARS
                    && !h.circadian.asleep
                    && (h.needs.hunger >= HUNGRY || self.at_table.contains(h.agent_id()))
            })
            .map(|h| (h.agent_id().to_string(), h.development.age_years))
            .collect();
        if hungry.is_empty() {
            return Ok(going_out);
        }
        let nursing = self.nursing();
        for (child, age) in hungry {
            let feeding = self.at_table.remove(&child);
            let owed = |life: &Self| life.respired_since_meal.get(&child).copied().unwrap_or(0.0);
            let before = owed(self);
            let carers = self.carers_of(&child);
            if before <= 0.0 || carers.is_empty() {
                continue;
            }
            // In the middle of a meal somebody is up with it already.
            let up = |id: &String| {
                let human = self.humans.registry.get_human(id);
                human.is_some_and(|h| !h.circadian.asleep)
            };
            let mut woken = Vec::new();
            if !feeding && !carers.iter().any(up) {
                woken = self.cry_out(&child, &carers[0]);
                if !woken.iter().any(|(id, _)| carers.contains(id)) {
                    self.back_to_sleep(woken);
                    continue;
                }
            }
            let bite = before.min(self.eats_kgc(&child, dt_s)?);
            let nurses: Vec<String> = carers
                .iter()
                .filter(|_| age < self.model_breastfed_years())
                .filter(|c| nursing.contains(*c))
                .cloned()
                .collect();
            let solids_first = age >= self.feeding_model.solids_from_years;
            let mut fed_by = None;
            // The nurse with nothing left for now.
            let mut emptied = false;
            if solids_first {
                fed_by = self.hand_feed(&child, &carers, bite, dt_s)?;
            }
            if fed_by.is_none() {
                for nurse in &nurses {
                    // An emptied breast fills before the next feed.
                    if !feeding && self.milk_ready_kgc(nurse) < self.feeding_model.feed_kgc {
                        continue;
                    }
                    if self.nurse(nurse, &child, bite)? {
                        emptied = self.milk_ready_kgc(nurse) <= 0.0;
                        fed_by = Some(nurse.clone());
                        break;
                    }
                }
            }
            let healthy = |c: &String| {
                let nurse = self.humans.registry.get_human(c);
                nurse.is_some_and(|h| h.dying().is_none())
            };
            if fed_by.is_none() && !solids_first {
                let behind = owed(self) > self.feeding_model.milk_kgc_per_day;
                if nurses.iter().any(healthy) && !behind {
                    // There will be milk again soon.
                    self.back_to_sleep(woken);
                    continue;
                }
                fed_by = self.hand_feed(&child, &carers, bite, dt_s)?;
            }
            match fed_by {
                Some(carer) => {
                    if let Some(h) = self.humans.registry.get_human_mut(&carer) {
                        h.circadian.wake();
                    }
                    if owed(self) > 0.0 && !emptied {
                        self.at_table.insert(child);
                    }
                }
                None => {
                    self.back_to_sleep(woken);
                    // Nobody is woken to look for food in the dark: they go
                    // when they are up.
                    let carer = &carers[0];
                    let up = self.humans.registry.get_human(carer);
                    let free = up.is_some_and(|h| !h.circadian.asleep)
                        && !self.is_on_an_errand(carer)
                        && !self.actions.afloat(carer)
                        && matches!(self.cognition_provider(carer), CognitionProvider::Native);
                    if free {
                        going_out.insert(carer.clone());
                    }
                }
            }
        }
        Ok(going_out)
    }

    /// `child` cries with nobody up. It wakes some of those asleep in the
    /// same home, or `nearest` lying beside it anywhere else. Returns them
    /// with the sleep they were woken from.
    fn cry_out(&mut self, child: &str, nearest: &str) -> Vec<(String, Slumber)> {
        self.wake_those_who_hear(child, Some(nearest), cry_db)
    }

    /// Whoever has just been attacked shouts, and may wake those asleep in
    /// the same home (D53). They stay awake.
    pub(super) fn the_attacked_shout(&mut self) {
        for id in self.humans.take_attacked() {
            let Some(h) = self.humans.registry.get_human(&id) else {
                continue;
            };
            if h.circadian.asleep || !matches!(h.profile.status, HumanStatus::Alive) {
                continue;
            }
            let (sex, age) = (*h.biological_sex(), h.development.age_years);
            self.wake_those_who_hear(&id, None, |away_m| shout_db(away_m, sex, age));
        }
    }

    /// `child`, or anybody else, makes a noise of `level_db` at each distance
    /// (m), and wakes some of those asleep in the same home, or `nearest`
    /// lying beside them anywhere else. Returns them with the sleep they were
    /// woken from.
    fn wake_those_who_hear(
        &mut self,
        child: &str,
        nearest: Option<&str>,
        level_db: impl Fn(f64) -> f64,
    ) -> Vec<(String, Slumber)> {
        let cell = self.stands_at(child);
        let home = self.town_household(child);
        let at_home = if home.is_some() {
            self.home_cell(child) == Some(cell)
        } else {
            self.is_at_home(child, cell)
        };
        let hearers: Vec<(String, f64)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, HumanStatus::Alive) && h.circadian.asleep)
            // Only grown people's sleep was measured.
            .filter(|h| h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS)
            .map(|h| h.agent_id())
            .filter(|id| self.stands_at(id) == cell)
            .filter_map(|id| {
                let same_roof = at_home
                    && self.town_household(id) == home
                    && (home.is_some() || self.is_at_home(id, cell));
                let away = if same_roof {
                    self.sleeps_away_m(child, id)
                } else if nearest == Some(id) {
                    BESIDE_M
                } else {
                    return None;
                };
                Some((id.to_string(), level_db(away)))
            })
            .collect();
        let cries = self.humans.registry.get_human(child);
        let cries = cries.map_or(0, |h| h.profile.human_id.0);
        let now = self.sim_time_s ^ (cries << 40);
        let mut woken = Vec::new();
        for (id, level_db) in hearers {
            let Some(h) = self.humans.registry.get_human_mut(&id) else {
                continue;
            };
            let who = (h.profile.human_id.0 & 0xFFFF_FFFF) as u32;
            let mut drawn = 0;
            let rng = &self.rng;
            let mut draw = || {
                drawn += 1;
                rng.gen_f64_01(RngKey::new(
                    SubsystemId::Humans,
                    who,
                    CRY_EPOCH + drawn,
                    now,
                ))
            };
            let mut slumber = h
                .circadian
                .slumber
                .take()
                .unwrap_or_else(|| Slumber::drops_off(&mut draw));
            if slumber.stirred_by(level_db, h.development.age_years, draw()) {
                slumber.lighten(draw());
                h.circadian.wake();
                woken.push((id, slumber));
            } else {
                h.circadian.slumber = Some(slumber);
            }
        }
        woken
    }

    /// How far (m) `sleeper` lies from `child` in the home they share.
    fn sleeps_away_m(&self, child: &str, sleeper: &str) -> f64 {
        let at = |id: &str| self.positions.0.get(id).map(|p| p.position_m);
        let apart = match (self.town_household(child), at(child), at(sleeper)) {
            (None, Some(a), Some(b)) => (a.0 - b.0).hypot(a.1 - b.1),
            // Nobody has drawn the rooms of the homes in the town.
            _ => APART_IN_A_SQUARE * TOWN_HOME_M2.sqrt(),
        };
        apart.max(BESIDE_M)
    }

    /// Those a cry woke for nothing drop off again.
    fn back_to_sleep(&mut self, woken: Vec<(String, Slumber)>) {
        for (id, slumber) in woken {
            if let Some(h) = self.humans.registry.get_human_mut(&id) {
                h.circadian.asleep = true;
                h.circadian.slumber = Some(slumber);
            }
        }
    }

    fn model_breastfed_years(&self) -> f64 {
        self.feeding_model.breastfed_years
    }

    /// `child` eats up to `bite` (kg C) of what one of its carers has: the
    /// store at home, the larder in the town, or what they are picking.
    /// Returns who gave it, if there was anything.
    fn hand_feed(
        &mut self,
        child: &str,
        carers: &[String],
        bite: f64,
        dt_s: f64,
    ) -> Result<Option<String>, IslandLifeError> {
        if self.actions.afloat(child) {
            return Ok(None);
        }
        // Whoever is up already does it.
        let awake = |id: &String| {
            self.humans
                .registry
                .get_human(id)
                .is_some_and(|h| !h.circadian.asleep)
        };
        let giver = carers.iter().find(|c| awake(c)).unwrap_or(&carers[0]);
        let giver = giver.clone();
        let stands = self.stands_at(child);
        let owed = self.respired_since_meal.get(child).copied().unwrap_or(0.0);
        // They cook for the child as they would for themselves, if they are
        // there to (D59).
        let cooks =
            awake(&giver) && self.stands_at(&giver) == stands && !self.is_on_an_errand(&giver);
        if self.is_at_home(child, stands) && self.pantry_kg() > 0.0 {
            let ready_kg = if cooks {
                self.cook_or_serve(&giver, dt_s)?
            } else {
                self.pantry_kg()
            };
            if ready_kg <= 0.0 {
                return Ok(Some(giver));
            }
            self.eat_from_store(child, None, Material::PlantFood, ready_kg, dt_s)?;
        } else if self.home_cell(child) == Some(stands) {
            let larder = std::iter::once(child)
                .chain(carers.iter().map(String::as_str))
                .find_map(|id| self.larder_for(id));
            if let Some((owner, food)) = larder {
                let kg = self
                    .society
                    .holding(&owner, food)
                    .min(self.materials.stock_kg(food));
                let ready_kgc = if cooks {
                    self.cook_or_serve_in_town(&giver, dt_s)?
                } else {
                    f64::INFINITY
                };
                if ready_kgc <= 0.0 {
                    return Ok(Some(giver));
                }
                let kg = kg.min(ready_kgc / composition(food).carbon_per_kg);
                self.eat_from_store(child, Some(&owner), food, kg, dt_s)?;
            }
        }
        let left = self.respired_since_meal.get(child).copied().unwrap_or(0.0);
        if left < owed {
            return Ok(Some(giver));
        }
        for carer in carers {
            let Some(trip) = self.foraging.get(carer) else {
                continue;
            };
            if trip.buying || trip.from_home || trip.forage_s <= 0.0 {
                continue;
            }
            let share = ((trip.worked_s - trip.out_s) / trip.forage_s).clamp(0.0, 1.0);
            let kgc = bite.min(trip.kgc * share - trip.eaten_kgc);
            let cell = trip.cell;
            if kgc <= 0.0 {
                continue;
            }
            let mut eaten = 0.0;
            self.audited(|life, ledger| eaten = life.pick_and_eat(child, kgc, cell, ledger))?;
            if eaten > 0.0 {
                let per_kg = composition(Material::PlantFood).carbon_per_kg;
                if let Some(trip) = self.foraging.get_mut(carer) {
                    trip.eaten_kgc += eaten;
                    trip.load_kg = (trip.load_kg - eaten / per_kg).max(0.0);
                }
                return Ok(Some(carer.clone()));
            }
        }
        Ok(None)
    }

    /// Milk `mother` makes in a day (kg C): more for each child of hers who
    /// lives on it, up to the most measured.
    fn makes_milk_kgc_per_day(&self, mother: &str) -> f64 {
        let model = &self.feeding_model;
        let babies = self.humans.registry.iter().filter(|h| {
            matches!(h.profile.status, HumanStatus::Alive)
                && h.development.age_years < model.solids_from_years
                && mother_of(h).as_deref() == Some(mother)
        });
        (model.milk_kgc_per_day * babies.count().max(1) as f64).min(model.most_milk_kgc_per_day)
    }

    /// Milk `mother` has ready (kg C).
    fn milk_ready_kgc(&self, mother: &str) -> f64 {
        let now = self.sim_time_s as f64;
        let since = self
            .milk_from_s
            .get(mother)
            .copied()
            .unwrap_or(f64::NEG_INFINITY);
        (now - since).clamp(0.0, FULL_AFTER_S) / DAY_S * self.makes_milk_kgc_per_day(mother)
    }

    /// `mother` nurses `child`, who takes up to `bite` (kg C). Someone dying
    /// herself has no milk. Returns whether there was any.
    fn nurse(&mut self, mother: &str, child: &str, bite: f64) -> Result<bool, IslandLifeError> {
        if self
            .humans
            .registry
            .get_human(mother)
            .is_none_or(|h| h.dying().is_some())
        {
            return Ok(false);
        }
        let model = self.feeding_model;
        let ready = self.milk_ready_kgc(mother);
        let kgc = self.materials.nurse(mother, child, bite.min(ready));
        if kgc <= 0.0 {
            return Ok(false);
        }
        let now = self.sim_time_s as f64;
        let emptied = now - (ready - kgc) / self.makes_milk_kgc_per_day(mother) * DAY_S;
        self.milk_from_s.insert(mother.to_string(), emptied);

        let owed = self.respired_since_meal.get(child).copied().unwrap_or(0.0);
        let had_a_meal = self.ate.contains(child);
        self.feed_body(child, kgc, owed);
        // Nobody pours a drink of water to go with milk.
        if !had_a_meal {
            self.ate.remove(child);
        }
        self.respired_since_meal
            .insert(child.to_string(), (owed - kgc).max(0.0));
        // Milk is mostly water, more of it than its energy takes to turn
        // over, so what the child drinks with it is met in full.
        let kcal = kgc / respired_carbon_kg_per_kcal();
        let dry = self.lost_since_drink.get(child).copied().unwrap_or(0.0);
        let water_kg = dry.min(kcal * WATER_KG_PER_KCAL);
        self.water_body(child, water_kg, dry);
        self.lost_since_drink
            .insert(child.to_string(), dry - water_kg);

        // All of it is hers to eat and drink back, and making it took
        // energy that was not in it.
        *self
            .respired_since_meal
            .entry(mother.to_string())
            .or_insert(0.0) += kgc;
        *self
            .lost_since_drink
            .entry(mother.to_string())
            .or_insert(0.0) += water_kg;
        *self.labour_kcal.entry(mother.to_string()).or_insert(0.0) +=
            kcal * (1.0 / model.efficiency - 1.0);
        let day_kgc = self.quiet_day_kgc(mother)?;
        let day_water_kg = day_kgc / respired_carbon_kg_per_kcal() * WATER_KG_PER_KCAL;
        if let Some(h) = self.humans.registry.get_human_mut(mother) {
            h.needs
                .spend(kgc / model.efficiency / day_kgc, water_kg / day_water_kg);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional::commands::{Applied, IslandCommand};
    use crate::regional::create_human::{CreateLocation, IslandCreateHuman};
    use std::path::Path;

    fn repo(p: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(p)
    }

    fn canon() -> std::sync::Arc<mk_core::canon::CanonLocked> {
        std::sync::Arc::new(
            mk_core::canon::CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap(),
        )
    }

    fn island() -> IslandLife {
        let mut scenario =
            mk_island::IslandScenario::load(&repo("fixtures/island/default_scenario.json"))
                .unwrap();
        scenario.profile = mk_island::IslandProfile::test_small();
        scenario.seed = [0; 32];
        scenario.seed[0] = 16;
        scenario.canon_path = repo("fixtures/island/canon.json");
        scenario.spin_up_years = 0;
        scenario.estate_patch.tree_cap = 50;
        IslandLife::bootstrap(scenario, canon()).unwrap()
    }

    /// Gem-K's child of `age` years, at home with both parents.
    fn with_child(life: &mut IslandLife, age: f64) -> String {
        let (row, col) = life.placed.location;
        let request = IslandCreateHuman {
            name: "Tui".into(),
            biological_sex: BiologicalSex::Female,
            birth_timestamp: "1996-05-10T04:00:00Z".into(),
            age_years: age,
            height_cm: 170.0,
            build: "average".into(),
            hair_color: "dark_brown".into(),
            eye_color: "brown".into(),
            skin_tone: "olive".into(),
            location: CreateLocation::IslandCell { row, col },
            birthplace_here: true,
            birth_latitude: 0.0,
            birth_longitude: 0.0,
        };
        let Applied::Created(created) = life
            .apply_command(IslandCommand::CreateHuman(Box::new(request)))
            .unwrap()
        else {
            panic!("not created");
        };
        let id = created.agent_id;
        let child = life.humans.registry.get_human_mut(&id).unwrap();
        child
            .profile
            .canonical_schema
            .as_mut()
            .unwrap()
            .reproductive_systems
            .genetics_system
            .birth_records
            .push(mk_core::human::schema::BirthRecordSchema {
                birth_id: "birth".into(),
                genotype_id: "genotype".into(),
                father_id: "Gem-D".into(),
                mother_id: "Gem-K".into(),
                birth_timestamp: "tick-0".into(),
                agent_id: id.clone(),
                mutations: vec![],
            });
        life.keep_children_with_mothers();
        id
    }

    /// Bring `kg` of food home from the richest ground on the island.
    fn stock(life: &mut IslandLife, kg: f64) {
        let medium = mk_island::DomainLevel::Medium;
        let (rows, cols) = (life.domain.rows(medium), life.domain.cols(medium));
        let area = life.domain.cell_area_m2(medium);
        let cell = (0..rows * cols)
            .map(|i| (i / cols, i % cols))
            .max_by(|a, b| {
                let kgc = |c: &(usize, usize)| life.ecology.edible_kgc_m2(*c);
                kgc(a).total_cmp(&kgc(b))
            })
            .unwrap();
        life.audited(|life, ledger| {
            life.materials
                .gather_edible(kg, &mut life.ecology, cell, area, ledger)
                .unwrap();
        })
        .unwrap();
    }

    fn hunger(life: &IslandLife, id: &str) -> f64 {
        life.humans.registry.get_human(id).unwrap().needs.hunger
    }

    /// Leave `id` awake, hungry and owing half a quiet day's food.
    fn starve_a_little(life: &mut IslandLife, id: &str) -> f64 {
        let owed = 0.5 * life.quiet_day_kgc(id).unwrap();
        life.respired_since_meal.insert(id.into(), owed);
        let h = life.humans.registry.get_human_mut(id).unwrap();
        h.circadian.asleep = false;
        h.needs.glucose = 0.5;
        h.needs.hunger = 0.5;
        owed
    }

    #[test]
    fn milk_comes_out_of_the_mother_and_she_has_to_eat_it_back() {
        let mut life = island();
        let baby = with_child(&mut life, 0.1);
        let owed = starve_a_little(&mut life, &baby);
        life.respired_since_meal.insert("Gem-K".into(), 0.0);
        let mother = hunger(&life, "Gem-K");
        let store = life.pantry_kg();
        for _ in 0..240 {
            life.feed_small_children(60.0).unwrap();
        }
        assert!(hunger(&life, &baby) < 1e-6, "{}", hunger(&life, &baby));
        assert!(life.respired_since_meal[&baby] < 1e-9);
        assert!((life.respired_since_meal["Gem-K"] - owed).abs() < 1e-9);
        assert!(life.labour_kcal["Gem-K"] > 0.0);
        assert!(hunger(&life, "Gem-K") > mother);
        assert_eq!(life.pantry_kg(), store, "no food left the store");
        life.lost_since_drink.insert(baby.clone(), 0.1);
        life.drink_with_meals(60.0).unwrap();
        assert_eq!(life.lost_since_drink[&baby], 0.1, "water with its milk");
    }

    #[test]
    fn milk_runs_out_and_is_made_again_at_the_cited_rate() {
        let mut life = island();
        let baby = with_child(&mut life, 0.1);
        let day = life.feeding_model.milk_kgc_per_day;
        assert!((life.milk_ready_kgc("Gem-K") - day / 2.0).abs() < 1e-9);
        life.respired_since_meal.insert(baby.clone(), day);
        assert!(life.nurse("Gem-K", &baby, day).unwrap());
        assert!(life.milk_ready_kgc("Gem-K").abs() < 1e-9);
        assert!(!life.nurse("Gem-K", &baby, day).unwrap(), "empty");
        life.sim_time_s += 21_600;
        assert!((life.milk_ready_kgc("Gem-K") - day / 4.0).abs() < 1e-9);
    }

    #[test]
    fn a_mother_makes_milk_for_each_of_her_babies_up_to_the_most_measured() {
        let mut life = island();
        let model = life.feeding_model;
        for babies in 1..=5 {
            with_child(&mut life, 0.1);
            let made = life.makes_milk_kgc_per_day("Gem-K");
            let wanted = f64::from(babies) * model.milk_kgc_per_day;
            assert!((made - wanted.min(model.most_milk_kgc_per_day)).abs() < 1e-12);
        }
        assert!(model.most_milk_kgc_per_day < 5.0 * model.milk_kgc_per_day);
    }

    /// Two of five babies starved in a house with money and food in it,
    /// because their mother would have had more milk presently.
    #[test]
    fn a_baby_the_milk_does_not_reach_is_given_what_else_there_is() {
        let mut life = island();
        let baby = with_child(&mut life, 0.1);
        stock(&mut life, 20.0);
        let day = life.feeding_model.milk_kgc_per_day;
        let store = life.pantry_kg();
        for (owed, fed) in [(0.9 * day, false), (1.5 * day, true)] {
            starve_a_little(&mut life, &baby);
            life.respired_since_meal.insert(baby.clone(), owed);
            // The others have just had all she had.
            life.milk_from_s
                .insert("Gem-K".into(), life.sim_time_s as f64);
            for _ in 0..120 {
                life.feed_small_children(60.0).unwrap();
            }
            assert_eq!(life.pantry_kg() < store, fed, "owing {owed} kg C");
        }
    }

    #[test]
    fn an_emptied_breast_fills_before_the_next_feed_and_the_mother_sleeps() {
        let mut life = island();
        let baby = with_child(&mut life, 0.1);
        let day = life.feeding_model.milk_kgc_per_day;
        life.respired_since_meal.insert(baby.clone(), day);
        let mut hours_up = std::collections::BTreeSet::new();
        for minute in 0..24 * 60 {
            life.sim_time_s += 60;
            // A baby that is never satisfied, beside a mother who would
            // sleep all day.
            let h = life.humans.registry.get_human_mut(&baby).unwrap();
            h.circadian.asleep = false;
            h.needs.hunger = 0.8;
            let h = life.humans.registry.get_human_mut("Gem-K").unwrap();
            h.circadian.asleep = true;
            assert!(life.feed_small_children(60.0).unwrap().is_empty());
            let h = life.humans.registry.get_human("Gem-K").unwrap();
            if !h.circadian.asleep {
                hours_up.insert(minute);
            }
        }
        // Eleven feeds a day, each a few minutes.
        assert!(!hours_up.is_empty());
        assert!(hours_up.len() < 8 * 60, "{} minutes up", hours_up.len());
    }

    #[test]
    fn nobody_is_woken_to_look_for_food_that_is_not_there() {
        let mut life = island();
        let child = with_child(&mut life, 3.0);
        starve_a_little(&mut life, &child);
        for id in ["Gem-D", "Gem-K"] {
            let h = life.humans.registry.get_human_mut(id).unwrap();
            h.circadian.asleep = true;
        }
        assert!(life.feed_small_children(60.0).unwrap().is_empty());
        for id in ["Gem-D", "Gem-K"] {
            assert!(life.humans.registry.get_human(id).unwrap().circadian.asleep);
        }
    }

    /// Of 400 cries in the night, how many wake Gem-K, lying `away` (m).
    fn wakes_gem_k(away: f64) -> usize {
        let mut life = island();
        let baby = with_child(&mut life, 0.1);
        let mut there = life.positions.0["Gem-D"];
        life.positions.0.insert(baby.clone(), there);
        there.position_m.0 += away;
        life.positions.0.insert("Gem-K".into(), there);
        (0..400)
            .filter(|_| {
                life.sim_time_s += 60;
                let h = life.humans.registry.get_human_mut("Gem-K").unwrap();
                h.circadian.asleep = true;
                h.circadian.slumber = None;
                let woken = life.cry_out(&baby, "Gem-D");
                let up = woken.iter().any(|(id, _)| id == "Gem-K");
                let h = life.humans.registry.get_human("Gem-K").unwrap();
                assert_eq!(up, !h.circadian.asleep);
                up
            })
            .count()
    }

    #[test]
    fn a_cry_wakes_those_near_it_and_not_those_too_far_to_hear() {
        let (beside, across, far) = (wakes_gem_k(1.0), wakes_gem_k(8.0), wakes_gem_k(100.0));
        assert!(beside > across && across > 0, "{beside} and {across}");
        assert!(beside < 400, "not every cry wakes even those beside it");
        assert_eq!(far, 0);
    }

    /// Somebody attacked in the house in the night shouts, and does not
    /// always wake the other one, who stays up if woken.
    #[test]
    fn somebody_attacked_shouts_and_wakes_the_house() {
        let mut life = island();
        life.positions
            .0
            .insert("Gem-K".into(), life.positions.0["Gem-D"]);
        let mut woke = 0;
        for shouting in [true, false] {
            for _ in 0..200 {
                life.sim_time_s += 60;
                for (id, asleep) in [("Gem-D", false), ("Gem-K", true)] {
                    let h = life.humans.registry.get_human_mut(id).unwrap();
                    h.circadian.asleep = asleep;
                    h.circadian.slumber = None;
                }
                if shouting {
                    life.humans.attack_for_test("Gem-D");
                }
                life.the_attacked_shout();
                let up = !life
                    .humans
                    .registry
                    .get_human("Gem-K")
                    .unwrap()
                    .circadian
                    .asleep;
                assert!(shouting || !up, "nobody wakes to silence");
                woke += usize::from(up);
            }
        }
        assert!((1..200).contains(&woke), "{woke} of 200");
    }

    #[test]
    fn woken_for_nothing_they_drop_off_again() {
        let mut life = island();
        let child = with_child(&mut life, 3.0);
        starve_a_little(&mut life, &child);
        for id in ["Gem-D", "Gem-K"] {
            let h = life.humans.registry.get_human_mut(id).unwrap();
            h.circadian.asleep = true;
        }
        for _ in 0..60 {
            life.sim_time_s += 60;
            assert!(life.feed_small_children(60.0).unwrap().is_empty());
            for id in ["Gem-D", "Gem-K"] {
                let clock = &life.humans.registry.get_human(id).unwrap().circadian;
                assert!(clock.asleep && clock.slumber.is_some());
            }
        }
    }

    #[test]
    fn a_weaned_child_eats_from_the_store_and_wakes_somebody_to_do_it() {
        let mut life = island();
        let child = with_child(&mut life, 3.0);
        let owed = starve_a_little(&mut life, &child);
        stock(&mut life, 20.0);
        for id in ["Gem-D", "Gem-K"] {
            let h = life.humans.registry.get_human_mut(id).unwrap();
            h.circadian.asleep = true;
        }
        let store = life.pantry_kg();
        let up = |life: &IslandLife| {
            ["Gem-D", "Gem-K"]
                .iter()
                .filter(|id| !life.humans.registry.get_human(id).unwrap().circadian.asleep)
                .count()
        };
        let mut minutes = 0;
        while up(&life) == 0 {
            assert_eq!(life.pantry_kg(), store, "fed by nobody");
            life.sim_time_s += 60;
            life.feed_small_children(60.0).unwrap();
            minutes += 1;
            assert!(minutes < 60, "it cried an hour and nobody woke");
        }
        assert!(life.pantry_kg() < store);
        for _ in 0..240 {
            life.feed_small_children(60.0).unwrap();
        }
        assert!(hunger(&life, &child) < 1e-6);
        let kg = owed / composition(Material::PlantFood).carbon_per_kg;
        assert!((store - life.pantry_kg() - kg).abs() < 1e-9);
    }

    #[test]
    fn with_nothing_in_the_house_the_child_is_not_fed_and_somebody_goes_out() {
        let mut life = island();
        let child = with_child(&mut life, 3.0);
        starve_a_little(&mut life, &child);
        assert_eq!(life.pantry_kg(), 0.0);
        let out = life.feed_small_children(60.0).unwrap();
        assert_eq!(hunger(&life, &child), 0.5);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn a_child_nobody_feeds_starves() {
        let mut life = island();
        let child = with_child(&mut life, 3.0);
        // Anybody grown who is near would feed them: the house's cooks do,
        // and so do the people in the cottages.
        for human in life.humans.registry.get_all_humans_mut() {
            if human.agent_id() != child {
                human.profile.status = HumanStatus::Dead;
            }
        }
        let before = hunger(&life, &child);
        for _ in 0..48 {
            life.advance(3_600).unwrap();
        }
        assert!(hunger(&life, &child) > before + 0.3, "nobody fed them");
    }

    #[test]
    fn a_baby_and_a_toddler_live_through_a_week_with_their_parents() {
        let mut life = island();
        let baby = with_child(&mut life, 0.1);
        let toddler = with_child(&mut life, 3.0);
        let mut worst = [(0.0f64, 0.0f64); 2];
        for _ in 0..24 * 7 {
            life.advance(3_600).unwrap();
            for (id, worst) in [&baby, &toddler].into_iter().zip(&mut worst) {
                let h = life.humans.registry.get_human(id).unwrap();
                assert!(
                    matches!(h.profile.status, HumanStatus::Alive),
                    "{:?} after {worst:?}",
                    h.death_reason
                );
                worst.0 = worst.0.max(h.needs.hunger);
                worst.1 = worst.1.max(h.needs.thirst);
            }
        }
        eprintln!("worst hunger and thirst: baby, toddler {worst:?}");
        for id in ["Gem-D", "Gem-K"] {
            let h = life.humans.registry.get_human(id).unwrap();
            eprintln!(
                "{id}: hunger {} reserve {}",
                h.needs.hunger, h.needs.energy_reserve
            );
        }
        assert!(!life.milk_from_s.is_empty(), "the baby was nursed");
        assert!(worst[0].0 < 0.7, "{worst:?}");
        let json = serde_json::to_string(&life.snapshot()).unwrap();
        let mut again = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
        for _ in 0..12 {
            life.advance(3_600).unwrap();
            again.advance(3_600).unwrap();
        }
        assert_eq!(life.state_digest(), again.state_digest());
    }

    /// What a child puts on it has to eat, and it goes into its body.
    #[test]
    fn a_growing_child_eats_what_it_grows_by() {
        let mut life = island();
        let baby = with_child(&mut life, 0.75);
        let weight = |life: &IslandLife| {
            let h = life.humans.registry.get_human(&baby).unwrap();
            h.body.weight_kg
        };
        let owed = |life: &IslandLife| life.respired_since_meal.get(&baby).copied().unwrap_or(0.0);
        life.advance(3_600).unwrap();
        let was = (
            weight(&life),
            life.materials.body_carbon_kg(&baby).unwrap() + owed(&life),
        );
        let days = 10;
        for _ in 0..days * 24 {
            life.advance(3_600).unwrap();
        }
        let gained_kg = weight(&life) - was.0;
        assert!(gained_kg > 0.1, "{gained_kg} kg in {days} days");
        let kept_kgc = life.materials.body_carbon_kg(&baby).unwrap() + owed(&life) - was.1;
        let grew_kgc = gained_kg * crate::regional::materials::BODY_CARBON_PER_KG;
        assert!(
            (kept_kgc / grew_kgc - 1.0).abs() < 0.02,
            "{kept_kgc} kg C for {grew_kgc}"
        );
        // As much as was measured in what children put on.
        let library =
            crate::validation::ReferenceLibrary::load(&crate::validation::default_reference_dir())
                .unwrap();
        let item = library.item(
            crate::validation::ReferenceDomain::Humans,
            "energy_in_new_tissue",
        );
        let kcal_per_kg = item.and_then(|i| i.point()).unwrap() * 1_000.0 / 4.184;
        let eaten = crate::regional::materials::BODY_CARBON_PER_KG
            / crate::regional::materials::respired_carbon_kg_per_kcal();
        assert!((eaten / kcal_per_kg - 1.0).abs() < 0.1, "{eaten} kcal/kg");
    }

    /// The town's first children came with their families: the mother who
    /// brought a baby nurses it and it goes where she goes.
    #[test]
    fn the_towns_first_babies_are_nursed_by_the_mothers_they_came_with() {
        let mut life = island();
        let children: Vec<String> = life
            .humans
            .registry
            .iter()
            .filter(|h| h.development.age_years < 18.0)
            .map(|h| h.agent_id().to_string())
            .collect();
        assert!(!children.is_empty());
        for id in &children {
            let h = life.humans.registry.get_human(id).unwrap();
            let weight = crate::humans::growth::adult_reference_weight_kg(*h.biological_sex())
                * crate::humans::growth::weight_fraction(
                    *h.biological_sex(),
                    h.development.age_years,
                );
            assert!(
                h.body.weight_kg < 2.5 * weight,
                "{id}: {} kg",
                h.body.weight_kg
            );
            let (father, mother) = life
                .humans
                .registry
                .get_human(id)
                .unwrap()
                .parent_agent_ids()
                .unwrap();
            let sex = |id: &str| *life.humans.registry.get_human(id).unwrap().biological_sex();
            assert_eq!(sex(&father), BiologicalSex::Male);
            assert_eq!(sex(&mother), BiologicalSex::Female);
            assert_eq!(life.town_household(&mother), life.town_household(id));
        }
        // The youngest of this town's children is made a small baby.
        let age = |id: &String| {
            let h = life.humans.registry.get_human(id).unwrap();
            h.development.age_years
        };
        let baby = children
            .iter()
            .min_by(|a, b| age(a).total_cmp(&age(b)))
            .unwrap()
            .clone();
        let h = life.humans.registry.get_human_mut(&baby).unwrap();
        h.development = crate::humans::DevelopmentSnapshot::new(0.1);
        h.body.weight_kg = 5.0;
        let mother = mother_of(h).unwrap();
        for _ in 0..24 {
            life.advance(3_600).unwrap();
            let at = |id: &str| life.humans.registry.get_human(id).unwrap().position;
            assert_eq!(at(&baby), at(&mother));
        }
        assert!(life.milk_from_s.contains_key(&mother), "{mother} nursed");
        assert!(hunger(&life, &baby) < 0.6);
    }

    /// An island saved before that was recorded gets it as time goes on, and
    /// loading it changes nothing.
    #[test]
    fn a_town_saved_without_parents_finds_them_within_the_hour() {
        let mut life = island();
        let ids: Vec<String> = life.townsfolk.iter().cloned().collect();
        for id in &ids {
            let h = life.humans.registry.get_human_mut(id).unwrap();
            if let Some(schema) = h.profile.canonical_schema.as_mut() {
                schema
                    .reproductive_systems
                    .genetics_system
                    .birth_records
                    .clear();
            }
            // They had grown-up bodies, too.
            if h.development.age_years < 18.0 {
                h.body.weight_kg = 90.0;
                h.body.height_cm = 180.0;
                life.materials.correct_body(id, 90.0);
            }
        }
        let json = serde_json::to_string(&life.snapshot()).unwrap();
        let mut old = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!(old.state_digest(), life.state_digest());
        old.advance(3_600).unwrap();
        for id in &ids {
            let h = old.humans.registry.get_human(id).unwrap();
            assert_eq!(
                h.parent_agent_ids().is_some(),
                h.development.age_years < 18.0,
                "{id}"
            );
            let now = life.humans.registry.get_human(id).unwrap();
            if h.development.age_years < 10.0 {
                assert!(h.body.weight_kg < 60.0, "{id}: {} kg", h.body.weight_kg);
                let kgc = old.materials.body_carbon_kg(id).unwrap();
                assert!(kgc < life.materials.body_carbon_kg(id).unwrap());
                assert!(h.body.height_cm < now.body.height_cm);
            }
        }
    }
}
