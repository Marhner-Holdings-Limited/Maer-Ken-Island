//! Chickenpox, and the shingles it comes back as (D88).
//!
//! No ship brings a disease here, so one that needs a steady supply of new
//! people to infect cannot last. Chickenpox can: whoever has had it carries it
//! for life, now and then it breaks out again as shingles, and the blisters
//! give chickenpox to anybody who has never had it (Hope-Simpson 1965). So the
//! grown-ups who settled the island can give it to the children born on it.
//!
//! The figures are in `fixtures/reference/humans/chickenpox.json`.

use std::collections::{BTreeMap, BTreeSet};

use mk_core::human::HumanStatus;
use mk_core::rng::{RngKey, SubsystemId};
use serde::{Deserialize, Serialize};

use super::housing::SECONDS_PER_YEAR;
use super::life::IslandLife;
use crate::humans::feelings;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

const DAY_S: f64 = 86_400.0;
/// How ill the worst of either makes someone, on the scale where a third is
/// where they feel in danger and one is death. A choice: it hurts, and they
/// do not fear for their life.
const WORST: f64 = 0.3;
/// How long either takes to come to its worst. A choice.
const COMES_ON_S: f64 = DAY_S;
/// Keys of the draws.
const HAD_IT_EPOCH: u32 = 0x504F_5848;
const SHINGLES_EPOCH: u32 = 0x504F_585A;
const AT_HOME_EPOCH: u32 = 0x504F_5852;
const TALKING_EPOCH: u32 = 0x504F_5854;
const DEATH_EPOCH: u32 = 0x504F_5844;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pox {
    Chickenpox,
    Shingles,
}

/// Somebody's chickenpox, from the hour they caught it, or shingles, from the
/// hour it broke out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Case {
    pub pox: Pox,
    pub from_s: u64,
    pub dies: bool,
}

/// Who has it, and who never had it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Chickenpox {
    /// How many of the island's people, in the order they came, have been
    /// looked at for having had it.
    pub known_of: usize,
    /// Those of them who never had it. Everybody else carries it.
    pub never_had: BTreeSet<String>,
    /// Small babies whose mother had it before they were born: for a while
    /// what she has against it guards them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub guarded: BTreeSet<String>,
    pub cases: BTreeMap<String, Case>,
}

impl Chickenpox {
    pub(super) fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// The cited figures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChickenpoxModel {
    /// Chance a year of catching it, under five and from five to nine.
    caught_per_year: [f64; 2],
    /// Share who have had it: 10-19, 20-29, and older.
    had_it: [f64; 3],
    /// Shingles a year per person, by five years of age, the last from 95.
    shingles_per_year: [f64; 20],
    /// Chance of catching it from somebody under the same roof the whole time
    /// they can pass it on: chickenpox, and shingles.
    at_home: [f64; 2],
    /// Until what age a baby whose mother had it is safe from it.
    guarded_years: f64,
    incubation_s: f64,
    /// Before the rash, and after it.
    catching_before_s: f64,
    crusted_s: f64,
    ill_s: f64,
    scabbed_s: f64,
    shingles_s: f64,
    /// Share who die: infants, 1-14, 15-19, and older.
    die: [f64; 4],
    /// Inflammation that gives the fever.
    fever: f64,
}

