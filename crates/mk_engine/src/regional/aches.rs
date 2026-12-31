//! What hurts and does not kill: migraine, and cystitis in women (D97).
//!
//! Neither needs anybody to arrive with it. Migraine is in whoever has it, and
//! cystitis comes from bacteria that live in everybody. The figures are in
//! `fixtures/reference/humans/aches.json`.

use std::collections::BTreeMap;

use mk_core::human::{BiologicalSex, HumanStatus};
use serde::{Deserialize, Serialize};

use super::housing::SECONDS_PER_YEAR;
use super::life::{IslandLife, IslandLifeError};
use crate::humans::feelings;
use crate::validation::{ReferenceDomain, ReferenceItem, ReferenceLibrary};

/// Keys of the draws.
const SUFFERER_EPOCH: u32 = 0x4143_4853;
const ATTACK_EPOCH: u32 = 0x4143_4841;
const CYSTITIS_EPOCH: u32 = 0x4143_4843;
const PASSES_EPOCH: u32 = 0x4143_4850;

/// A woman's cystitis, a week at a time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cystitis {
    pub week_from_s: u64,
    /// It is gone by the end of this week.
    pub passes: bool,
    /// The doctor has seen it.
    pub seen: bool,
}

/// Who hurts, and what is gone from the clinic's cupboard for it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Aches {
    /// Since when, for whoever is in an attack of migraine.
    pub migraines: BTreeMap<String, u64>,
    pub cystitis: BTreeMap<String, Cystitis>,
    pub capsules_used: u32,
}

impl Aches {
    pub(super) fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// The cited figures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AchesModel {
    /// Share of women and of men who have migraine, and between what ages.
    migraine: [f64; 2],
    migraine_ages: (f64, f64),
    attacks_per_s: f64,
    attack_s: f64,
    attack_hurts: f64,
    cystitis_from_age: f64,
    cystitis_per_s: f64,
    week_s: f64,
    /// Chance that it is gone in a week, left alone and treated.
    gone_in_a_week: [f64; 2],
    cystitis_hurts: f64,
    pub course_capsules: u32,
    pub clinic_capsules: u32,
}

impl AchesModel {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let item = |key: &str| -> Result<&ReferenceItem, String> {
            library
                .item(ReferenceDomain::Humans, key)
                .ok_or_else(|| format!("humans/{key} is missing"))
        };
        let point = |key: &str| {
            item(key)?
                .point()
                .ok_or_else(|| format!("humans/{key} is not a number"))
        };
        let row = |key: &str, label: &str| {
            item(key)?
                .table()
                .and_then(|t| t.get(label, "value"))
                .ok_or_else(|| format!("humans/{key} has no {label}"))
        };
        let mut in_attack: Vec<f64> = item("migraine_time_in_attack")?
            .table()
            .and_then(|t| t.column("value"))
            .ok_or("humans/migraine_time_in_attack has no values")?
            .into_iter()
            .map(|(_, percent)| percent / 100.0)
            .collect();
        in_attack.sort_by(f64::total_cmp);
        let n = in_attack.len();
        if n == 0 {
            return Err("humans/migraine_time_in_attack is empty".into());
        }
        let in_attack = (in_attack[(n - 1) / 2] + in_attack[n / 2]) / 2.0;
        let attacks = point("migraine_attacks_per_year")?;
        Ok(Self {
            migraine: [
                row("migraine_share", "women")?,
                row("migraine_share", "men")?,
            ],
            migraine_ages: item("migraine_ages")?
                .range()
                .ok_or("humans/migraine_ages is not a range")?,
            // Attacks begin only between attacks.
            attacks_per_s: attacks / ((1.0 - in_attack) * SECONDS_PER_YEAR),
            attack_s: in_attack * SECONDS_PER_YEAR / attacks,
            attack_hurts: point("migraine_disability_weight")?,
            cystitis_from_age: point("cystitis_from_age")?,
            cystitis_per_s: -(1.0 - point("cystitis_in_a_year")?).ln() / SECONDS_PER_YEAR,
            week_s: point("cystitis_followed_days")? * 86_400.0,
            gone_in_a_week: [
                row("cystitis_gone_in_a_week", "none")?,
                row("cystitis_gone_in_a_week", "antibiotic")?,
            ],
            cystitis_hurts: point("cystitis_impairment")? / point("cystitis_impairment_scale")?,
            course_capsules: point("nitrofurantoin_course_capsules")? as u32,
            clinic_capsules: point("nitrofurantoin_practice_supply")? as u32,
        })
    }

    /// Whether somebody with the draw `u` has migraine at `age`.
    fn has_migraine(&self, sex: &BiologicalSex, age: f64, u: f64) -> bool {
        let (from, to) = self.migraine_ages;
        let share = match sex {
            BiologicalSex::Female => self.migraine[0],
            BiologicalSex::Male => self.migraine[1],
            // The study counted women and men: half way.
            BiologicalSex::Neutral => (self.migraine[0] + self.migraine[1]) / 2.0,
        };
        (from..=to).contains(&age) && u < share
    }

    fn week_gone(&self, case: &Cystitis, now_s: u64) -> f64 {
        now_s.saturating_sub(case.week_from_s) as f64 / self.week_s
    }

    /// How much `case` hurts: it eases over the week it passes in.
    fn cystitis_level(&self, case: &Cystitis, now_s: u64) -> f64 {
        if case.passes {
            self.cystitis_hurts * (1.0 - self.week_gone(case, now_s)).max(0.0)
        } else {
            self.cystitis_hurts
        }
    }
}

