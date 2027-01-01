//! Who lives with whom, once the founding households begin to change (R14,
//! D93).
//!
//! Two people from different homes in the town who have become partners set up
//! home together: in one of their homes, if there is room, or else in an empty
//! one they can pay for. A grown child on a wage whose family home is full
//! takes an empty one of their own. Somebody who moved in with a partner and
//! is no longer wanted there goes back to where they came from. Children go
//! with their mother, or with their father if she does not live with them.
//!
//! Whoever takes a job on the founders' estate moves into a cottage there with
//! their household, once one stands empty: it goes with the job, free of rent.
//!
//! Once a day each such change that suits everybody it needs is made.
//! Nobody is told to: it takes both partners, of their own mind, who know each
//! other well and hold little against each other.

use std::collections::BTreeSet;

use mk_core::human::HumanStatus;

use super::economy::market::Meters;
use super::embodiment::{CognitionProvider, MINIMUM_ADULT_CONSENT_AGE_YEARS};
use super::housing::TownHome;
use super::life::{mother_of, IslandLife, IslandLifeError};
use super::town;
use crate::humans::bonds::Closeness;
use crate::humans::feelings;

/// How many sleep in a bedroom before a home is full, as the founding homes
/// were built for (`town::bedrooms_for`).
const SLEEP_IN_A_BEDROOM: usize = 2;

fn room_for(home: &TownHome) -> usize {
    usize::from(home.bedrooms) * SLEEP_IN_A_BEDROOM
}

impl IslandLife {
    /// Everyone who changes home today does so.
    pub(super) fn move_house(&mut self) -> Result<(), IslandLifeError> {
        if self.housing.is_none() || self.money.is_none() {
            return Ok(());
        }
        self.leave_a_home_they_are_not_wanted_in();
        self.estate_staff_move_in()?;
        self.partners_set_up_home()?;
        self.grown_children_leave_home()
    }

    fn is_grown(&self, id: &str) -> bool {
        self.humans.registry.get_human(id).is_some_and(|h| {
            matches!(h.profile.status, HumanStatus::Alive)
                && h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS
        })
    }

    pub(super) fn partner_of(&self, id: &str) -> Option<String> {
        self.humans.registry.get_human(id)?.pair_bond.clone()
    }

    fn parents_of(&self, id: &str) -> Option<(String, String)> {
        self.humans.registry.get_human(id)?.parent_agent_ids()
    }

    /// Who lives in the home let to `household`.
    fn at_home_in(&self, household: &str) -> Vec<String> {
        self.town_households().remove(household).unwrap_or_default()
    }

    /// `id`, and the children who go where they go: those they live with and
    /// are the mother of, or the father of if she lives elsewhere.
    fn with_their_children(&self, id: &str) -> BTreeSet<String> {
        let home = self.town_household(id).unwrap_or_default();
        let lives_with = self.at_home_in(&home);
        let children = lives_with.iter().filter(|child| {
            !self.is_grown(child)
                && self.parents_of(child).is_some_and(|(father, mother)| {
                    mother == id || (father == id && !lives_with.contains(&mother))
                })
        });
        children.cloned().chain([id.to_string()]).collect()
    }

    /// Whether `movers` can leave the home let to `household`: they leave no
    /// child there without a grown-up.
    fn may_leave(&self, household: &str, movers: &BTreeSet<String>) -> bool {
        let left = self.at_home_in(household);
        let left: Vec<&String> = left.iter().filter(|id| !movers.contains(*id)).collect();
        left.is_empty() || left.iter().any(|id| self.is_grown(id))
    }

