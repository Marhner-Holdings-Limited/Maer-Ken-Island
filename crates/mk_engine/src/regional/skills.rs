//! Learning by doing (realism R11): no one is born able to do a task. Each
//! person's skill at a task is the experience they have built up doing it,
//! counted in the task's own units (trees felled, cubic metres split, days
//! panned). A beginner takes longer than the packs' time for the task, a
//! practised hand takes the packs' time, and experience fades with time
//! away from the task.
//!
//! - A beginner works at `novice_performance_fraction_of_mean` (Purfürst
//!   2010: 50-60% of the mean operator), so the first unit takes the packs'
//!   time over that fraction.
//! - Each unit after follows Crawford's unit learning curve
//!   T_n = T_1 n^b, with b = `learning_index_novice_manual_felling`
//!   (Silayo et al. 2014: -0.281 for crews new to the crosscut saw).
//! - Time never falls below the packs' time, which is a practised worker's.
//! - Away from the task, a share of the experience is lost per three months
//!   (Silayo et al. 2014: 19% for start-up crews, 9.4% for experienced
//!   ones), compounding.
//!
//! - Somebody practised at a task shows a beginner how while they talk
//!   ([`Skills::show`]). After a lesson of `lesson_minutes` the beginner is as
//!   much faster than one left alone as Morgan et al. (2015) measured, and
//!   practice takes them the rest of the way.
//!
//! The numbers for practice come from one manual task, crosscut felling; applying them
//! to splitting, panning, foraging, building and cooking is a stand-in (DEVIATIONS D64). Skill only sets
//! how long a task takes: what a person does is their own choice.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// Seconds in a mean month (365.2425 / 12 days).
const MONTH_S: f64 = 365.2425 / 12.0 * 86_400.0;

/// A task a person gets better at by doing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Task {
    /// Felling a tree (one unit per tree).
    Felling,
    /// Splitting firewood (one unit per solid cubic metre).
    Splitting,
    /// Panning a placer (one unit per working day at the pan).
    Panning,
    /// Gathering food (one unit per meal gathered, a third of a day's food;
    /// one per catch of fish).
    Foraging,
    /// Building (one unit per building finished).
    Building,
    /// Breaking out stone (one unit per eight-hour day's rubble).
    Quarrying,
    /// Cooking (one unit per meal, for however many).
    Cooking,
}

/// One person's experience at one task.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Skill {
    /// Units of the task done, less what has been forgotten.
    pub units: f64,
    /// When the task was last practised (simulation seconds).
    pub last_practised_s: f64,
    /// Seconds of the lesson they are having that they have had.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub shown_s: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// The learning and forgetting rates, from `fixtures/reference/humans/
/// learning.json`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LearningRates {
    /// A beginner's performance as a share of a practised worker's.
    pub novice_fraction: f64,
    /// The learning index b of T_n = T_1 n^b.
    pub learning_index: f64,
    /// Share of experience lost per break, while still slower than the
    /// packs' time (start-up) and once at it (experienced).
    pub forgotten_start_up: f64,
    pub forgotten_experienced: f64,
    /// The break those shares are measured over (seconds).
    pub break_s: f64,
    /// How many times as fast a beginner is for having been taught.
    pub taught_speed_up: f64,
    pub lesson_s: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SkillsError {
    MissingReference(String),
    Invalid(String),
}

impl std::fmt::Display for SkillsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingReference(k) => write!(f, "learning pack lacks {k}"),
            Self::Invalid(m) => write!(f, "learning pack: {m}"),
        }
    }
}

impl std::error::Error for SkillsError {}

impl LearningRates {
    pub fn from_library(library: &ReferenceLibrary) -> Result<Self, SkillsError> {
        let missing = |k: &str| SkillsError::MissingReference(k.to_string());
        let h = ReferenceDomain::Humans;
        let novice_fraction = library
            .item(h, "novice_performance_fraction_of_mean")
            .and_then(|i| i.central())
            .ok_or_else(|| missing("novice_performance_fraction_of_mean"))?;
        let learning_index = library
            .item(h, "learning_index_novice_manual_felling")
            .and_then(|i| i.point())
            .ok_or_else(|| missing("learning_index_novice_manual_felling"))?;
        let table = library
            .item(h, "experience_forgotten_per_break")
            .and_then(|i| i.table())
            .ok_or_else(|| missing("experience_forgotten_per_break"))?;
        let get = |row: &str, col: &str| {
            table
                .get(row, col)
                .ok_or_else(|| missing(&format!("experience_forgotten_per_break/{row}/{col}")))
        };
        let forgotten_start_up = get("start_up", "forgetting_factor")?;
        let forgotten_experienced = get("experienced", "forgetting_factor")?;
        let months = get("start_up", "break_months")?;
        if get("experienced", "break_months")? != months {
            return Err(SkillsError::Invalid(
                "the two crews' breaks differ in length".to_string(),
            ));
        }
        let taught = library
            .item(h, "beginner_rate_by_teaching")
            .and_then(|i| i.table())
            .ok_or_else(|| missing("beginner_rate_by_teaching"))?;
        let rate = |row: &str| {
            taught
                .get(row, "rate")
                .ok_or_else(|| missing(&format!("beginner_rate_by_teaching/{row}")))
        };
        let lesson_minutes = library
            .item(h, "lesson_minutes")
            .and_then(|i| i.point())
            .ok_or_else(|| missing("lesson_minutes"))?;
        let rates = Self {
            taught_speed_up: rate("taught_by_talking")? / rate("alone")?,
            lesson_s: lesson_minutes * 60.0,
            novice_fraction,
            learning_index,
            forgotten_start_up,
            forgotten_experienced,
            break_s: months * MONTH_S,
        };
        let fraction = |v: f64| v > 0.0 && v < 1.0;
        if !(fraction(rates.novice_fraction)
            && rates.learning_index < 0.0
            && fraction(rates.forgotten_start_up)
            && fraction(rates.forgotten_experienced)
            && rates.break_s > 0.0
            && rates.taught_speed_up > 1.0
            && rates.lesson_s > 0.0)
        {
            return Err(SkillsError::Invalid(format!("{rates:?}")));
        }
        Ok(rates)
    }

