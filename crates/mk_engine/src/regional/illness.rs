//! Falling ill (D51, D84).
//!
//! Nobody comes to the island, so nobody brings a cold: on Tristan da Cunha
//! they arrived with ships (Shibli et al. 1971, J. Hyg. 69:255). The
//! bacteria that live on everybody's skin came with the people, though, and
//! now and then get under it, and so did chickenpox (`regional::chickenpox`). A skin infection strikes at the cited rate,
//! gives pain and fever, and ends after a course of days: most mend, some
//! drag on, and untreated some die.
//!
//! The doctor changes that for as long as the clinic's capsules last. Nothing
//! on the island makes more (`fixtures/reference/humans/illness.json`).
//!
//! What hurts and does not kill is in `regional::aches`.

use std::collections::BTreeMap;

use mk_core::human::HumanStatus;
use serde::{Deserialize, Serialize};

use super::aches::{Aches, AchesModel};
use super::chickenpox::{Chickenpox, ChickenpoxModel};
use super::embodiment::CognitionProvider;
use super::housing::SECONDS_PER_YEAR;
use super::labour::LabourError;
use super::life::{IslandLife, IslandLifeError};
use super::town;
use crate::humans::feelings;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// How ill someone is at the worst of an infection they get over, on a scale
/// where a third is where they feel in danger and one is death. A choice: it
/// lays them up without bringing them near dying.
const WORST_IF_IT_MENDS: f64 = 0.5;
/// Share of a course after which an infection that mends starts to. A choice.
const TURNS_AT: f64 = 0.4;
/// Keys of the draws for falling ill and for how a course ends.
const ONSET_EPOCH: u32 = 0x494C_4C4F;
const COURSE_EPOCH: u32 = 0x494C_4C43;

/// How a course of an infection ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ends {
    Mended,
    /// Still ill, and another course begins.
    DragsOn,
    Dead,
}

/// Somebody's skin infection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Infection {
    pub since_s: u64,
    /// When the present course began, and how ill they were then.
    pub course_from_s: u64,
    pub level_then: f64,
    pub ends: Ends,
    /// They are taking the clinic's capsules.
    pub treated: bool,
    /// The doctor has seen it.
    pub seen: bool,
}

/// Who is ill, and what is gone from the clinic's cupboard.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Illness {
    pub infections: BTreeMap<String, Infection>,
    pub capsules_used: u32,
    #[serde(default, skip_serializing_if = "Chickenpox::is_none")]
    pub chickenpox: Chickenpox,
    #[serde(default, skip_serializing_if = "Aches::is_none")]
    pub aches: Aches,
}

impl Illness {
    pub(super) fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// The cited figures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IllnessModel {
    onset_per_s: f64,
    cured: f64,
    cured_treated: f64,
    die_untreated: f64,
    course_s: f64,
    pub course_capsules: u32,
    pub clinic_capsules: u32,
    pub chickenpox: ChickenpoxModel,
    pub aches: AchesModel,
}