    /// `movers` now live in the home let to `household`.
    fn settle_in(&mut self, movers: &BTreeSet<String>, household: &str) {
        // Whoever was born here lives where their mother does until they
        // leave. A grown one she moves away from stays where they are.
        let before = self.town_households();
        let stay: Vec<(String, String)> = before
            .iter()
            .flat_map(|(home, members)| members.iter().map(move |id| (id, home)))
            .filter(|(id, _)| !movers.contains(*id))
            .filter(|(id, _)| {
                let mother = self.humans.registry.get_human(id).and_then(mother_of);
                mother.is_some_and(|m| movers.contains(&m))
            })
            .map(|(id, home)| (id.clone(), home.clone()))
            .collect();
        let Some(housing) = self.housing.as_mut() else {
            return;
        };
        housing.moved.extend(stay);
        for id in movers {
            housing.moved.insert(id.clone(), household.to_string());
        }
    }

    /// Whoever moved in with somebody who no longer wants them goes back to
    /// where they came from, with their children: nobody grown there is
    /// their partner, parent or child, or enough of a friend to have them.
    fn leave_a_home_they_are_not_wanted_in(&mut self) {
        let Some(housing) = self.housing.as_ref() else {
            return;
        };
        let moved: Vec<(String, String)> = housing
            .moved
            .iter()
            .filter(|(id, _)| self.is_grown(id))
            .map(|(id, home)| (id.clone(), home.clone()))
            .collect();
        for (id, home) in moved {
            let tenant = self
                .housing
                .iter()
                .flat_map(|h| &h.homes)
                .find(|h| h.household == home)
                .map(|h| (h.tenancy.tenant.clone(), h.owner.clone()));
            let theirs = tenant
                .is_some_and(|(tenant, owner)| tenant == id || owner.as_deref() == Some(&*id));
            let others: Vec<String> = self
                .at_home_in(&home)
                .into_iter()
                .filter(|other| *other != id && self.is_grown(other))
                .collect();
            let is_parent = |parent: &str, child: &str| {
                self.parents_of(child)
                    .is_some_and(|(father, mother)| parent == father || parent == mother)
            };
            let wanted = others.iter().any(|other| {
                self.partner_of(other).as_deref() == Some(&*id)
                    || is_parent(other, &id)
                    || is_parent(&id, other)
                    || self.would_help(other, &id, Closeness::Friend)
            });
            if theirs || others.is_empty() || wanted {
                continue;
            }
            let leaving = self.with_their_children(&id);
            if !self.may_leave(&home, &leaving) {
                continue;
            }
            let Some(housing) = self.housing.as_mut() else {
                return;
            };
            for id in &leaving {
                housing.moved.remove(id);
            }
            // Their children go where they do now, wherever they were born.
            let mut children = leaving;
            children.remove(&id);
            if let (Some(back), false) = (self.town_household(&id), children.is_empty()) {
                self.settle_in(&children, &back);
            }
        }
    }

    /// Partners who live apart in the town move in together.
    fn partners_set_up_home(&mut self) -> Result<(), IslandLifeError> {
        let couples: Vec<(String, String)> = self
            .townsfolk
            .iter()
            .filter_map(|a| Some((a.clone(), self.partner_of(a)?)))
            .filter(|(a, b)| a < b)
            .collect();
        for (a, b) in couples {
            let (Some(of_a), Some(of_b)) = (self.town_household(&a), self.town_household(&b))
            else {
                continue;
            };
            let suits_both = of_a != of_b
                && self.partner_of(&b).as_ref() == Some(&a)
                && self.is_grown(&a)
                && self.is_grown(&b)
                && self.would_help(&a, &b, Closeness::CloseFriend)
                && self.would_help(&b, &a, Closeness::CloseFriend);
            if !suits_both {
                continue;
            }
            let (with_a, with_b) = (self.with_their_children(&a), self.with_their_children(&b));
            let homes = self.housing.iter().flat_map(|h| &h.homes);
            // One's home, if the other and their children fit: rather one
            // that is owned, then the one with more room to spare.
            let joins = homes
                .filter(|h| !h.tenancy.evicted)
                .filter_map(|h| {
                    let (movers, from) = if h.household == of_a {
                        (&with_b, &of_b)
                    } else if h.household == of_b {
                        (&with_a, &of_a)
                    } else {
                        return None;
                    };
                    let people = self.at_home_in(&h.household).len() + movers.len();
                    let spare = room_for(h).checked_sub(people)?;
                    self.may_leave(from, movers).then(|| {
                        let rank = (h.owner.is_some(), spare);
                        (rank, h.household.clone(), movers.clone())
                    })
                })
                .max_by(|x, y| x.0.cmp(&y.0).then_with(|| y.1.cmp(&x.1)));
            let settled = if let Some((_, home, movers)) = joins {
                self.settle_in(&movers, &home);
                true
            } else {
                let everyone: BTreeSet<String> = with_a.union(&with_b).cloned().collect();
                self.may_leave(&of_a, &with_a)
                    && self.may_leave(&of_b, &with_b)
                    && self.rent_an_empty_home(&a, &everyone)?
            };
            if settled {
                self.moves(&a, feelings::SET_UP_HOME);
                self.moves(&b, feelings::SET_UP_HOME);
            }
        }
        Ok(())
    }

