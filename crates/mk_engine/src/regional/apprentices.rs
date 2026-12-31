//! Learning to doctor, nurse and teach from those who do it (R14, D91).
//!
//! There is no university in reach. Whoever would like to do one of these
//! jobs, and has none, learns it beside the person who does it, while both
//! of them choose to work. They want it as much as if it already paid them
//! that wage, which is a choice, and nobody pays them for it. It takes as many hours as the degree does
//! (`fixtures/reference/humans/professions.json`), so years. What they have
//! learnt is theirs for good, and lets them take the post when it is open.
//! If the last who knew a profession dies with nobody taught, it is gone.

use std::collections::{BTreeMap, BTreeSet};

use mk_core::human::HumanStatus;
use serde::{Deserialize, Serialize};

use super::economy::enterprise::Enterprise;
use super::economy::money::Cents;
use super::life::{is_working, IslandLife, IslandLifeError};
use super::society::is_away;
use super::town;
use crate::humans::HumanBeing;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// A job nobody may do without having learnt it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Profession {
    Doctor,
    Nurse,
    Teacher,
}

impl Profession {
    pub const ALL: [Self; 3] = [Self::Doctor, Self::Nurse, Self::Teacher];

    /// The business it is practised at.
    fn business(self) -> &'static str {
        match self {
            Self::Doctor | Self::Nurse => town::HEALTH,
            Self::Teacher => town::SCHOOL,
        }
    }

    /// What the post at `place` of `business` takes, if it is one of these.
    /// The practice's doctor comes first.
    pub fn of_post(business: &str, place: usize, admin: bool) -> Option<Self> {
        match (business, place) {
            _ if admin => None,
            (town::HEALTH, 0) => Some(Self::Doctor),
            (town::HEALTH, _) => Some(Self::Nurse),
            (town::SCHOOL, _) => Some(Self::Teacher),
            _ => None,
        }
    }

    /// Hours of learning it takes.
    pub fn hours(self, library: &ReferenceLibrary) -> Result<f64, String> {
        let point = |key: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .and_then(|i| i.point())
                .ok_or_else(|| format!("humans/{key} is missing"))
        };
        let credits = match self {
            Self::Doctor => point("doctor_credits")?,
            Self::Nurse => point("nurse_credits")?,
            Self::Teacher => point("teacher_credits")?,
        };
        Ok(credits * point("learning_hours_per_credit")?)
    }
}

/// Who is learning what, and what everybody has learnt.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Apprentices {
    /// Who is learning each profession now.
    pub learning: BTreeMap<Profession, String>,
    /// Hours each person has learnt of each.
    pub hours: BTreeMap<String, BTreeMap<Profession, f64>>,
}

impl Apprentices {
    pub fn is_empty(&self) -> bool {
        self.learning.is_empty() && self.hours.is_empty()
    }

    fn learnt_h(&self, id: &str, profession: Profession) -> f64 {
        self.hours
            .get(id)
            .and_then(|h| h.get(&profession))
            .copied()
            .unwrap_or(0.0)
    }
}

/// Those who practise `profession` at `business`, and are not on holiday.
fn practising(business: &Enterprise, profession: Profession) -> impl Iterator<Item = &str> {
    let taken: BTreeSet<usize> = business.vacancies.iter().map(|v| v.place).collect();
    (0..)
        .filter(move |place| !taken.contains(place))
        .zip(&business.staff)
        .filter(move |(place, s)| {
            Profession::of_post(&business.name, *place, s.admin) == Some(profession)
        })
        .filter(|(_, s)| !is_away(s))
        .map(|(_, s)| s.person.as_str())
}

impl IslandLife {
    /// Whether `id` has learnt all of `profession`.
    pub fn has_learnt(&self, id: &str, profession: Profession) -> bool {
        profession
            .hours(self.labour.library())
            .is_ok_and(|needs| self.apprentices.learnt_h(id, profession) + 1e-6 >= needs)
    }

