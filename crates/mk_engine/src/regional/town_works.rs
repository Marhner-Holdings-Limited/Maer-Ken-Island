//! The people who keep the town going: an operator who looks after the power
//! plant and the oil plant, a housing manager and an accountant (owner,
//! 2026-11-28: the utilities start tiny; D100).
//!
//! Work falls due as time passes and waits until somebody does it. They go in
//! when there is enough to be worth it, are paid for what they do, and what
//! nobody does has its consequence: a week without the operator's rounds and
//! both plants shut themselves down, and rent nobody has been round for is
//! not collected.

use super::housing::TownHousing;
use super::life::{IslandLife, IslandLifeError};
use super::town::{self, Opening};
use crate::humans::ActionKind;

const DAY_S: f64 = 86_400.0;

/// The operator's daily rounds of both plants (h). A choice: nobody has
/// published how long one takes at a plant this small.
const ROUNDS_H_PER_DAY: f64 = 3.0;
/// Looking after one home: repairs, viewings, the rent (h a week). A choice.
const HOME_H_PER_WEEK: f64 = 1.5;
/// Keeping one business's books (h a day), besides its pay runs. A choice.
const BOOKS_H_PER_DAY: f64 = 1.0 / 3.0;
/// After this many days undone, no more work piles up and it shows. A choice.
const NEGLECTED_DAYS: f64 = 7.0;
/// Stripping down and rebuilding the turbines (h). A choice (D72).
const OVERHAUL_H: f64 = 80.0;
/// Hours of work that must be waiting before anybody goes in for it. A choice.
const WORTH_GOING_FOR_H: f64 = 1.0;

/// Putting in a bigger turbine with its pipe and line (h). A choice: nobody
/// has published the hours for a plant this small.
const BIGGER_PLANT_H: f64 = 400.0;

/// The overhaul's place among the work waiting.
const OVERHAUL: &str = "overhaul";
/// The bigger plant's.
const BIGGER_PLANT: &str = "bigger plant";

/// The first posts at the town's utilities.
pub fn openings(has_plants: bool) -> Vec<Opening> {
    let job = |enterprise: &str, role: &str| Opening {
        enterprise: enterprise.to_string(),
        role: role.to_string(),
        staff: 1,
    };
    let mut posts = vec![
        job(town::HOMES, "housing manager"),
        job(town::BANK, town::ACCOUNTANT),
        job(town::FORESTRY, "forester and builder"),
    ];
    if has_plants {
        posts.push(job(town::POWER, "plant operator"));
    }
    posts
}

impl TownHousing {
    /// Hours of work waiting at `enterprise`.
    pub fn hours_waiting(&self, enterprise: &str) -> f64 {
        let waiting = |key: &str| self.work_waiting_s.get(key).copied().unwrap_or(0.0);
        let overhaul = if enterprise == town::POWER {
            waiting(OVERHAUL) + waiting(BIGGER_PLANT)
        } else {
            0.0
        };
        (waiting(enterprise) + overhaul) / 3_600.0
    }

    /// Whoever is at work at `enterprise` gets through up to `hours` of what
    /// waits there. Returns how long there was work for.
    pub(super) fn work_off(&mut self, enterprise: &str, hours: f64) -> f64 {
        let mut left_s = hours * 3_600.0;
        let keys: &[&str] = if enterprise == town::POWER {
            &[town::POWER, OVERHAUL, BIGGER_PLANT]
        } else {
            &[enterprise]
        };
        for key in keys {
            if let Some(waiting) = self.work_waiting_s.get_mut(*key) {
                let done = waiting.min(left_s);
                *waiting -= done;
                left_s -= done;
            }
        }
        hours - left_s / 3_600.0
    }
}

/// Whether what is done at `enterprise` is counted here.
pub(super) fn has_a_list(enterprise: &str) -> bool {
    [town::POWER, town::HOMES, town::BANK].contains(&enterprise)
}