    /// The experience after which a person works at the packs' time:
    /// T_1 n^b = T_pack with T_1 = T_pack / novice_fraction.
    pub fn practised_units(&self) -> f64 {
        self.novice_fraction.powf(1.0 / self.learning_index)
    }

    /// The experience a lesson is worth: what makes a beginner
    /// `taught_speed_up` times as fast.
    pub fn taught_units(&self) -> f64 {
        self.taught_speed_up.powf(-1.0 / self.learning_index) - 1.0
    }
}

impl Skill {
    /// How many times the packs' time the next unit takes: the unit
    /// learning curve at the unit about to be done, never below one.
    pub fn time_factor(&self, rates: &LearningRates) -> f64 {
        ((self.units + 1.0).powf(rates.learning_index) / rates.novice_fraction).max(1.0)
    }

    /// Experience left after the time since the task was last practised.
    pub fn units_at(&self, rates: &LearningRates, now_s: f64) -> f64 {
        let away_s = (now_s - self.last_practised_s).max(0.0);
        if away_s == 0.0 || self.units == 0.0 {
            return self.units;
        }
        let lost = if self.time_factor(rates) > 1.0 {
            rates.forgotten_start_up
        } else {
            rates.forgotten_experienced
        };
        self.units * (1.0 - lost).powf(away_s / rates.break_s)
    }
}

/// Every person's skills, keyed by agent id: every human on the island,
/// not only the founders.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Skills(pub BTreeMap<String, BTreeMap<Task, Skill>>);

impl Skills {
    /// How many times the packs' time `who`'s next unit of `task` takes at
    /// `now_s`, forgetting included.
    pub fn time_factor(&self, rates: &LearningRates, who: &str, task: Task, now_s: f64) -> f64 {
        let skill = self
            .0
            .get(who)
            .and_then(|s| s.get(&task))
            .copied()
            .unwrap_or_default();
        Skill {
            units: skill.units_at(rates, now_s),
            last_practised_s: now_s,
            shown_s: 0.0,
        }
        .time_factor(rates)
    }

    /// Whether `who` does `task` as well at `now_s` as somebody practised.
    pub fn is_practised(&self, rates: &LearningRates, who: &str, task: Task, now_s: f64) -> bool {
        self.time_factor(rates, who, task, now_s) <= 1.0
    }

    /// Books `units` of `task` done by `who` at `now_s`, after first taking
    /// off what was forgotten since the last practice.
    pub fn practise(
        &mut self,
        rates: &LearningRates,
        who: &str,
        task: Task,
        units: f64,
        now_s: f64,
    ) {
        let skill = self
            .0
            .entry(who.to_string())
            .or_default()
            .entry(task)
            .or_default();
        skill.units = skill.units_at(rates, now_s) + units.max(0.0);
        skill.last_practised_s = now_s;
    }

