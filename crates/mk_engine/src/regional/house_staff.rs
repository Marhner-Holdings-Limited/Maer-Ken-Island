//! The founders' house staff: a maid, and kitchen staff who also wait on
//! the house (owner, 2026-10-13). Gem-D employs them, houses them on the
//! estate and pays them out of their own money (D98).
//!
//! Kitchen staff cook the household's meals before anybody has to; the maid,
//! and whoever is not needed at the stove, split firewood when it runs low,
//! and clean and wash for as long as the people of the house make work for
//! them. What is left undone builds up, and
//! a week of it is unpleasant to live in.

use mk_core::human::HumanStatus;

use super::economy::money::Holder;
use super::embodiment::CognitionProvider;
use super::housing::TownHousing;
use super::labour::LabourBody;
use super::life::{IslandLife, IslandLifeError, EMPTY_POT_KG};
use super::town::{self, Opening};
use crate::humans::feelings;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

const DAY_S: u64 = 86_400;

/// Housework this many days behind, the house is dirty, and gets no dirtier.
/// A choice.
const DIRTY_AFTER_DAYS: f64 = 7.0;

/// The kitchen starts on a meal once the household is owed this much of a
/// day's food: about one meal of three. A choice.
const A_MEAL_DAYS: f64 = 1.0 / 3.0;

/// Days of cooking there is firewood split for before anybody splits more.
/// A choice.
const FIREWOOD_DAYS: f64 = 7.0;

/// The post the maid has; those after it are the kitchen's.
const MAIDS_PLACE: usize = 0;

const EFFORT: &str = "standing_light_work";

/// One maid and two kitchen staff (owner, 2026-10-13).
pub fn openings() -> Vec<Opening> {
    let job = |role: &str, staff| Opening {
        enterprise: town::ESTATE_HOUSE.to_string(),
        role: role.to_string(),
        staff,
    };
    vec![job("maid", 1), job("kitchen staff", 2)]
}

/// Cleaning and washing one grown person makes in a day (s): the mean of what
/// New Zealand's women and men each did.
pub fn housework_s_per_person_day(library: &ReferenceLibrary) -> Result<f64, String> {
    const KEY: &str = "cleaning_and_laundry_minutes";
    let minutes = |who: &str| {
        library
            .item(ReferenceDomain::Industry, KEY)
            .and_then(|i| i.table())
            .and_then(|t| t.get(who, "minutes_per_day"))
            .ok_or_else(|| format!("industry/{KEY}/{who} is missing"))
    };
    Ok(0.5 * (minutes("women")? + minutes("men")?) * 60.0)
}

impl TownHousing {
    /// Housework waiting at the founders' house (s).
    pub fn founders_housework_s(&self) -> f64 {
        self.founders_housework_s
    }
}

impl IslandLife {
    /// The founders' house gets dirty with the people in it, and once a day
    /// they feel it if it has been let go.
    pub(super) fn house_gets_dirty(&mut self, dt_s: u64) -> Result<(), IslandLifeError> {
        let people = self.people_at_home() as f64;
        let a_day_s =
            housework_s_per_person_day(self.labour.library()).map_err(IslandLifeError::Audit)?;
        let household = self.founders_household();
        let most_s = DIRTY_AFTER_DAYS * a_day_s * household.len() as f64;
        let Some(housing) = self.housing.as_mut() else {
            return Ok(());
        };
        let made_s = people * a_day_s * dt_s as f64 / DAY_S as f64;
        let waiting_s = (housing.founders_housework_s + made_s).min(most_s);
        housing.founders_housework_s = waiting_s;
        if self.sim_time_s.is_multiple_of(DAY_S) && most_s > 0.0 && waiting_s >= most_s {
            for id in household {
                self.moves(&id, feelings::A_DIRTY_HOUSE);
            }
        }
        Ok(())
    }

    /// Everyone living who belongs to the founders' house.
    pub(super) fn founders_household(&self) -> Vec<String> {
        self.humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, HumanStatus::Alive))
            .map(|h| h.agent_id())
            .filter(|id| !self.townsfolk.contains(*id))
            .map(str::to_string)
            .collect()
    }

    /// Whose money pays for what `id` buys: their own, or for the partner or
    /// child of whoever owns the estate, the owner's. An external agent's is
    /// spent only when it chooses.
    pub(super) fn purse_of(&self, id: &str) -> String {
        let own = id.to_string();
        let Some(money) = self.money.as_ref().filter(|m| !m.owns_a_share(id)) else {
            return own;
        };
        if self.townsfolk.contains(id) {
            return own;
        }
        let parents = self
            .humans
            .registry
            .get_human(id)
            .and_then(|h| h.parent_agent_ids());
        let family = parents
            .into_iter()
            .flat_map(|(father, mother)| [father, mother])
            .chain(self.partner_of(id));
        family
            .into_iter()
            .find(|who| {
                let holder = Holder::Person(who.clone());
                money.owners.iter().any(|(owner, _)| *owner == holder)
                    && self.is_alive(who)
                    && matches!(self.cognition_provider(who), CognitionProvider::Native)
            })
            .unwrap_or(own)
    }

    /// `id`, who holds the post `place` in the house and is at work, does
    /// what there is to do for `dt_s`.
    pub(super) fn keep_house(
        &mut self,
        id: &str,
        place: usize,
        dt_s: f64,
    ) -> Result<(), IslandLifeError> {
        if place != MAIDS_PLACE && self.a_meal_is_wanted()? {
            self.cook_or_serve(id, dt_s)?;
            return Ok(());
        }
        // Nobody cooks without firewood.
        if self.split_wood_kg < self.firewood_wanted_kg() && self.unsplit_wood_kg() > 0.0 {
            let Some(body) = self
                .humans
                .registry
                .get_human(id)
                .map(LabourBody::from_human)
            else {
                return Ok(());
            };
            return self.split_wood_by(vec![(id.to_string(), body)], dt_s);
        }
        let Some(housing) = self.housing.as_mut() else {
            return Ok(());
        };
        let done_s = housing.founders_housework_s.min(dt_s);
        housing.founders_housework_s -= done_s;
        if done_s > 0.0 {
            let met = self.labour.met(EFFORT).map_err(IslandLifeError::Labour)?;
            self.stands_cooking(id, met, done_s, dt_s)?;
        }
        Ok(())
    }

    /// Firewood the staff keep by the stove (kg).
    fn firewood_wanted_kg(&self) -> f64 {
        let household = self.founders_household().len() as f64;
        self.wood_burner.as_ref().map_or(0.0, |burner| {
            burner.spec.cooking_kg(household * FIREWOOD_DAYS)
        })
    }

    /// Whether the founders' household is due a meal that nobody has cooked.
    fn a_meal_is_wanted(&self) -> Result<bool, IslandLifeError> {
        let Some(burner) = self.wood_burner.as_ref() else {
            return Ok(false);
        };
        let kitchen = &burner.kitchen;
        if kitchen.cooked_kg > EMPTY_POT_KG
            || self.pantry_kg() <= EMPTY_POT_KG
            || self.split_wood_kg <= 0.0
        {
            return Ok(false);
        }
        if kitchen.on_the_stove.is_some() {
            return Ok(true);
        }
        let people = self.people_at_home() as f64;
        Ok(people > 0.0 && self.a_meal_for_everyone()?.1 >= people * A_MEAL_DAYS)
    }
}