impl IslandLife {
    /// Hours of work a day `enterprise` makes.
    fn makes_h_per_day(&self, enterprise: &str) -> f64 {
        match enterprise {
            town::POWER => ROUNDS_H_PER_DAY,
            town::HOMES => {
                let homes = self.housing.as_ref().map_or(0, |h| h.homes.len());
                homes as f64 * HOME_H_PER_WEEK / 7.0
            }
            town::BANK => {
                let businesses = self.money.as_ref().map_or(0, |m| m.enterprises.len());
                businesses as f64 * BOOKS_H_PER_DAY
            }
            _ => 0.0,
        }
    }

    /// Whether `enterprise` has a post, filled or not.
    fn has_posts(&self, enterprise: &str) -> bool {
        self.money
            .as_ref()
            .and_then(|m| m.enterprise(enterprise))
            .is_some_and(|e| !e.staff.is_empty() || !e.vacancies.is_empty())
    }

    /// Whether `enterprise`'s work has been let go for a week.
    pub fn is_neglected(&self, enterprise: &str) -> bool {
        let most_s = NEGLECTED_DAYS * self.makes_h_per_day(enterprise) * 3_600.0;
        most_s > 0.0
            && self.has_posts(enterprise)
            && self
                .housing
                .as_ref()
                .and_then(|h| h.work_waiting_s.get(enterprise))
                .is_some_and(|waiting| *waiting >= most_s)
    }

    /// `dt_s` more of the town's work falls due, and turbines somebody has
    /// finished overhauling go back to work as new.
    pub(super) fn work_falls_due(&mut self, dt_s: f64) {
        let mut due = Vec::new();
        for enterprise in [town::POWER, town::HOMES, town::BANK] {
            if self.has_posts(enterprise) {
                due.push((enterprise, self.makes_h_per_day(enterprise) * 3_600.0));
            }
        }
        let has_operator = self.has_posts(town::POWER);
        let Some(housing) = self.housing.as_mut() else {
            return;
        };
        for (enterprise, a_day_s) in due {
            let waiting = housing
                .work_waiting_s
                .entry(enterprise.to_string())
                .or_insert(0.0);
            *waiting = (*waiting + a_day_s * dt_s / DAY_S).min(NEGLECTED_DAYS * a_day_s);
        }
        let worn = |plant: &&mut super::industry::hydro::HydroPlantState| plant.needs_overhaul();
        let mut plants: Vec<_> = self.hydro_plant_states.iter_mut().filter(worn).collect();
        plants.extend(
            housing
                .power
                .as_mut()
                .map(|p| &mut p.wear)
                .filter(|wear| wear.needs_overhaul()),
        );
        if plants.is_empty() || !has_operator {
            return;
        }
        match housing.work_waiting_s.get(OVERHAUL) {
            None => {
                housing
                    .work_waiting_s
                    .insert(OVERHAUL.to_string(), OVERHAUL_H * 3_600.0);
            }
            Some(left) if *left <= 0.0 => {
                for plant in plants {
                    plant.overhaul();
                }
                housing.work_waiting_s.remove(OVERHAUL);
            }
            Some(_) => {}
        }
    }