impl ChickenpoxModel {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let item = |key: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .ok_or_else(|| format!("humans/{key} is missing"))
        };
        let point = |key: &str| {
            item(key)?
                .point()
                .ok_or_else(|| format!("humans/{key} is not a number"))
        };
        let middle = |key: &str| {
            item(key)?
                .central()
                .ok_or_else(|| format!("humans/{key} has no middle"))
        };
        fn table<const N: usize>(
            item: Result<&crate::validation::ReferenceItem, String>,
        ) -> Result<[f64; N], String> {
            let item = item?;
            item.table()
                .and_then(|t| t.column("value"))
                .map(|rows| rows.into_iter().map(|(_, v)| v).collect::<Vec<_>>())
                .and_then(|rows| rows.try_into().ok())
                .ok_or_else(|| format!("humans/{} needs {N} rows", item.key))
        }
        let caught = point("chickenpox_caught_at_home")?;
        Ok(Self {
            caught_per_year: table(item("chickenpox_force_of_infection"))?,
            had_it: table(item("chickenpox_had_it"))?,
            shingles_per_year: table(item("shingles_by_age"))?
                .map(|per_10_000: f64| per_10_000 / 1.0e4),
            at_home: [caught, caught * point("shingles_infectiousness")?],
            guarded_years: point("chickenpox_guarded_months")? / 12.0,
            incubation_s: middle("chickenpox_incubation_days")? * DAY_S,
            catching_before_s: middle("chickenpox_catching_before_rash_days")? * DAY_S,
            crusted_s: point("chickenpox_crusted_days")? * DAY_S,
            ill_s: middle("chickenpox_lasts_days")? * DAY_S,
            scabbed_s: middle("shingles_scabbed_days")? * DAY_S,
            shingles_s: middle("shingles_lasts_days")? * DAY_S,
            die: table(item("chickenpox_deaths"))?.map(|per_100_000: f64| per_100_000 / 1.0e5),
            fever: crate::humans::body::inflammation_for(point("chickenpox_fever_c")?),
        })
    }

    /// The share of people who have had it by `age_years`, where they came
    /// from.
    fn had_it_by(&self, age_years: f64) -> f64 {
        let [under_5, under_10] = self.caught_per_year;
        match age_years {
            a if a < 10.0 => {
                1.0 - (-under_5 * a.clamp(0.0, 5.0) - under_10 * (a - 5.0).max(0.0)).exp()
            }
            a if a < 20.0 => self.had_it[0],
            a if a < 30.0 => self.had_it[1],
            _ => self.had_it[2],
        }
    }

    fn shingles_at(&self, age_years: f64) -> f64 {
        self.shingles_per_year[((age_years / 5.0).max(0.0) as usize).min(19)]
    }

    fn dies_at(&self, age_years: f64) -> f64 {
        match age_years {
            a if a < 1.0 => self.die[0],
            a if a < 15.0 => self.die[1],
            a if a < 20.0 => self.die[2],
            _ => self.die[3],
        }
    }

    /// Seconds since `case`'s rash came out; before it, negative.
    fn rash_for_s(&self, case: &Case, now_s: u64) -> f64 {
        let since = now_s.saturating_sub(case.from_s) as f64;
        match case.pox {
            Pox::Chickenpox => since - self.incubation_s,
            Pox::Shingles => since,
        }
    }

    /// The chance a second that somebody under the same roof catches it.
    fn passes_on_per_s(&self, case: &Case, now_s: u64) -> f64 {
        let rash_s = self.rash_for_s(case, now_s);
        let (share, from_s, to_s) = match case.pox {
            Pox::Chickenpox => (self.at_home[0], -self.catching_before_s, self.crusted_s),
            Pox::Shingles => (self.at_home[1], 0.0, self.scabbed_s),
        };
        if (from_s..to_s).contains(&rash_s) {
            -(1.0 - share).ln() / (to_s - from_s)
        } else {
            0.0
        }
    }

    fn over(&self, case: &Case, now_s: u64) -> bool {
        self.rash_for_s(case, now_s)
            >= match case.pox {
                Pox::Chickenpox => self.crusted_s,
                Pox::Shingles => self.shingles_s,
            }
    }

    /// How ill `case` makes someone, and the inflammation behind its fever.
    pub(super) fn level(&self, case: &Case, now_s: u64) -> (f64, f64) {
        let rash_s = self.rash_for_s(case, now_s).max(0.0);
        if case.dies {
            let level = (rash_s / self.crusted_s).min(1.0);
            return (
                level,
                level.max(self.fever * (rash_s / COMES_ON_S).min(1.0)),
            );
        }
        let lasts_s = match case.pox {
            Pox::Chickenpox => self.ill_s,
            Pox::Shingles => self.shingles_s,
        };
        let share = (rash_s / COMES_ON_S)
            .min((lasts_s - rash_s) / (lasts_s - COMES_ON_S))
            .clamp(0.0, 1.0);
        let fever = match case.pox {
            Pox::Chickenpox => self.fever,
            Pox::Shingles => 0.0,
        };
        (WORST * share, fever * share)
    }
}