impl IllnessModel {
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
        let cured = |treatment: &str| {
            item("cellulitis_cured")?
                .table()
                .and_then(|t| t.get(treatment, "value"))
                .ok_or_else(|| format!("humans/cellulitis_cured has no {treatment}"))
        };
        Ok(Self {
            onset_per_s: point("cellulitis_per_1000_person_years")? / 1.0e3 / SECONDS_PER_YEAR,
            cured: cured("none")?,
            cured_treated: cured("penicillin")?,
            die_untreated: point("cellulitis_mortality_averted")?,
            course_s: point("flucloxacillin_course_days")? * 86_400.0,
            course_capsules: point("flucloxacillin_course_capsules")? as u32,
            clinic_capsules: point("flucloxacillin_practice_supply")? as u32,
            chickenpox: ChickenpoxModel::from_reference(library)?,
            aches: AchesModel::from_reference(library)?,
        })
    }

    /// How a course ends for a draw `u` (0 to 1).
    ///
    /// A case that is not over goes round again, so the chance of dying in
    /// one course is the one that makes the cited share die in the end.
    pub fn ends(&self, treated: bool, u: f64) -> Ends {
        let (mend, die) = if treated {
            (self.cured_treated, 0.0)
        } else {
            let dies = self.die_untreated;
            (self.cured, self.cured * dies / (1.0 - dies))
        };
        if u < die {
            Ends::Dead
        } else if u < die + mend {
            Ends::Mended
        } else {
            Ends::DragsOn
        }
    }

    /// How ill `infection` makes someone at `now_s`, 0 to 1.
    pub fn level(&self, infection: &Infection, now_s: u64) -> f64 {
        let gone = now_s.saturating_sub(infection.course_from_s) as f64;
        let x = (gone / self.course_s).min(1.0);
        let from = infection.level_then;
        let towards = |to: f64, x: f64| from + (to - from) * x.clamp(0.0, 1.0);
        match infection.ends {
            Ends::Dead => towards(1.0, x),
            Ends::Mended if infection.treated => towards(0.0, x),
            Ends::Mended if x > TURNS_AT => WORST_IF_IT_MENDS * (1.0 - x) / (1.0 - TURNS_AT),
            Ends::Mended | Ends::DragsOn => towards(WORST_IF_IT_MENDS, x / TURNS_AT),
        }
    }
}

impl IslandLife {
    /// Capsules left in the clinic's cupboard.
    pub fn clinic_capsules(&self) -> u32 {
        self.illness_model
            .clinic_capsules
            .saturating_sub(self.illness.capsules_used)
    }

    /// Whether `id` is ill and the doctor has not seen it.
    pub(super) fn needs_the_doctor(&self, id: &str) -> bool {
        self.illness.infections.get(id).is_some_and(|i| !i.seen) || self.cystitis_unseen(id)
    }

    fn course_ends(&self, id: &str, treated: bool, now_s: u64) -> Ends {
        let entity = self
            .humans
            .registry
            .get_human(id)
            .map_or(0, |h| h.profile.human_id.0 as u32);
        let u = self.rng.gen_f64_01(mk_core::rng::RngKey::new(
            mk_core::rng::SubsystemId::Humans,
            entity,
            COURSE_EPOCH,
            now_s,
        ));
        self.illness_model.ends(treated, u)
    }

