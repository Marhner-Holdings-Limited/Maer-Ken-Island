//! Training for the jobs that need it: teacher, nurse and doctor (owner,
//! 2026-12-28).
//!
//! Study is by distance, and full time: shifts like a job's
//! (`economy::attendance`), of which people miss some as they do at work, up
//! to a year's 1,200 hours in each year. Whoever misses many takes longer.
//! How long each takes is `industry/trades.json`. A doctor's years after
//! medical school, spent working under others, count here as study too.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::economy::attendance::{Attendance, YEAR_S};

/// A year of full-time study: 120 credits of ten hours (NZQA).
pub const STUDY_YEAR_H: f64 = 1_200.0;

/// How strongly the job at the end of it draws a student to their books, 0
/// to 1, as a wage draws a worker to work. A choice.
pub const PULL_OF_THE_JOB: f64 = 0.5;

/// How many more than are needed now should be trained or in training for
/// each trade, so that one can go without leaving nobody. A choice.
pub const SPARE: usize = 1;

/// A trade nobody may work at untrained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Trade {
    Teacher,
    Nurse,
    Doctor,
}

impl Trade {
    /// The trade a job in the town (`town::Opening::role`) needs, if any.
    pub fn for_role(role: &str) -> Option<Self> {
        match role {
            "teacher" => Some(Self::Teacher),
            "practice nurse" => Some(Self::Nurse),
            "general practitioner" => Some(Self::Doctor),
            _ => None,
        }
    }

    /// Years of full-time training from nothing.
    pub fn years(self) -> f64 {
        match self {
            Self::Teacher | Self::Nurse => 3.0,
            Self::Doctor => 11.0,
        }
    }
}

/// Somebody's studies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Study {
    pub trade: Trade,
    pub started_s: u64,
    pub hours: f64,
    /// The year of it they are in, and the hours done in that year.
    pub year: u64,
    pub year_hours: f64,
    pub attendance: Attendance,
}

impl Study {
    pub fn new(trade: Trade, now_s: u64) -> Self {
        Self {
            trade,
            started_s: now_s,
            hours: 0.0,
            year: 0,
            year_hours: 0.0,
            attendance: Attendance::default(),
        }
    }

    /// Begin a new year if one has come. False while this one's work is done.
    pub fn in_term(&mut self, now_s: u64) -> bool {
        let year = (now_s - self.started_s) / YEAR_S;
        if year != self.year {
            self.year = year;
            self.year_hours = 0.0;
        }
        self.year_hours < STUDY_YEAR_H
    }

    pub fn study(&mut self, hours: f64) {
        self.hours += hours;
        self.year_hours += hours;
        if let Some(shift) = self.attendance.shift.as_mut() {
            shift.worked_s += hours * 3_600.0;
        }
    }

    pub fn is_finished(&self) -> bool {
        self.hours >= self.trade.years() * STUDY_YEAR_H
    }
}

/// Who is trained for what, and who is studying.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Training {
    pub trained: BTreeMap<String, BTreeSet<Trade>>,
    pub studying: BTreeMap<String, Study>,
}

impl Training {
    pub fn is_trained(&self, id: &str, trade: Trade) -> bool {
        self.trained.get(id).is_some_and(|t| t.contains(&trade))
    }

    pub fn qualify(&mut self, id: &str, trade: Trade) {
        self.trained
            .entry(id.to_string())
            .or_default()
            .insert(trade);
    }

    /// Whoever has done all their hours is trained.
    pub fn finish(&mut self) {
        let done: Vec<String> = self
            .studying
            .iter()
            .filter(|(_, s)| s.is_finished())
            .map(|(id, _)| id.clone())
            .collect();
        for id in done {
            let study = self.studying.remove(&id).expect("just seen");
            self.qualify(&id, study.trade);
        }
    }

    pub fn forget(&mut self, id: &str) {
        self.trained.remove(id);
        self.studying.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};

    #[test]
    fn the_figures_are_the_reference_packs() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let point = |key: &str| {
            library
                .item(ReferenceDomain::Industry, key)
                .and_then(|i| i.point())
                .unwrap()
        };
        assert_eq!(STUDY_YEAR_H, point("study_hours_per_year"));
        assert_eq!(Trade::Teacher.years(), point("years_to_train_teacher"));
        assert_eq!(Trade::Nurse.years(), point("years_to_train_nurse"));
        assert_eq!(Trade::Doctor.years(), point("years_to_train_doctor"));
    }

    /// Eight hours a day, five days in seven, whenever there is study to do.
    fn years_to_finish(trade: Trade) -> f64 {
        let mut training = Training::default();
        training
            .studying
            .insert("Ana".into(), Study::new(trade, 1_000));
        for day in 0.. {
            let now_s = 1_000 + day * 86_400;
            let Some(study) = training.studying.get_mut("Ana") else {
                assert!(training.is_trained("Ana", trade));
                return day as f64 * 86_400.0 / YEAR_S as f64;
            };
            if study.in_term(now_s) && day % 7 < 5 {
                study.study(8.0);
            }
            training.finish();
        }
        unreachable!()
    }

    #[test]
    fn training_takes_the_years_it_takes_however_hard_they_work() {
        // The last year's work is done before its holidays.
        for trade in [Trade::Teacher, Trade::Nurse, Trade::Doctor] {
            let took = years_to_finish(trade);
            assert!(
                (trade.years() - 1.0..=trade.years()).contains(&took),
                "{trade:?} took {took} years"
            );
        }
    }
}