impl IslandLife {
    pub(super) fn chance(&self, id: &str, epoch: u32, at: u64) -> f64 {
        let entity = self
            .humans
            .registry
            .get_human(id)
            .map_or(0, |h| h.profile.human_id.0 as u32);
        self.rng
            .gen_f64_01(RngKey::new(SubsystemId::Humans, entity, epoch, at))
    }

    /// `dt_s` of chickenpox and shingles.
    pub(super) fn chickenpox_step(&mut self, dt_s: f64) {
        let now_s = self.sim_time_s;
        let model = self.illness_model.chickenpox;
        // Anybody new to the island, off a boat or newborn.
        let known_of = self.illness.chickenpox.known_of;
        let new: Vec<(String, f64)> = self
            .humans
            .registry
            .iter()
            .skip(known_of)
            .map(|h| (h.agent_id().to_string(), h.development.age_years))
            .collect();
        self.illness.chickenpox.known_of += new.len();
        for (id, age) in &new {
            if self.chance(id, HAD_IT_EPOCH, 0) >= model.had_it_by(*age) {
                self.illness.chickenpox.never_had.insert(id.clone());
            }
        }
        for (id, _) in new.iter().filter(|(_, age)| *age < model.guarded_years) {
            let human = self.humans.registry.get_human(id);
            let mother = human.and_then(|h| h.parent_agent_ids()).map(|(_, m)| m);
            let pox = &mut self.illness.chickenpox;
            if mother.is_some_and(|m| !pox.never_had.contains(&m)) {
                pox.guarded.insert(id.clone());
            }
        }

        let living: Vec<(String, f64)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, HumanStatus::Alive))
            .map(|h| (h.agent_id().to_string(), h.development.age_years))
            .collect();
        {
            let alive: BTreeSet<&str> = living.iter().map(|(id, _)| id.as_str()).collect();
            let pox = &mut self.illness.chickenpox;
            pox.never_had.retain(|id| alive.contains(id.as_str()));
            pox.cases.retain(|id, _| alive.contains(id.as_str()));
            let grown_out: BTreeSet<&str> = living
                .iter()
                .filter(|(_, age)| *age >= model.guarded_years)
                .map(|(id, _)| id.as_str())
                .collect();
            pox.guarded
                .retain(|id| alive.contains(id.as_str()) && !grown_out.contains(id.as_str()));
        }

        // It breaks out again in whoever carries it.
        for (id, age) in &living {
            let pox = &self.illness.chickenpox;
            if pox.never_had.contains(id) || pox.cases.contains_key(id) {
                continue;
            }
            let chance = 1.0 - (-model.shingles_at(*age) / SECONDS_PER_YEAR * dt_s).exp();
            if self.chance(id, SHINGLES_EPOCH, now_s) < chance {
                self.break_out(id);
            }
        }

        // It passes to whoever never had it and lives with somebody who can
        // pass it on.
        let catching: Vec<(String, f64)> = self
            .illness
            .chickenpox
            .cases
            .iter()
            .map(|(id, case)| (id.clone(), model.passes_on_per_s(case, now_s)))
            .filter(|(_, per_s)| *per_s > 0.0)
            .collect();
        if !catching.is_empty() {
            let never_had: Vec<String> =
                self.illness.chickenpox.never_had.iter().cloned().collect();
            for id in never_had {
                if self.illness.chickenpox.guarded.contains(&id) {
                    continue;
                }
                let per_s: f64 = catching
                    .iter()
                    .filter(|(other, _)| self.under_one_roof(&id, other))
                    .map(|(_, per_s)| per_s)
                    .sum();
                if self.chance(&id, AT_HOME_EPOCH, now_s) < 1.0 - (-per_s * dt_s).exp() {
                    self.catch_chickenpox(&id);
                }
            }
        }

        // It runs its course.
        let cases: Vec<(String, Case)> = self
            .illness
            .chickenpox
            .cases
            .iter()
            .map(|(id, case)| (id.clone(), case.clone()))
            .collect();
        for (id, case) in cases {
            let rash_s = model.rash_for_s(&case, now_s);
            if case.pox == Pox::Chickenpox && (0.0..dt_s).contains(&rash_s) {
                self.moves(&id, feelings::FELL_ILL);
            }
            if !model.over(&case, now_s) {
                self.feel_ill(&id);
            } else if case.dies {
                self.die_of(&id, "chickenpox");
            } else {
                self.illness.chickenpox.cases.remove(&id);
                self.feel_ill(&id);
            }
        }
    }

    /// Whoever never had it catches it from the other as they talk, as if
    /// they had been under one roof that long.
    pub(super) fn talk_can_pass_chickenpox(&mut self, a: &str, b: &str, dt_s: f64) {
        let now_s = self.sim_time_s;
        for (id, other) in [(a, b), (b, a)] {
            let pox = &self.illness.chickenpox;
            let Some(case) = pox.cases.get(other) else {
                continue;
            };
            let per_s = self.illness_model.chickenpox.passes_on_per_s(case, now_s);
            if per_s > 0.0
                && pox.never_had.contains(id)
                && !pox.guarded.contains(id)
                // Those who live together are counted by the hour.
                && !self.under_one_roof(id, other)
                && self.chance(id, TALKING_EPOCH, now_s) < 1.0 - (-per_s * dt_s).exp()
            {
                self.catch_chickenpox(id);
            }
        }
    }

    /// Whether `a` and `b` live together and are both there.
    fn under_one_roof(&self, a: &str, b: &str) -> bool {
        let medium = mk_island::DomainLevel::Medium;
        let (rows, cols) = (self.domain.rows(medium), self.domain.cols(medium));
        let at = |id: &str| self.standing_cell(id, rows, cols);
        at(a) == at(b)
            && match (self.town_household(a), self.town_household(b)) {
                (Some(a), Some(b)) => a == b,
                (None, None) => self.is_at_home(a, at(a)) && self.is_at_home(b, at(b)),
                _ => false,
            }
    }

    fn catch_chickenpox(&mut self, id: &str) {
        let now_s = self.sim_time_s;
        let age = self
            .humans
            .registry
            .get_human(id)
            .map_or(0.0, |h| h.development.age_years);
        let dies = self.chance(id, DEATH_EPOCH, now_s) < self.illness_model.chickenpox.dies_at(age);
        let pox = &mut self.illness.chickenpox;
        pox.never_had.remove(id);
        pox.cases.insert(
            id.to_string(),
            Case {
                pox: Pox::Chickenpox,
                from_s: now_s,
                dies,
            },
        );
    }

    fn break_out(&mut self, id: &str) {
        self.illness.chickenpox.cases.insert(
            id.to_string(),
            Case {
                pox: Pox::Shingles,
                from_s: self.sim_time_s,
                dies: false,
            },
        );
        self.moves(id, feelings::FELL_ILL);
    }
}