impl IslandLife {
    /// Capsules for cystitis left in the clinic's cupboard.
    pub fn clinic_cystitis_capsules(&self) -> u32 {
        self.illness_model
            .aches
            .clinic_capsules
            .saturating_sub(self.illness.aches.capsules_used)
    }

    pub(super) fn cystitis_unseen(&self, id: &str) -> bool {
        self.illness.aches.cystitis.get(id).is_some_and(|c| !c.seen)
    }

    /// `dt_s` of what hurts: whom it takes, whom it leaves, and who sets out
    /// for the doctor.
    pub(super) fn aches_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let now_s = self.sim_time_s;
        let model = self.illness_model.aches;
        let living: BTreeMap<String, (BiologicalSex, f64)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, HumanStatus::Alive))
            .map(|h| {
                (
                    h.agent_id().to_string(),
                    (*h.biological_sex(), h.development.age_years),
                )
            })
            .collect();
        let aches = &mut self.illness.aches;
        aches.migraines.retain(|id, from_s| {
            living.contains_key(id) && (now_s.saturating_sub(*from_s) as f64) < model.attack_s
        });
        aches.cystitis.retain(|id, c| {
            living.contains_key(id) && !(c.passes && model.week_gone(c, now_s) >= 1.0)
        });

        let starts = |per_s: f64| 1.0 - (-per_s * dt_s).exp();
        for (id, (sex, age)) in &living {
            if !self.illness.aches.migraines.contains_key(id)
                && model.has_migraine(sex, *age, self.chance(id, SUFFERER_EPOCH, 0))
                && self.chance(id, ATTACK_EPOCH, now_s) < starts(model.attacks_per_s)
            {
                self.illness.aches.migraines.insert(id.clone(), now_s);
            }
            match self.illness.aches.cystitis.get(id) {
                Some(case) if model.week_gone(case, now_s) >= 1.0 => {
                    let seen = case.seen;
                    self.cystitis_week(id, false, seen);
                }
                None if *sex == BiologicalSex::Female
                    && *age >= model.cystitis_from_age
                    && self.chance(id, CYSTITIS_EPOCH, now_s) < starts(model.cystitis_per_s) =>
                {
                    self.cystitis_week(id, false, false);
                    self.moves(id, feelings::FELL_ILL);
                }
                _ => {}
            }
            let aches = &self.illness.aches;
            let migraine = aches.migraines.get(id).map_or(0.0, |_| model.attack_hurts);
            let cystitis = aches
                .cystitis
                .get(id)
                .map_or(0.0, |case| model.cystitis_level(case, now_s));
            if let Some(h) = self.humans.registry.get_human_mut(id) {
                h.body.ache = migraine.max(cystitis);
            }
            if self.cystitis_unseen(id) {
                self.seek_the_doctor(id)?;
            }
        }
        Ok(())
    }

    /// Another week of `id`'s cystitis begins.
    fn cystitis_week(&mut self, id: &str, treated: bool, seen: bool) {
        let now_s = self.sim_time_s;
        let gone = self.illness_model.aches.gone_in_a_week[usize::from(treated)];
        let passes = self.chance(id, PASSES_EPOCH, now_s) < gone;
        self.illness.aches.cystitis.insert(
            id.to_string(),
            Cystitis {
                week_from_s: now_s,
                passes,
                seen,
            },
        );
    }

    /// The doctor sees `id`'s cystitis, and treats it if there is a course.
    pub(super) fn doctor_sees_cystitis(&mut self, id: &str) {
        let course = self.illness_model.aches.course_capsules;
        let treated = self.clinic_cystitis_capsules() >= course;
        let Some(case) = self.illness.aches.cystitis.get_mut(id) else {
            return;
        };
        case.seen = true;
        let passing = case.passes;
        if treated {
            self.illness.aches.capsules_used += course;
            // Whoever was mending anyway mends no slower for it.
            if !passing {
                self.cystitis_week(id, true, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::illness::tests::{alive, canon, island};
    use super::*;
    use crate::humans::dying::sense;

    fn women(life: &IslandLife) -> Vec<String> {
        life.humans
            .registry
            .iter()
            .filter(|h| {
                *h.biological_sex() == BiologicalSex::Female && h.development.age_years >= 18.0
            })
            .map(|h| h.agent_id().to_string())
            .collect()
    }

    fn ache(life: &IslandLife, id: &str) -> f64 {
        life.humans.registry.get_human(id).unwrap().body.ache
    }

    /// Nothing begins by itself, so that a test has only what it starts.
    fn nothing_begins(life: &mut IslandLife) {
        life.illness_model.aches.attacks_per_s = 0.0;
        life.illness_model.aches.cystitis_per_s = 0.0;
    }

    fn give_cystitis(life: &mut IslandLife, id: &str) {
        let case = Cystitis {
            week_from_s: life.sim_time_s,
            passes: false,
            seen: false,
        };
        life.illness.aches.cystitis.insert(id.to_string(), case);
    }

    #[test]
    fn as_many_have_migraine_and_for_as_long_as_the_sources_say() {
        let model = island().illness_model.aches;
        let share = |sex, age| {
            (0..10_000)
                .filter(|i| model.has_migraine(&sex, age, (f64::from(*i) + 0.5) / 1.0e4))
                .count()
        };
        assert_eq!(share(BiologicalSex::Female, 30.0), 2_500);
        assert_eq!(share(BiologicalSex::Male, 30.0), 750);
        assert_eq!(share(BiologicalSex::Female, 10.0), 0);
        // Twelve attacks a year, 4.6% of the time: a day and a half each.
        assert!((model.attack_s / 3_600.0 - 33.6).abs() < 0.1);
        let cycle_s = 1.0 / model.attacks_per_s + model.attack_s;
        assert!((SECONDS_PER_YEAR / cycle_s - 12.0).abs() < 1e-9);
        let a_year = 1.0 - (-model.cystitis_per_s * SECONDS_PER_YEAR).exp();
        assert!((a_year - 0.108).abs() < 1e-12);
    }

    #[test]
    fn cystitis_takes_grown_women_and_nobody_else() {
        let mut life = island();
        nothing_begins(&mut life);
        life.illness_model.aches.cystitis_per_s = 1.0;
        life.aches_step(3_600.0).unwrap();
        let mut ill: Vec<String> = life.illness.aches.cystitis.keys().cloned().collect();
        let mut women = women(&life);
        ill.sort();
        women.sort();
        assert!(!women.is_empty());
        assert_eq!(ill, women);
        assert!(life.humans.registry.iter().count() > women.len());
    }

    #[test]
    fn a_migraine_hurts_for_as_long_as_it_lasts_and_frightens_nobody() {
        let mut life = island();
        nothing_begins(&mut life);
        let now_s = life.sim_time_s;
        life.illness.aches.migraines.insert("Gem-D".into(), now_s);
        // It begins at the end of one hour and is felt in the next.
        for _ in 0..2 {
            life.advance(3_600).unwrap();
        }
        let h = life.humans.registry.get_human("Gem-D").unwrap();
        assert_eq!(h.body.ache, 0.441);
        assert!(h.sensory.overall_pain_level >= 0.441);
        assert!(sense(&h.body, &h.needs).is_none(), "nobody dies of it");

        let json = serde_json::to_string(&life.snapshot()).unwrap();
        let mut again = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
        nothing_begins(&mut again);
        for _ in 0..36 {
            life.advance(3_600).unwrap();
            again.advance(3_600).unwrap();
        }
        assert_eq!(ache(&life, "Gem-D"), 0.0);
        assert!(life.illness.aches.is_none());
        assert_eq!(life.state_digest(), again.state_digest());
    }

    #[test]
    fn the_cupboard_holds_one_course_and_the_next_woman_goes_without() {
        let mut life = island();
        nothing_begins(&mut life);
        life.illness_model.aches.gone_in_a_week = [0.0, 1.0];
        let women = women(&life);
        for id in &women[..2] {
            give_cystitis(&mut life, id);
            life.doctor_sees(id);
        }
        assert_eq!(life.clinic_cystitis_capsules(), 5);
        assert_eq!(life.clinic_capsules(), 40, "those are for the skin");
        let cases = &life.illness.aches.cystitis;
        assert!(cases[&women[0]].passes && !cases[&women[1]].passes);
        assert!(cases.values().all(|c| c.seen), "neither need go back");

        life.sim_time_s += 4 * 86_400;
        life.aches_step(3_600.0).unwrap();
        assert!((ache(&life, &women[0]) - 0.48 * 3.0 / 7.0).abs() < 1e-9);
        assert_eq!(ache(&life, &women[1]), 0.48);
        life.sim_time_s += 3 * 86_400;
        life.aches_step(3_600.0).unwrap();
        assert_eq!(ache(&life, &women[0]), 0.0);
        assert_eq!(ache(&life, &women[1]), 0.48);
        assert!(alive(&life, &women[1]));
    }

    #[test]
    fn a_woman_with_cystitis_goes_to_the_doctor_and_pays() {
        let mut life = island();
        nothing_begins(&mut life);
        let founder = women(&life)
            .into_iter()
            .find(|id| id.starts_with("Gem-"))
            .unwrap();
        give_cystitis(&mut life, &founder);
        for _ in 0..24 * 6 {
            life.advance(3_600).unwrap();
        }
        assert_eq!(life.clinic_cystitis_capsules(), 5);
        assert!(!life.cystitis_unseen(&founder));
    }
}