    /// Once a day: whoever has died, found a job or learnt it all stops
    /// learning, and where somebody practises a profession and nobody is
    /// learning it or ready to follow them, the keenest townsperson without
    /// a job who would sooner do it than rest begins.
    pub(super) fn take_up_learning(&mut self) {
        let Some(money) = self.money.as_ref() else {
            return;
        };
        let employed: BTreeSet<&str> = money
            .enterprises
            .iter()
            .flat_map(|e| e.staff.iter().map(|s| s.person.as_str()))
            .collect();
        let mut learning = self.apprentices.learning.clone();
        learning.retain(|profession, id| {
            self.is_alive(id)
                && !employed.contains(id.as_str())
                && !self.has_learnt(id, *profession)
        });
        for profession in Profession::ALL {
            let Some(business) = money.enterprise(profession.business()) else {
                continue;
            };
            let ready = self.apprentices.hours.keys().any(|id| {
                self.has_learnt(id, profession)
                    && self.is_alive(id)
                    && !employed.contains(id.as_str())
            });
            let Some(master) = practising(business, profession).find(|id| self.is_alive(id)) else {
                continue;
            };
            if ready || learning.contains_key(&profession) {
                continue;
            }
            let wage = business.staff.iter().find(|s| s.person == master);
            let Some(wage) = wage.map(|s| s.hourly_cents) else {
                continue;
            };
            let busy: BTreeSet<String> = learning.values().cloned().collect();
            let keenest = self.keenest_to_learn(&business.name, wage, |id| !busy.contains(id));
            if let Some(id) = keenest {
                learning.insert(profession, id);
            }
        }
        self.apprentices.learning = learning;
    }

    /// Everyone who could go and learn now, because somebody who practises
    /// their profession is up and working in the town, and what that pays an
    /// hour.
    pub(super) fn lessons_now(&self) -> Vec<(String, Cents)> {
        let Some(money) = self.money.as_ref() else {
            return Vec::new();
        };
        let mut lessons = Vec::new();
        for (profession, pupil) in &self.apprentices.learning {
            let Some(business) = money.enterprise(profession.business()) else {
                continue;
            };
            let teaching = practising(business, *profession)
                .find(|id| self.is_at_work_now(id, &business.name));
            let wage = business
                .staff
                .iter()
                .find(|s| Some(s.person.as_str()) == teaching);
            if let Some(wage) = wage {
                lessons.push((pupil.clone(), wage.hourly_cents));
            }
        }
        lessons
    }

    /// Whether `id` is up, where `business` has its staff work and has chosen
    /// to work.
    fn is_at_work_now(&self, id: &str, business: &str) -> bool {
        let there = |h: &HumanBeing| {
            self.workplace_of(business)
                .is_some_and(|(r, c)| (h.position.row, h.position.col) == (r as i32, c as i32))
        };
        !self.is_on_an_errand(id)
            && self.humans.registry.get_human(id).is_some_and(|h| {
                matches!(h.profile.status, HumanStatus::Alive)
                    && !h.circadian.asleep
                    && there(h)
                    && is_working(h.economy_action.kind)
            })
    }

    /// Everyone learning a profession who is working, beside somebody who
    /// practises it and is `at_work` too, learns for `dt_s`.
    pub(super) fn learn_beside_them(
        &mut self,
        at_work: &[String],
        dt_s: f64,
    ) -> Result<(), IslandLifeError> {
        let Some(money) = self.money.as_ref() else {
            return Ok(());
        };
        let here = |id: &str| at_work.iter().any(|w| w == id);
        let mut learnt = Vec::new();
        for (profession, id) in &self.apprentices.learning {
            let taught = money
                .enterprise(profession.business())
                .is_some_and(|b| practising(b, *profession).any(here));
            if taught && here(id) && !self.is_on_an_errand(id) {
                let needs = profession
                    .hours(self.labour.library())
                    .map_err(IslandLifeError::Audit)?;
                learnt.push((id.clone(), *profession, needs));
            }
        }
        for (id, profession, needs) in learnt {
            let of = self.apprentices.hours.entry(id).or_default();
            let hours = of.entry(profession).or_insert(0.0);
            *hours = (*hours + dt_s / 3_600.0).min(needs);
        }
        Ok(())
    }
}