    /// `teacher` spends `dt_s` showing `learner` how to do something. They
    /// choose what the learner has most to gain from, among the tasks the
    /// teacher does at a practised hand's pace. A lesson brings nobody past
    /// what it is worth, or past their teacher. Returns the task, if there
    /// was one worth showing.
    pub fn show(
        &mut self,
        rates: &LearningRates,
        teacher: &str,
        learner: &str,
        now_s: f64,
        dt_s: f64,
    ) -> Option<Task> {
        let has = |who: &str, task: &Task| {
            let skill = self.0.get(who).and_then(|s| s.get(task));
            skill.map_or(0.0, |s| s.units_at(rates, now_s))
        };
        let (task, offer) = self
            .0
            .get(teacher)?
            .keys()
            .map(|task| (*task, has(teacher, task)))
            .filter(|(_, units)| *units + 1.0 >= rates.practised_units())
            .map(|(task, units)| (task, units.min(rates.taught_units())))
            // Less than one go at it is not worth a lesson.
            .filter(|(task, offer)| offer - has(learner, task) >= 1.0)
            .min_by(|(a, x), (b, y)| {
                let gain = |task, offer: f64| offer - has(learner, task);
                gain(b, *y).total_cmp(&gain(a, *x))
            })?;
        let skills = self.0.entry(learner.to_string()).or_default();
        let skill = skills.entry(task).or_default();
        skill.shown_s += dt_s;
        if skill.shown_s >= rates.lesson_s {
            *skill = Skill {
                units: offer,
                last_practised_s: now_s,
                shown_s: 0.0,
            };
        }
        Some(task)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rates() -> LearningRates {
        let library = ReferenceLibrary::load(&crate::validation::default_reference_dir()).unwrap();
        LearningRates::from_library(&library).unwrap()
    }

    #[test]
    fn the_pack_gives_silayos_and_purfursts_numbers() {
        let r = rates();
        assert_eq!(r.learning_index, -0.281);
        assert!((r.novice_fraction - 0.55).abs() < 1e-12);
        assert_eq!(r.forgotten_start_up, 0.19);
        assert_eq!(r.forgotten_experienced, 0.094);
        assert!((r.break_s / 86_400.0 - 91.31).abs() < 0.01);
    }

    #[test]
    fn a_beginner_is_slow_and_reaches_the_packs_time_with_practice() {
        let r = rates();
        let mut skills = Skills::default();
        let first = skills.time_factor(&r, "a", Task::Felling, 0.0);
        assert!((first - 1.0 / 0.55).abs() < 1e-12, "{first}");
        let mut last = first;
        for n in 1..=20 {
            skills.practise(&r, "a", Task::Felling, 1.0, 0.0);
            let next = skills.time_factor(&r, "a", Task::Felling, 0.0);
            assert!(next <= last, "unit {n}: {next} after {last}");
            last = next;
        }
        assert_eq!(last, 1.0);
        // 0.55^(1 / -0.281): about eight trees to reach the packs' time.
        let n = r.practised_units();
        assert!((8.0..9.0).contains(&n), "{n}");
        // Skill at one task is not skill at another, nor someone else's.
        assert_eq!(skills.time_factor(&r, "a", Task::Splitting, 0.0), first);
        assert_eq!(skills.time_factor(&r, "b", Task::Felling, 0.0), first);
    }

    #[test]
    fn a_practised_hand_teaches_a_beginner_in_one_lesson() {
        let r = rates();
        assert!((r.taught_speed_up - 3.37 / 1.96).abs() < 1e-12);
        let mut skills = Skills::default();
        let first = skills.time_factor(&r, "b", Task::Felling, 0.0);
        // Somebody still learning has nothing to teach.
        skills.practise(&r, "a", Task::Felling, 3.0, 0.0);
        assert_eq!(skills.show(&r, "a", "b", 0.0, 60.0), None);
        skills.practise(&r, "a", Task::Felling, 30.0, 0.0);
        for minute in 0..5 {
            let now = skills.time_factor(&r, "b", Task::Felling, 0.0);
            assert_eq!(now, first, "after {minute} minutes");
            assert_eq!(skills.show(&r, "a", "b", 0.0, 60.0), Some(Task::Felling));
        }
        let taught = skills.time_factor(&r, "b", Task::Felling, 0.0);
        assert!((first / taught - r.taught_speed_up).abs() < 1e-9);
        assert!(taught > 1.0, "the rest is practice: {taught}");
        // There is no second lesson to be had, and nothing else to teach.
        assert_eq!(skills.show(&r, "a", "b", 0.0, 60.0), None);
        assert_eq!(skills.show(&r, "b", "a", 0.0, 60.0), None);
        // A lesson fades as practice does.
        assert!(skills.time_factor(&r, "b", Task::Felling, r.break_s) > taught);
    }

    #[test]
    fn experience_fades_with_time_away() {
        let r = rates();
        let mut skills = Skills::default();
        skills.practise(&r, "a", Task::Panning, 4.0, 0.0);
        let s = skills.0["a"][&Task::Panning];
        // Still a beginner: a start-up crew's 19% per three months.
        let after = s.units_at(&r, r.break_s);
        assert!((after - 4.0 * 0.81).abs() < 1e-9, "{after}");
        assert!(
            skills.time_factor(&r, "a", Task::Panning, r.break_s)
                > skills.time_factor(&r, "a", Task::Panning, 0.0)
        );
        // Practised: an experienced crew's 9.4%.
        skills.practise(&r, "a", Task::Panning, 96.0, 0.0);
        let s = skills.0["a"][&Task::Panning];
        let after = s.units_at(&r, 2.0 * r.break_s);
        assert!((after - 100.0 * 0.906_f64.powi(2)).abs() < 1e-9, "{after}");
    }
}