    /// Who of the estate's staff lives off it, with everybody who would come
    /// with them: their partner, if they live together, and the children.
    /// Whoever bought a home of their own stays in it.
    fn estate_staff_without_a_cottage(&self) -> Vec<(String, BTreeSet<String>)> {
        let staff = self
            .money
            .iter()
            .flat_map(|m| &m.enterprises)
            .filter(|e| town::is_on_the_estate(&e.name))
            .flat_map(|e| &e.staff)
            .map(|s| &s.person)
            .filter(|id| self.townsfolk.contains(*id) && self.is_grown(id))
            .filter(|id| matches!(self.cognition_provider(id), CognitionProvider::Native));
        staff
            .filter_map(|id| {
                let household = self.town_household(id)?;
                let home = self
                    .housing
                    .iter()
                    .flat_map(|h| &h.homes)
                    .find(|h| h.household == household)?;
                if home.on_estate || home.owner.is_some() {
                    return None;
                }
                let mut movers = self.with_their_children(id);
                if let Some(partner) = self
                    .partner_of(id)
                    .filter(|p| self.town_household(p).as_ref() == Some(&household))
                {
                    movers.extend(self.with_their_children(&partner));
                }
                self.may_leave(&household, &movers)
                    .then(|| (id.clone(), movers))
            })
            .collect()
    }

    /// The smallest cottage on the estate with room for `people` that nobody
    /// lives in.
    fn empty_cottage(&self, people: usize) -> Option<String> {
        self.nobody_lives_in(people, true)
    }

    /// Whether somebody who works on the estate has no cottage to move into.
    pub(super) fn a_cottage_is_wanted(&self) -> bool {
        self.estate_staff_without_a_cottage()
            .iter()
            .any(|(_, movers)| self.empty_cottage(movers.len()).is_none())
    }

    fn estate_staff_move_in(&mut self) -> Result<(), IslandLifeError> {
        for (id, movers) in self.estate_staff_without_a_cottage() {
            let Some(cottage) = self.empty_cottage(movers.len()) else {
                continue;
            };
            let (Some(housing), Some(tariffs)) = (self.housing.as_mut(), self.tariffs.as_ref())
            else {
                continue;
            };
            let Some(home) = housing.homes.iter_mut().find(|h| h.household == cottage) else {
                continue;
            };
            home.let_afresh(&id);
            Meters::read(&mut home.meters, tariffs);
            self.settle_in(&movers, &cottage);
            self.moves(&id, feelings::SET_UP_HOME);
        }
        Ok(())
    }