    /// `dt_s` of illness: who falls ill, how ill they are, whose course is
    /// over, and who sets out for the doctor.
    pub(super) fn illness_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        self.chickenpox_step(dt_s);
        self.aches_step(dt_s)?;
        let now_s = self.sim_time_s;
        let chance = 1.0 - (-self.illness_model.onset_per_s * dt_s).exp();
        let living: Vec<(String, u32)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, HumanStatus::Alive))
            .map(|h| (h.agent_id().to_string(), h.profile.human_id.0 as u32))
            .collect();
        for (id, entity) in living {
            if !self.illness.infections.contains_key(&id) {
                let u = self.rng.gen_f64_01(mk_core::rng::RngKey::new(
                    mk_core::rng::SubsystemId::Humans,
                    entity,
                    ONSET_EPOCH,
                    now_s,
                ));
                if u < chance {
                    self.fall_ill(&id);
                }
                continue;
            }
            let infection = &self.illness.infections[&id];
            let level = self.illness_model.level(infection, now_s);
            let over = now_s as f64 >= infection.course_from_s as f64 + self.illness_model.course_s;
            match infection.ends {
                _ if !over => self.feel_ill(&id),
                Ends::Mended => {
                    self.illness.infections.remove(&id);
                    self.feel_ill(&id);
                }
                Ends::Dead => self.die_of(&id, "skin infection"),
                Ends::DragsOn => {
                    // What the capsules did not cure they will not.
                    let ends = self.course_ends(&id, false, now_s);
                    let infection = self.illness.infections.get_mut(&id).expect("ill");
                    infection.course_from_s = now_s;
                    infection.level_then = level;
                    infection.ends = ends;
                    infection.treated = false;
                    self.feel_ill(&id);
                }
            }
            if self.needs_the_doctor(&id) {
                self.seek_the_doctor(&id)?;
            }
        }
        let registry = &self.humans.registry;
        self.illness.infections.retain(|id, _| {
            registry
                .get_human(id)
                .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive))
        });
        Ok(())
    }

    pub(super) fn fall_ill(&mut self, id: &str) {
        let now_s = self.sim_time_s;
        let ends = self.course_ends(id, false, now_s);
        self.illness.infections.insert(
            id.to_string(),
            Infection {
                since_s: now_s,
                course_from_s: now_s,
                level_then: 0.0,
                ends,
                treated: false,
                seen: false,
            },
        );
        if let Some(h) = self.humans.registry.get_human_mut(id) {
            h.moved_by(feelings::FELL_ILL, 1.0);
        }
    }

    /// The body and its fever follow the worst of what they have.
    pub(super) fn feel_ill(&mut self, id: &str) {
        let now_s = self.sim_time_s;
        let model = &self.illness_model;
        let skin = self
            .illness
            .infections
            .get(id)
            .map_or(0.0, |infection| model.level(infection, now_s));
        let (pox, fever) = self
            .illness
            .chickenpox
            .cases
            .get(id)
            .map_or((0.0, 0.0), |case| model.chickenpox.level(case, now_s));
        if let Some(h) = self.humans.registry.get_human_mut(id) {
            h.body.infection = skin.max(pox);
            h.immune.inflammation = skin.max(fever);
        }
    }

    pub(super) fn die_of(&mut self, id: &str, illness: &str) {
        let tick = self.tick;
        if let Some(h) = self.humans.registry.get_human_mut(id) {
            h.body.infection = 1.0;
            h.immune.inflammation = 1.0;
            h.profile.status = HumanStatus::Dead;
            h.death_reason = Some(illness.to_string());
            crate::io::global_events::log_human_died(tick, id, h.age(), Some(illness));
        }
        self.actions.cancel_for(id);
    }

    /// Someone ill outside the town, able to pay, walks to it. The town's own
    /// people are there already, and an external agent decides for itself.
    pub(super) fn seek_the_doctor(&mut self, id: &str) -> Result<(), IslandLifeError> {
        // The doctor needs no appointment.
        if self.town_doctor().as_deref() == Some(id) {
            if self.is_in_town(id) {
                self.doctor_sees(id);
            }
            return Ok(());
        }
        let Some(town) = self.town_cell else {
            return Ok(());
        };
        let native = matches!(self.cognition_provider(id), CognitionProvider::Native);
        let grown = self.humans.registry.get_human(id).is_some_and(|h| {
            !h.circadian.asleep
                && h.development.age_years >= super::embodiment::MINIMUM_ADULT_CONSENT_AGE_YEARS
        });
        let (rows, cols) = (
            self.domain.rows(mk_island::DomainLevel::Medium),
            self.domain.cols(mk_island::DomainLevel::Medium),
        );
        let stands = self.standing_cell(id, rows, cols);
        if native
            && grown
            && stands != town
            && !self.is_on_an_errand(id)
            && !self.actions.afloat(id)
            && self.within_a_days_walk(stands, town)
            && self.can_pay_the_doctor(id)?
        {
            self.walk_to(id, stands, town)?;
        }
        Ok(())
    }

    /// The doctor sees what `id` has, and treats it if there are capsules.
    pub(super) fn doctor_sees(&mut self, id: &str) {
        self.doctor_sees_cystitis(id);
        let now_s = self.sim_time_s;
        let course = self.illness_model.course_capsules;
        let treated = self.clinic_capsules() >= course;
        let ends = treated.then(|| self.course_ends(id, true, now_s));
        let Some(infection) = self.illness.infections.get_mut(id) else {
            return;
        };
        infection.seen = true;
        // Whoever was mending anyway takes the capsules all the same, for
        // nobody can tell, but they do not make them ill for longer.
        if treated && infection.ends == Ends::Mended {
            self.illness.capsules_used += course;
            return;
        }
        if let Some(ends) = ends {
            infection.level_then = self.illness_model.level(infection, now_s);
            infection.course_from_s = now_s;
            infection.ends = ends;
            infection.treated = true;
            self.illness.capsules_used += course;
        }
    }

    pub(super) fn illness_model_from(
        library: &ReferenceLibrary,
    ) -> Result<IllnessModel, IslandLifeError> {
        IllnessModel::from_reference(library)
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))
    }

    /// The practice's doctor is hired first (`town::general_practice`). If
    /// they have left, the nurse is not the doctor for it: there is none.
    pub(super) fn town_doctor(&self) -> Option<String> {
        let practice = self.money.as_ref()?.enterprise(town::HEALTH)?;
        if practice.vacancies.iter().any(|v| v.place == 0) {
            return None;
        }
        practice
            .staff
            .iter()
            .find(|s| !s.admin)
            .map(|s| s.person.clone())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::humans::dying::{sense, Cause};
    use std::path::Path;

    fn repo(p: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(p)
    }

    pub fn canon() -> std::sync::Arc<mk_core::canon::CanonLocked> {
        std::sync::Arc::new(
            mk_core::canon::CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap(),
        )
    }

    pub fn island() -> IslandLife {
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

    /// Make `id` ill with an infection that will end as `ends`.
    fn infect(life: &mut IslandLife, id: &str, ends: Ends) {
        life.fall_ill(id);
        life.illness.infections.get_mut(id).unwrap().ends = ends;
    }

    pub fn alive(life: &IslandLife, id: &str) -> bool {
        let h = life.humans.registry.get_human(id).unwrap();
        matches!(h.profile.status, HumanStatus::Alive)
    }

    #[test]
    fn as_many_fall_ill_mend_and_die_as_the_sources_say() {
        let model = IllnessModel::from_reference(
            crate::regional::labour::LabourTable::load_default()
                .unwrap()
                .library(),
        )
        .unwrap();
        assert!((model.onset_per_s * SECONDS_PER_YEAR - 0.0246).abs() < 1e-12);
        let n = 100_000;
        let share = |treated: bool, ends: Ends| {
            (0..n)
                .filter(|i| model.ends(treated, (f64::from(*i) + 0.5) / f64::from(n)) == ends)
                .count() as f64
                / f64::from(n)
        };
        assert!((share(false, Ends::Mended) - 0.66).abs() < 1e-3);
        assert!((share(true, Ends::Mended) - 0.98).abs() < 1e-3);
        assert_eq!(share(true, Ends::Dead), 0.0);
        // Course after course, a tenth of the untreated die.
        let dead = share(false, Ends::Dead) / (1.0 - share(false, Ends::DragsOn));
        assert!((dead - 0.10).abs() < 1e-3, "{dead}");
    }

    #[test]
    fn an_infection_comes_on_and_goes_without_a_jump() {
        let life = island();
        let model = life.illness_model;
        for (ends, treated, from, last) in [
            (Ends::Mended, false, 0.0, 0.0),
            (Ends::Mended, true, 0.4, 0.0),
            (Ends::DragsOn, false, 0.0, WORST_IF_IT_MENDS),
            (Ends::Dead, false, 0.3, 1.0),
        ] {
            let infection = Infection {
                since_s: 0,
                course_from_s: 0,
                level_then: from,
                ends,
                treated,
                seen: false,
            };
            let mut level = model.level(&infection, 0);
            assert!((level - from).abs() < 1e-9);
            for hour in 1..=120 {
                let next = model.level(&infection, hour * 3_600);
                assert!((next - level).abs() < 0.02, "{ends:?} hour {hour}");
                level = next;
            }
            assert!((level - last).abs() < 1e-9, "{ends:?} {level}");
        }
    }

    #[test]
    fn the_doctor_treats_the_ill_until_the_capsules_run_out() {
        let mut life = island();
        let doctor = life.town_doctor().unwrap();
        let ill: Vec<String> = life
            .town_households()
            .values()
            .map(|members| members[0].clone())
            .filter(|id| *id != doctor)
            .take(3)
            .collect();
        assert_eq!(ill.len(), 3);
        let founder = crate::regional::economy::money::Holder::Person("Gem-D".into());
        let now = life.sim_time_s;
        for id in &ill {
            let to = crate::regional::economy::money::Holder::Person(id.clone());
            let ledger = &mut life.money.as_mut().unwrap().ledger;
            ledger
                .transfer(now, &founder, &to, 1_000_000, "gift")
                .unwrap();
            // It would kill them if nobody did anything.
            infect(&mut life, id, Ends::Dead);
        }
        assert_eq!(life.clinic_capsules(), 40);
        for _ in 0..24 * 6 {
            life.advance(3_600).unwrap();
        }
        assert_eq!(life.clinic_capsules(), 0);
        let survivors = ill.iter().filter(|id| alive(&life, id)).count();
        assert_eq!(survivors, 2, "two courses in the cupboard save two");
        let dead = ill.iter().find(|id| !alive(&life, id)).unwrap();
        let h = life.humans.registry.get_human(dead).unwrap();
        assert_eq!(h.death_reason.as_deref(), Some("skin infection"));
    }

    #[test]
    fn an_ill_founder_walks_to_the_town_and_pays_for_the_doctor() {
        let mut life = island();
        infect(&mut life, "Gem-K", Ends::Dead);
        for _ in 0..24 * 6 {
            life.advance(3_600).unwrap();
        }
        assert!(alive(&life, "Gem-K"));
        assert_eq!(life.clinic_capsules(), 20);
    }

    #[test]
    fn the_ill_have_a_fever_and_feel_it_and_a_saved_island_goes_on_the_same() {
        let mut life = island();
        life.illness.capsules_used = 40;
        infect(&mut life, "Gem-D", Ends::Dead);
        for _ in 0..84 {
            life.advance(3_600).unwrap();
        }
        let h = life.humans.registry.get_human("Gem-D").unwrap();
        assert!(
            h.body.body_temperature_c > 38.0,
            "{}",
            h.body.body_temperature_c
        );
        assert!(h.sensory.overall_pain_level > 0.5);
        assert_eq!(sense(&h.body, &h.needs).unwrap().cause, Cause::Infection);

        let json = serde_json::to_string(&life.snapshot()).unwrap();
        let mut again = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
        for _ in 0..48 {
            life.advance(3_600).unwrap();
            again.advance(3_600).unwrap();
        }
        assert!(!alive(&life, "Gem-D"));
        assert!(life.illness.infections.is_empty());
        assert_eq!(life.state_digest(), again.state_digest());
    }

    #[test]
    fn the_doctor_never_makes_an_infection_last_longer() {
        let mut life = island();
        infect(&mut life, "Gem-D", Ends::Mended);
        life.sim_time_s += 3 * 86_400;
        let before = life.illness.infections["Gem-D"].clone();
        life.doctor_sees("Gem-D");
        let after = &life.illness.infections["Gem-D"];
        assert!(after.seen);
        assert_eq!(life.clinic_capsules(), 20, "they take the capsules");
        assert_eq!(
            (after.ends, after.course_from_s),
            (before.ends, before.course_from_s)
        );
    }

    #[test]
    fn whoever_mends_has_no_fever_left() {
        let mut life = island();
        infect(&mut life, "Gem-D", Ends::Mended);
        for _ in 0..24 * 6 {
            life.advance(3_600).unwrap();
        }
        assert!(life.illness.infections.is_empty());
        let h = life.humans.registry.get_human("Gem-D").unwrap();
        assert_eq!((h.body.infection, h.immune.inflammation), (0.0, 0.0));
        // Whatever they are doing may warm them; that is not a fever.
        let from_work = h.body.heat.map_or(0.0, |heat| heat.over_c());
        let rest_c = h.body.body_temperature_c - from_work;
        assert!((rest_c - 37.0).abs() < 0.1, "{rest_c}");
    }
}