#[cfg(test)]
mod tests {
    use super::super::illness::tests::{alive, canon, island};
    use super::*;

    fn model() -> ChickenpoxModel {
        ChickenpoxModel::from_reference(
            crate::regional::labour::LabourTable::load_default()
                .unwrap()
                .library(),
        )
        .unwrap()
    }

    fn case(pox: Pox) -> Case {
        Case {
            pox,
            from_s: 0,
            dies: false,
        }
    }

    /// A town household of two or more, nobody in it ever having had it.
    fn new_to_it(life: &mut IslandLife) -> Vec<String> {
        life.advance(3_600).unwrap();
        let home = life
            .town_households()
            .into_values()
            .find(|members| members.len() > 1)
            .unwrap();
        for id in &home {
            life.illness.chickenpox.never_had.insert(id.clone());
        }
        home
    }

    #[test]
    fn as_many_have_had_it_as_the_surveys_found() {
        let model = model();
        assert_eq!(model.had_it_by(0.0), 0.0);
        // Gidding's yearly chances add up to about her own 83% at 10 to 14.
        assert!((model.had_it_by(9.999) - 0.81).abs() < 0.01);
        assert_eq!(model.had_it_by(12.0), 0.83);
        for years in 1..80 {
            assert!(model.had_it_by(f64::from(years)) >= model.had_it_by(f64::from(years - 1)));
        }
        assert!((model.shingles_at(3.0) - 8.8e-4).abs() < 1e-9);
        assert!((model.shingles_at(82.0) - 132.3e-4).abs() < 1e-9);
        assert!((model.shingles_at(120.0) - model.shingles_at(96.0)).abs() < 1e-12);
    }