    /// A grown child on a wage, with nobody of their own yet, leaves a family
    /// home with no room to spare for an empty one.
    fn grown_children_leave_home(&mut self) -> Result<(), IslandLifeError> {
        if self.empty_home(1).is_none() {
            return Ok(());
        }
        for id in self.townsfolk.clone() {
            let Some(home) = self.town_household(&id) else {
                continue;
            };
            let family = self.at_home_in(&home);
            let full = self
                .housing
                .iter()
                .flat_map(|h| &h.homes)
                .find(|h| h.household == home)
                .is_some_and(|h| family.len() > room_for(h));
            let with_a_parent = self
                .parents_of(&id)
                .is_some_and(|(f, m)| family.contains(&f) || family.contains(&m));
            let own_mind = matches!(self.cognition_provider(&id), CognitionProvider::Native);
            if !full
                || !with_a_parent
                || !own_mind
                || !self.is_grown(&id)
                || self.partner_of(&id).is_some()
            {
                continue;
            }
            let movers = self.with_their_children(&id);
            if self.may_leave(&home, &movers) && self.rent_an_empty_home(&id, &movers)? {
                self.moves(&id, feelings::SET_UP_HOME);
            }
        }
        Ok(())
    }

    /// The smallest home in the town with room for `people` that nobody lives
    /// in and nobody bought, by the household it was last let to.
    pub(super) fn empty_home(&self, people: usize) -> Option<String> {
        self.nobody_lives_in(people, false)
    }

    fn nobody_lives_in(&self, people: usize, on_estate: bool) -> Option<String> {
        let lived_in = self.town_households();
        let housing = self.housing.as_ref()?;
        housing
            .homes
            .iter()
            .filter(|h| h.owner.is_none() && !lived_in.contains_key(&h.household))
            .filter(|h| h.on_estate == on_estate && room_for(h) >= people)
            .min_by_key(|h| h.bedrooms)
            .map(|h| h.household.clone())
    }

    /// Whether more people live in some home of the town than it has beds for.
    pub(super) fn a_home_is_too_full(&self) -> bool {
        self.housing.iter().flat_map(|h| &h.homes).any(|h| {
            !h.on_estate && !h.tenancy.evicted && self.at_home_in(&h.household).len() > room_for(h)
        })
    }

