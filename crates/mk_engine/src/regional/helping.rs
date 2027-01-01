//! What people do for each other because of who they are to each other
//! (realism programme R7, D49): show each other how, and share food.
//!
//! Neither is a job or a rule. Lessons happen when two people talk; food is
//! shared when somebody with some chooses to give (`ActionKind::Transfer`)
//! and a friend beside them is going hungry.

use std::collections::BTreeMap;

use mk_core::human::HumanStatus;
use mk_island::DomainLevel;

use super::life::{IslandLife, IslandLifeError, HUNGRY, MEALS_A_DAY};
use super::materials::composition;
use crate::humans::bonds::Closeness;
use crate::humans::{ActionKind, HumanBeing};

impl IslandLife {
    /// `a` and `b` have talked for `dt_s`: each shows the other what they
    /// know how to do and the other does not.
    pub(super) fn teach_each_other(&mut self, a: &str, b: &str, dt_s: f64) {
        let now_s = self.sim_time_s as f64;
        for (teacher, learner) in [(a, b), (b, a)] {
            self.skills
                .show(&self.learning, teacher, learner, now_s, dt_s);
        }
    }

    /// The living townspeople standing in the town, or among the cottages on
    /// the estate: whoever could be handed something at a neighbour's door.
    fn about(&self, place: Option<(usize, usize)>) -> Vec<&HumanBeing> {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        self.humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, HumanStatus::Alive))
            .filter(|h| self.town_household(h.agent_id()).is_some())
            .filter(|h| Some(self.standing_cell(h.agent_id(), rows, cols)) == place)
            .filter(|h| !self.actions.afloat(h.agent_id()))
            .collect()
    }

    /// Whether `h` is hungry, with nothing at home and no way to buy it.
    fn goes_hungry(&self, h: &HumanBeing) -> bool {
        let id = h.agent_id();
        h.needs.hunger >= HUNGRY && self.larder_for(id).is_none() && !self.can_buy_food(id)
    }

    /// The closest friend `h` has among `hungry`, the first of equals.
    fn closest_friend<'a>(h: &HumanBeing, hungry: &[&'a HumanBeing]) -> Option<&'a HumanBeing> {
        let hours = |id: &str| h.time_together.get(id).copied().unwrap_or(0.0);
        hungry
            .iter()
            .filter(|f| h.closeness_to(f.agent_id()) >= Closeness::Friend)
            .max_by(|x, y| {
                let (x, y) = (x.agent_id(), y.agent_id());
                hours(x).total_cmp(&hours(y)).then_with(|| y.cmp(x))
            })
            .copied()
    }

    /// How hungry the friend is whom each person with food at home could
    /// feed, for those who have one: they see it, and it weighs with them.
    pub(super) fn hungry_friends(&self) -> BTreeMap<String, f64> {
        let mut all = self.hungry_friends_in(self.town_cell);
        all.extend(self.hungry_friends_in(self.farm_cell()));
        all
    }

    fn hungry_friends_in(&self, place: Option<(usize, usize)>) -> BTreeMap<String, f64> {
        let about = self.about(place);
        let hungry: Vec<&HumanBeing> = about
            .iter()
            .filter(|h| self.goes_hungry(h))
            .copied()
            .collect();
        if hungry.is_empty() {
            return BTreeMap::new();
        }
        about
            .iter()
            .filter(|h| self.larder_for(h.agent_id()).is_some())
            .filter_map(|h| {
                let friend = Self::closest_friend(h, &hungry)?;
                Some((h.agent_id().to_string(), friend.needs.hunger))
            })
            .collect()
    }

    /// Whoever chooses to give, and has food at home in the town, gives their
    /// closest friend there who has none and no money for any a meal's worth.
    /// The food changes hands in the larders; nothing is made.
    pub(super) fn share_food(&mut self) -> Result<(), IslandLifeError> {
        self.share_food_in(self.town_cell)?;
        self.share_food_in(self.farm_cell())
    }

    fn share_food_in(&mut self, place: Option<(usize, usize)>) -> Result<(), IslandLifeError> {
        let givers: Vec<String> = self
            .about(place)
            .iter()
            .filter(|h| h.economy_action.kind == ActionKind::Transfer && !h.circadian.asleep)
            .map(|h| h.agent_id().to_string())
            .collect();
        for giver in &givers {
            // Afresh for each: somebody may just have been given a meal.
            let mut hungry = self.about(place);
            hungry.retain(|h| self.goes_hungry(h));
            let friend = self
                .humans
                .registry
                .get_human(giver)
                .and_then(|h| Self::closest_friend(h, &hungry))
                .map(|f| f.agent_id().to_string());
            let (Some(friend), Some((owner, food))) = (friend, self.larder_for(giver)) else {
                continue;
            };
            // A meal, and never more than half of what there is.
            let meal_kg =
                self.quiet_day_kgc(&friend)? / MEALS_A_DAY / composition(food).carbon_per_kg;
            let kg = meal_kg.min(self.society.holding(&owner, food) / 2.0);
            self.society
                .debit_holding(&owner, food, kg)
                .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
            self.society.credit_holding(&friend, food, kg);
            self.humans.has_given(giver, &friend);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional::materials::Material;
    use crate::regional::skills::Task;
    use std::path::Path;

    fn island() -> IslandLife {
        let repo = |p: &str| Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(p);
        let canon = repo("fixtures/island/canon.json");
        let mut scenario =
            mk_island::IslandScenario::load(&repo("fixtures/island/default_scenario.json"))
                .unwrap();
        scenario.profile = mk_island::IslandProfile::test_small();
        scenario.seed = [0; 32];
        scenario.seed[0] = 16;
        scenario.canon_path = canon.clone();
        scenario.spin_up_years = 0;
        scenario.estate_patch.tree_cap = 50;
        let canon = std::sync::Arc::new(mk_core::canon::CanonLocked::load(&canon).unwrap());
        IslandLife::bootstrap(scenario, canon).unwrap()
    }

    /// Two grown townspeople of different households who live in one place:
    /// the first has 10 kg of potatoes and means to give, the second nothing to eat or to pay with.
    fn one_with_and_one_without(life: &mut IslandLife) -> (String, String) {
        // Nobody can buy anything.
        life.stall_models = None;
        let grown: Vec<String> = life
            .humans
            .registry
            .iter()
            .filter(|h| h.development.age_years >= 18.0)
            .map(|h| h.agent_id().to_string())
            .filter(|id| life.townsfolk.contains(id))
            .collect();
        let giver = grown[0].clone();
        let friend = grown
            .iter()
            .filter(|id| life.town_household(id) != life.town_household(&giver))
            .find(|id| life.home_cell(id) == life.home_cell(&giver))
            .unwrap()
            .clone();
        for id in life.townsfolk.clone() {
            for food in [Material::PlantFood, Material::Meat] {
                let kg = life.society.holding(&id, food);
                life.society.debit_holding(&id, food, kg).unwrap();
            }
        }
        life.society
            .credit_holding(&giver, Material::PlantFood, 10.0);
        let h = life.humans.registry.get_human_mut(&giver).unwrap();
        h.economy_action.kind = ActionKind::Transfer;
        h.circadian.asleep = false;
        let h = life.humans.registry.get_human_mut(&friend).unwrap();
        h.needs.hunger = 0.6;
        (giver, friend)
    }

    #[test]
    fn a_hungry_friend_is_given_a_meal() {
        let mut life = island();
        let (giver, friend) = one_with_and_one_without(&mut life);
        let has = |life: &IslandLife, id: &str| life.society.holding(id, Material::PlantFood);
        // Not a friend yet.
        life.share_food().unwrap();
        assert_eq!(has(&life, &friend), 0.0);

        life.humans.spend_time_together(&giver, &friend, 100.0);
        // Nor before they are hungry.
        life.humans
            .registry
            .get_human_mut(&friend)
            .unwrap()
            .needs
            .hunger = 0.1;
        life.share_food().unwrap();
        assert_eq!(has(&life, &friend), 0.0);

        life.humans
            .registry
            .get_human_mut(&friend)
            .unwrap()
            .needs
            .hunger = 0.6;
        life.share_food().unwrap();
        let kg = has(&life, &friend);
        let day_kg =
            life.quiet_day_kgc(&friend).unwrap() / composition(Material::PlantFood).carbon_per_kg;
        assert!((kg - day_kg / 3.0).abs() < 1e-9, "{kg}");
        assert!((has(&life, &giver) + kg - 10.0).abs() < 1e-9);
        // Once is enough until it is eaten.
        life.share_food().unwrap();
        assert_eq!(has(&life, &friend), kg);
    }

    #[test]
    fn people_notice_that_a_friend_is_hungry() {
        let mut life = island();
        let (giver, friend) = one_with_and_one_without(&mut life);
        assert!(life.hungry_friends().is_empty(), "not a friend yet");
        life.humans.spend_time_together(&giver, &friend, 100.0);
        assert_eq!(life.hungry_friends().get(&giver), Some(&0.6));
        // Whoever has nothing to give is not asked to.
        assert!(!life.hungry_friends().contains_key(&friend));
        life.share_food().unwrap();
        assert!(life.hungry_friends().is_empty(), "fed");
    }

    #[test]
    fn nobody_gives_who_does_not_choose_to() {
        let mut life = island();
        let (giver, friend) = one_with_and_one_without(&mut life);
        life.humans.spend_time_together(&giver, &friend, 100.0);
        life.humans
            .registry
            .get_human_mut(&giver)
            .unwrap()
            .economy_action
            .kind = ActionKind::Rest;
        life.share_food().unwrap();
        assert_eq!(life.society.holding(&friend, Material::PlantFood), 0.0);
    }

    #[test]
    fn talking_to_somebody_who_knows_how_teaches() {
        let mut life = island();
        let now_s = life.sim_time_s as f64;
        life.skills
            .practise(&life.learning, "Gem-D", Task::Felling, 50.0, now_s);
        let factor = |life: &IslandLife| {
            life.skills
                .time_factor(&life.learning, "Gem-K", Task::Felling, now_s)
        };
        let before = factor(&life);
        life.teach_each_other("Gem-K", "Gem-D", 240.0);
        assert_eq!(factor(&life), before, "a lesson takes its five minutes");
        let digest = life.state_digest();
        life.teach_each_other("Gem-K", "Gem-D", 60.0);
        assert!(factor(&life) < before);
        assert_ne!(life.state_digest(), digest);
    }
}