    #[test]
    fn a_household_catches_it_as_often_as_the_studies_found() {
        let model = model();
        for (pox, share) in [(Pox::Chickenpox, 0.715), (Pox::Shingles, 0.143)] {
            let case = case(pox);
            let hazard: f64 = (0..24 * 60)
                .map(|h| model.passes_on_per_s(&case, h * 3_600) * 3_600.0)
                .sum();
            assert!((1.0 - (-hazard).exp() - share).abs() < 0.01, "{pox:?}");
        }
        // Nobody passes on what has not come out yet.
        assert_eq!(model.passes_on_per_s(&case(Pox::Chickenpox), 0), 0.0);
    }

    #[test]
    fn it_comes_on_and_goes_without_a_jump() {
        let model = model();
        for pox in [Pox::Chickenpox, Pox::Shingles] {
            let case = case(pox);
            let (mut last, mut worst) = ((0.0, 0.0), 0.0_f64);
            for hour in 0..24 * 40 {
                let (level, fever) = model.level(&case, hour * 3_600);
                assert!((level - last.0).abs() < 0.05 && (fever - last.1).abs() < 0.05);
                (last, worst) = ((level, fever), worst.max(level));
            }
            assert_eq!(last, (0.0, 0.0));
            assert!((worst - WORST).abs() < 0.01);
        }
    }

    #[test]
    fn shingles_gives_the_household_chickenpox_and_never_twice() {
        let mut caught = 0;
        let mut life = island();
        let home = new_to_it(&mut life);
        life.illness.chickenpox.never_had.remove(&home[0]);
        // One bout infects one in seven, so they get a run of them.
        for _ in 0..40 {
            life.illness.chickenpox.cases.remove(&home[0]);
            life.break_out(&home[0]);
            for _ in 0..24 * 9 {
                life.sim_time_s += 3_600;
                life.chickenpox_step(3_600.0);
            }
            caught = home[1..]
                .iter()
                .filter(|id| !life.illness.chickenpox.never_had.contains(*id))
                .count();
            if caught == home.len() - 1 {
                break;
            }
        }
        assert_eq!(caught, home.len() - 1);
        // It runs its course, and they carry it from then on.
        for _ in 0..24 * 60 {
            life.sim_time_s += 3_600;
            life.chickenpox_step(3_600.0);
        }
        for id in &home[1..] {
            assert!(alive(&life, id));
            let pox = &life.illness.chickenpox;
            assert!(pox.cases.get(id).is_none_or(|c| c.pox == Pox::Shingles));
            assert!(!pox.never_had.contains(id));
        }
    }

    #[test]
    fn it_does_not_jump_from_house_to_house_unless_they_talk() {
        let mut life = island();
        life.advance(3_600).unwrap();
        let homes: Vec<Vec<String>> = life.town_households().into_values().take(2).collect();
        let (ill, well) = (homes[0][0].clone(), homes[1][0].clone());
        life.illness.chickenpox.never_had.clear();
        life.illness.chickenpox.never_had.insert(well.clone());
        life.break_out(&ill);
        for _ in 0..24 * 8 {
            life.sim_time_s += 3_600;
            life.chickenpox_step(3_600.0);
        }
        assert!(life.illness.chickenpox.never_had.contains(&well));
        // Break out afresh, so there is always somebody to catch it from.
        for _ in 0..200 {
            life.illness.chickenpox.cases.remove(&ill);
            life.break_out(&ill);
            for _ in 0..24 * 8 {
                life.sim_time_s += 3_600;
                life.talk_can_pass_chickenpox(&well, &ill, 3_600.0);
            }
        }
        assert!(!life.illness.chickenpox.never_had.contains(&well));
    }