    /// Once the town has outgrown its power plant, the operator has a bigger
    /// one to put in, at the founders' expense (owner, 2026-11-28): they make
    /// up its wages. The old one runs until it is ready.
    pub(super) fn power_grows_with_the_town(&mut self) -> Result<(), IslandLifeError> {
        let left_s = self
            .housing
            .as_ref()
            .and_then(|h| h.work_waiting_s.get(BIGGER_PLANT).copied());
        if left_s.is_some_and(|s| s > 0.0) || !self.has_posts(town::POWER) {
            return Ok(());
        }
        let wanted = self.bigger_plant_wanted()?;
        let wear = self.new_plant_wear()?;
        let Some(housing) = self.housing.as_mut() else {
            return Ok(());
        };
        match (wanted, left_s) {
            (Some(_), None) => {
                housing
                    .work_waiting_s
                    .insert(BIGGER_PLANT.to_string(), BIGGER_PLANT_H * 3_600.0);
            }
            (wanted, Some(_)) => {
                housing.work_waiting_s.remove(BIGGER_PLANT);
                if let Some((supply, power)) = wanted.zip(housing.power.as_mut()) {
                    power.supply = supply;
                    power.wear = wear;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }

    /// Whether `id` works somewhere with a list of work and there is nothing
    /// on it worth their while now.
    pub(super) fn has_nothing_to_go_in_for(&self, id: &str) -> bool {
        let Some((money, housing)) = self.money.as_ref().zip(self.housing.as_ref()) else {
            return false;
        };
        let Some(business) = money
            .enterprises
            .iter()
            .filter(|e| has_a_list(&e.name) || e.name == town::FORESTRY)
            .find(|e| e.staff.iter().any(|s| s.person == id))
        else {
            return false;
        };
        let at_it = self
            .humans
            .registry
            .get_human(id)
            .is_some_and(|h| h.economy_action.kind == ActionKind::Work);
        let waiting = if business.name == town::FORESTRY {
            self.forestry_hours_waiting().unwrap_or(0.0)
        } else {
            housing.hours_waiting(&business.name)
        };
        if business.name == town::FORESTRY
            && (self.woodstore_is_low() || self.a_home_is_low_on_firewood())
        {
            // Not many hours' work, but people cook on it.
            return false;
        }
        if at_it {
            waiting <= 0.0
        } else {
            waiting < WORTH_GOING_FOR_H
        }
    }

    /// Who may put a tenant out: the housing manager, or whoever keeps Gem
    /// Homes' books while there is none.
    pub fn housing_managers(&self) -> Vec<String> {
        let managers: Vec<String> = self
            .money
            .iter()
            .filter_map(|m| m.enterprise(town::HOMES))
            .flat_map(|e| &e.staff)
            .filter(|s| !s.admin && self.living().any(|id| id == s.person))
            .map(|s| s.person.clone())
            .collect();
        if managers.is_empty() {
            self.payroll_processors(town::HOMES)
        } else {
            managers
        }
    }

    /// The wear every turbine starts with, by the reference packs.
    pub(super) fn new_plant_wear(
        &self,
    ) -> Result<super::industry::hydro::HydroPlantState, IslandLifeError> {
        super::industry::hydro::HydroPlantState::from_reference(self.labour.library())
            .map_err(IslandLifeError::Audit)
    }
}

#[cfg(test)]
mod tests {
    use super::super::illness::tests::island;
    use super::*;

    const DAY: f64 = 24.0;

    /// The operator's rounds keep the lights on.
    #[test]
    fn a_week_without_the_operator_stops_the_plants_and_their_rounds_start_them() {
        let mut life = island();
        let sold = |life: &IslandLife| {
            let housing = life.housing.as_ref().unwrap();
            housing.power.as_ref().unwrap().sold_kwh
        };
        life.town_power_step(3_600.0).unwrap();
        assert!(sold(&life) > 0.0, "the town has power");
        for _ in 0..7 {
            assert!(!life.is_neglected(town::POWER));
            life.work_falls_due(DAY * 3_600.0);
        }
        assert!(life.is_neglected(town::POWER));
        let before = sold(&life);
        life.town_power_step(3_600.0).unwrap();
        assert_eq!(sold(&life), before, "shut down");
        let housing = life.housing.as_mut().unwrap();
        assert_eq!(housing.work_off(town::POWER, 1.0), 1.0);
        life.town_power_step(3_600.0).unwrap();
        assert!(sold(&life) > before, "running again");
    }

    /// Worn turbines are stripped down by the operator, not by themselves.
    #[test]
    fn the_operator_overhauls_worn_turbines() {
        let mut life = island();
        let wear = |life: &mut IslandLife| {
            let housing = life.housing.as_mut().unwrap();
            let power = housing.power.as_mut().unwrap();
            power.wear.runs_for(power.wear.overhaul_interval_hours);
        };
        wear(&mut life);
        life.work_falls_due(60.0);
        let housing = life.housing.as_mut().unwrap();
        let waiting = housing.hours_waiting(town::POWER);
        assert!(waiting >= OVERHAUL_H);
        assert!(housing.power.as_ref().unwrap().wear.needs_overhaul());
        housing.work_off(town::POWER, waiting);
        life.work_falls_due(60.0);
        let housing = life.housing.as_ref().unwrap();
        assert!(!housing.power.as_ref().unwrap().wear.needs_overhaul());
        assert!(housing.hours_waiting(town::POWER) < 1.0);
    }

    /// The town outgrows the plant it started with, and gets a bigger one
    /// once the operator has put the hours in.
    #[test]
    fn a_town_that_outgrows_its_power_plant_gets_a_bigger_one() {
        let mut life = island();
        let plant = |life: &IslandLife| {
            let housing = life.housing.as_ref().unwrap();
            housing.power.as_ref().unwrap().supply.clone()
        };
        life.power_grows_with_the_town().unwrap();
        assert!(life.bigger_plant_wanted().unwrap().is_none(), "big enough");
        // As if it had been put in for half the homes there are.
        let homes = life.town_households().len() as f64;
        let kw = homes * life.housing_models().unwrap().home_kw;
        let site = plant(&life).site;
        let small = super::super::industry::hydro_sites::site_on_same_river(
            &life.physical,
            &life.domain,
            &site,
            0.5 * kw,
        );
        let housing = life.housing.as_mut().unwrap();
        housing.power.as_mut().unwrap().supply.site = small.expect("a smaller site");
        let before = plant(&life);
        life.power_grows_with_the_town().unwrap();
        let housing = life.housing.as_mut().unwrap();
        let waiting = housing.hours_waiting(town::POWER);
        assert!(waiting >= BIGGER_PLANT_H, "{waiting} h");
        housing.work_off(town::POWER, 0.5 * waiting);
        life.power_grows_with_the_town().unwrap();
        assert_eq!(plant(&life), before, "the old one runs until then");
        let housing = life.housing.as_mut().unwrap();
        housing.work_off(town::POWER, waiting);
        life.power_grows_with_the_town().unwrap();
        let now = plant(&life);
        assert!(now.line.delivered_kw(now.site.design.rated_kw) > kw);
        life.power_grows_with_the_town().unwrap();
        let housing = life.housing.as_ref().unwrap();
        assert_eq!(housing.hours_waiting(town::POWER), 0.0, "and no bigger");
        let restored = IslandLife::restore(life.canon.clone(), life.snapshot()).unwrap();
        assert_eq!(restored.state_digest(), life.state_digest());
    }

    /// Gem Forestry's worker stocks the founders' woodstore, and builds the
    /// town a home when somebody needs one, out of trees that were standing.
    #[test]
    fn the_forester_fells_firewood_and_builds_a_home_when_one_is_wanted() {
        let mut life = island();
        let money = life.money.as_ref().unwrap();
        let forester = money.enterprise(town::FORESTRY).unwrap().staff[0]
            .person
            .clone();
        let homes = life.housing.as_ref().unwrap().homes.len();
        let mut hours = 0;
        assert!(life.woodstore_is_low() && !life.has_nothing_to_go_in_for(&forester));
        while life.woodstore_is_low() && hours < 500 {
            life.forestry_work(&forester, 1.0).unwrap();
            hours += 1;
        }
        assert!(!life.woodstore_is_low(), "after {hours} h");
        if !life.a_home_is_wanted() {
            // A household outgrows its home.
            let housing = life.housing.as_mut().unwrap();
            for home in housing.homes.iter_mut().filter(|h| !h.on_estate) {
                home.bedrooms = 0;
            }
        }
        assert!(life.a_home_is_wanted());
        let waiting = life.forestry_hours_waiting().unwrap();
        assert!(waiting > 1_000.0, "{waiting} h");
        let mut hours = 0.0;
        while life.housing.as_ref().unwrap().homes.len() == homes && hours < 10_000.0 {
            hours += life.forestry_work(&forester, 4.0).unwrap();
        }
        assert_eq!(life.housing.as_ref().unwrap().homes.len(), homes + 1);
        assert!(hours > 1_000.0, "{hours} h is not instant");
        assert!(!life.a_home_is_wanted(), "one stands empty now");
        let restored = IslandLife::restore(life.canon.clone(), life.snapshot()).unwrap();
        assert_eq!(restored.state_digest(), life.state_digest());
    }
}