    /// `tenant` rents an empty home for `movers`, if there is one, what they
    /// were paid last month covers its rent and their food, and none of them
    /// was put out of a home over rent they still owe.
    fn rent_an_empty_home(
        &mut self,
        tenant: &str,
        movers: &BTreeSet<String>,
    ) -> Result<bool, IslandLifeError> {
        let Some(empty) = self.empty_home(movers.len()) else {
            return Ok(false);
        };
        let owes = movers
            .iter()
            .filter_map(|id| self.town_household(id))
            .any(|home| {
                self.housing
                    .iter()
                    .flat_map(|h| &h.homes)
                    .any(|h| h.household == home && h.tenancy.evicted)
            });
        if owes {
            return Ok(false);
        }
        let month_s = self.money.as_ref().map_or(0, |m| m.month_s);
        let people: Vec<String> = movers.iter().cloned().collect();
        let earned = self.paid_since(&people, self.sim_time_s.saturating_sub(month_s));
        let rent = self.housing_models()?.rent_cents_per_month(month_s, earned);
        if earned <= 0 || earned < rent + self.month_of_food_cents(&people, month_s)? {
            return Ok(false);
        }
        let (Some(housing), Some(tariffs)) = (self.housing.as_mut(), self.tariffs.as_ref()) else {
            return Ok(false);
        };
        let Some(home) = housing.homes.iter_mut().find(|h| h.household == empty) else {
            return Ok(false);
        };
        // What the last people there owed is not theirs to pay.
        home.let_afresh(tenant);
        Meters::read(&mut home.meters, tariffs);
        self.settle_in(movers, &empty);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::economy::enterprise::Payslip;
    use super::super::illness::tests::{canon, island};
    use super::*;

    /// The grown-ups of each founding household, with its label.
    fn couples(life: &IslandLife) -> Vec<(String, Vec<String>)> {
        life.town_households()
            .into_iter()
            .map(|(home, members)| {
                let grown = members.into_iter().filter(|id| life.is_grown(id));
                (home, grown.collect::<Vec<_>>())
            })
            .filter(|(home, grown)| {
                let homes = &life.housing.as_ref().unwrap().homes;
                let in_town = homes.iter().any(|h| h.household == *home && !h.on_estate);
                grown.len() == 2 && in_town
            })
            .collect()
    }

    fn bedrooms(life: &mut IslandLife, household: &str, bedrooms: u8) {
        let homes = &mut life.housing.as_mut().unwrap().homes;
        let home = homes.iter_mut().find(|h| h.household == household);
        home.unwrap().bedrooms = bedrooms;
    }

    /// `a` and `b` left the partners they came with for each other.
    fn fall_in_love(life: &mut IslandLife, a: &str, b: &str) {
        for old in [a, b] {
            if let Some(partner) = life.partner_of(old) {
                let partner = life.humans.registry.get_human_mut(&partner).unwrap();
                partner.pair_bond = None;
            }
        }
        life.humans.make_partners(a, b);
        life.humans.spend_time_together(a, b, 300.0);
    }

    fn pay(life: &mut IslandLife, person: &str, cents: i64) {
        let now = life.sim_time_s;
        let money = life.money.as_mut().unwrap();
        let slip = Payslip {
            person: person.to_string(),
            enterprise: money.enterprises[0].name.clone(),
            period_end_s: now + 1,
            hours_worked: 1.0,
            leave_hours_taken: 0.0,
            hourly_cents: cents,
            gross: cents,
            kiwisaver_employer: 0,
            paid: cents,
            kiwisaver_paid: 0,
            owed: 0,
            leave_balance_hours: 0.0,
            processed_by: None,
        };
        money.enterprises[0].payslips.push(slip);
    }

    fn live_together(life: &IslandLife, a: &str, b: &str) -> bool {
        life.town_household(a) == life.town_household(b)
    }

    #[test]
    fn partners_move_in_together_with_the_children_and_part_again() {
        let mut life = island();
        let homes = couples(&life);
        let ((of_a, first), (of_b, second)) = (homes[0].clone(), homes[1].clone());
        let (a, b) = (first[0].clone(), second[0].clone());
        fall_in_love(&mut life, &a, &b);
        // Neither home has room, and there is no empty one.
        for home in life.housing.as_mut().unwrap().homes.iter_mut() {
            home.bedrooms = 0;
        }
        life.move_house().unwrap();
        assert!(!live_together(&life, &a, &b), "there is no room anywhere");

        bedrooms(&mut life, &of_a, 9);
        let children = life.with_their_children(&b);
        let untouched = life.state_digest();
        life.move_house().unwrap();
        assert_eq!(life.town_household(&b).as_ref(), Some(&of_a));
        for child in &children {
            assert_eq!(life.town_household(child).as_ref(), Some(&of_a));
        }
        let stays = life.town_household(&second[1]);
        assert_eq!(stays.as_ref(), Some(&of_b), "the one they left stays");
        assert_ne!(life.state_digest(), untouched);
        let json = serde_json::to_string(&life.snapshot()).unwrap();
        let again = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!(life.state_digest(), again.state_digest());
        assert!(live_together(&again, &a, &b));

        // It ends badly, and nobody else there wants them.
        for (one, other) in [(&a, &b), (&b, &a)] {
            let human = life.humans.registry.get_human_mut(one).unwrap();
            human.pair_bond = None;
            human.wronged_by(other, 0.9);
        }
        life.move_house().unwrap();
        for id in &children {
            assert_eq!(life.town_household(id).as_ref(), Some(&of_b), "back home");
        }
    }

    #[test]
    fn a_couple_without_room_rents_an_empty_home_when_their_pay_covers_it() {
        let mut life = island();
        let homes = couples(&life);
        let (a, b) = (homes[0].1[0].clone(), homes[1].1[0].clone());
        fall_in_love(&mut life, &a, &b);
        let empty = homes[2].0.clone();
        // Everybody who lived there has died, owing rent.
        for id in life.at_home_in(&empty) {
            let human = life.humans.registry.get_human_mut(&id).unwrap();
            human.profile.status = HumanStatus::Dead;
        }
        for home in life.housing.as_mut().unwrap().homes.iter_mut() {
            home.bedrooms = if home.household == empty { 9 } else { 0 };
            home.tenancy.rent_billing.owed = 10_000;
        }
        life.move_house().unwrap();
        assert!(!live_together(&life, &a, &b), "they have no pay");
        pay(&mut life, &a, 1_000_000);
        life.move_house().unwrap();
        for id in [&a, &b] {
            assert_eq!(life.town_household(id).as_ref(), Some(&empty));
        }
        let housing = life.housing.as_ref().unwrap();
        let home = housing.homes.iter().find(|h| h.household == empty).unwrap();
        assert!([&a, &b].contains(&&home.tenancy.tenant));
        assert_eq!(
            home.tenancy.rent_billing.owed, 0,
            "others' debts are not theirs"
        );
        // They are at home there, and billed for it.
        assert!(life.housed_in_town().contains_key(&a));
    }

    /// Farm staff live on the estate (owner, 2026-12-31): one taken on after
    /// the founding gets a cottage there, once the forester has built it.
    #[test]
    fn a_grower_taken_on_later_moves_into_a_cottage_on_the_estate() {
        let mut life = island();
        assert!(!life.a_cottage_is_wanted(), "the first staff have theirs");
        let (home, grown) = couples(&life).remove(0);
        let family = life.at_home_in(&home);
        let pay = crate::regional::economy::enterprise::PayReference::from_reference(
            life.labour.library(),
        )
        .unwrap();
        for enterprise in &mut life.money.as_mut().unwrap().enterprises {
            enterprise.staff.retain(|s| !grown.contains(&s.person));
        }
        life.money
            .as_mut()
            .unwrap()
            .register_enterprise(town::ESTATE_FARM)
            .hire(&pay, &grown[0], 2_500)
            .unwrap();
        assert!(life.a_cottage_is_wanted());
        life.move_house().unwrap();
        assert_eq!(life.town_household(&grown[0]), Some(home), "none is free");

        let forester = {
            let money = life.money.as_ref().unwrap();
            money.enterprise(town::FORESTRY).unwrap().staff[0]
                .person
                .clone()
        };
        let mut hours = 0.0;
        while life.a_cottage_is_wanted() && hours < 20_000.0 {
            hours += life.forestry_work(&forester, 4.0).unwrap();
        }
        assert!(hours > 1_000.0, "{hours} h is not instant");
        assert!(!life.a_cottage_is_wanted(), "it is built");
        life.move_house().unwrap();
        for id in &family {
            assert_eq!(life.home_cell(id), life.farm_cell(), "{id}");
        }
        let cottage = life.town_household(&grown[0]).unwrap();
        let homes = &life.housing.as_ref().unwrap().homes;
        let cottage = homes.iter().find(|h| h.household == cottage).unwrap();
        assert_eq!(
            cottage.tenancy.rent_cents_per_month, 0,
            "it goes with the job"
        );
    }

    #[test]
    fn a_grown_child_on_a_wage_leaves_a_full_home() {
        let mut life = island();
        let child = life
            .town_households()
            .into_values()
            .flatten()
            .find(|id| !life.is_grown(id) && life.parents_of(id).is_some())
            .expect("a town has children");
        let home = life.town_household(&child).unwrap();
        let empty = couples(&life)
            .into_iter()
            .map(|(household, _)| household)
            .find(|household| *household != home)
            .unwrap();
        for id in life.at_home_in(&empty) {
            let human = life.humans.registry.get_human_mut(&id).unwrap();
            human.profile.status = HumanStatus::Dead;
        }
        bedrooms(&mut life, &home, 0);
        bedrooms(&mut life, &empty, 1);
        pay(&mut life, &child, 1_000_000);
        life.move_house().unwrap();
        assert_eq!(life.town_household(&child), Some(home), "a child stays");
        let human = life.humans.registry.get_human_mut(&child).unwrap();
        human.development.age_years = 20.0;
        life.move_house().unwrap();
        assert_eq!(life.town_household(&child), Some(empty));
    }
}