    #[test]
    fn a_child_with_chickenpox_has_a_fever_and_a_saved_island_goes_on_the_same() {
        let mut life = island();
        let home = new_to_it(&mut life);
        let id = home[0].clone();
        life.catch_chickenpox(&id);
        life.illness.chickenpox.cases.get_mut(&id).unwrap().dies = false;
        for _ in 0..24 * 16 {
            life.advance(3_600).unwrap();
        }
        let h = life.humans.registry.get_human(&id).unwrap();
        assert!(
            h.body.body_temperature_c > 38.0,
            "{}",
            h.body.body_temperature_c
        );
        assert!(h.sensory.overall_pain_level > 0.2);

        let json = serde_json::to_string(&life.snapshot()).unwrap();
        let mut again = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!(life.state_digest(), again.state_digest());
        for _ in 0..24 {
            life.advance(3_600).unwrap();
            again.advance(3_600).unwrap();
        }
        assert_eq!(life.state_digest(), again.state_digest());
    }

    #[test]
    fn some_die_of_it() {
        let mut life = island();
        let home = new_to_it(&mut life);
        let id = home[0].clone();
        life.catch_chickenpox(&id);
        life.illness.chickenpox.cases.get_mut(&id).unwrap().dies = true;
        for _ in 0..24 * 23 {
            life.sim_time_s += 3_600;
            life.chickenpox_step(3_600.0);
        }
        assert!(!alive(&life, &id));
        let h = life.humans.registry.get_human(&id).unwrap();
        assert_eq!(h.death_reason.as_deref(), Some("chickenpox"));
    }

    #[test]
    fn a_small_baby_is_guarded_if_its_mother_had_it() {
        let mut life = island();
        life.advance(3_600).unwrap();
        let (baby, father, mother) = life
            .humans
            .registry
            .iter()
            .filter(|h| h.development.age_years < 18.0)
            .find_map(|h| {
                let (father, mother) = h.parent_agent_ids()?;
                Some((h.agent_id().to_string(), father, mother))
            })
            .unwrap();
        // Bout after bout of shingles at home, and whether the child catches
        // chickenpox from its father.
        let catches_it = |life: &IslandLife, months: f64, mother_had_it: bool| {
            let mut life = IslandLife::restore(canon(), life.snapshot()).unwrap();
            let h = life.humans.registry.get_human_mut(&baby).unwrap();
            h.development.age_years = months / 12.0;
            let at = h.position;
            // They are both at home.
            let h = life.humans.registry.get_human_mut(&father).unwrap();
            h.set_runtime_position(at);
            let never_had = &mut life.illness.chickenpox.never_had;
            never_had.clear();
            never_had.insert(baby.clone());
            if !mother_had_it {
                never_had.insert(mother.clone());
            }
            // Everybody is looked at as if the baby had just been born.
            life.illness.chickenpox.known_of = 0;
            life.chickenpox_step(0.0);
            assert_eq!(
                life.illness.chickenpox.never_had.contains(&mother),
                !mother_had_it
            );
            life.illness.chickenpox.never_had.remove(&father);
            let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
            assert_eq!(restored.state_digest(), life.state_digest());
            for _ in 0..60 {
                life.illness.chickenpox.cases.remove(&father);
                life.break_out(&father);
                for _ in 0..24 * 9 {
                    life.sim_time_s += 3_600;
                    life.chickenpox_step(3_600.0);
                }
            }
            !life.illness.chickenpox.never_had.contains(&baby)
        };
        assert!(!catches_it(&life, 1.0, true));
        assert!(catches_it(&life, 1.0, false), "she had nothing to give it");
        assert!(catches_it(&life, 4.0, true), "it has worn off");
    }

    #[test]
    fn a_newborn_never_had_it() {
        assert_eq!(model().had_it_by(0.0), 0.0);
        let mut life = island();
        life.advance(3_600).unwrap();
        let grown = life
            .humans
            .registry
            .iter()
            .filter(|h| h.development.age_years >= 30.0)
            .count();
        let carriers = life
            .humans
            .registry
            .iter()
            .filter(|h| h.development.age_years >= 30.0)
            .filter(|h| !life.illness.chickenpox.never_had.contains(h.agent_id()))
            .count();
        // As many as chance gives: three standard deviations either way.
        let (n, had) = (grown as f64, model().had_it_by(40.0));
        let spread = 3.0 * (n * had * (1.0 - had)).sqrt();
        assert!(
            (carriers as f64 - n * had).abs() <= spread,
            "{carriers} of {grown}, {had} each"
        );
        assert_eq!(
            life.illness.chickenpox.known_of,
            life.humans.registry.count()
        );
    }
}
