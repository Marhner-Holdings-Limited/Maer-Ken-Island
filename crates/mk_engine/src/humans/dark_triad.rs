//! Dark Triad Snapshot - narcissism, Machiavellianism, psychopathy facets
//! and their real-time malice/vengeance expression.
//!
//! Surfaces `docs/canon/HumanReplicationSchema.js`'s `DarkTriadSchema`,
//! ported in `mk_core::human::schema` (facets as flattened `BTreeMap<String,
//! f32>`). A profile that gives its facets keeps them; everyone sampled gets
//! their own, spread as adults' answers are, and children take after their
//! parents as far as twins show (D78). Coupled to `emotion`:
//! active malice and vengeance drive track real-time hate/resentment/
//! humiliation rather than a static schema readout, gated by the
//! psychopathy `lack_of_remorse` trait (low-remorse individuals convert
//! negative emotion into malice more readily).

use mk_core::human::{BiologicalSex, HumanProfile};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarkTriadSnapshot {
    // --- narcissism facets (traits) ---
    pub narcissism_self_importance: f64,
    #[serde(default = "usual_validation_seeking")]
    pub narcissism_validation_seeking: f64,
    pub narcissism_entitlement: f64,
    pub narcissism_empathy_deficit: f64,
    #[serde(default = "usual_grandiosity")]
    pub narcissism_grandiosity: f64,

    // --- machiavellianism facets (traits) ---
    pub machiavellianism_strategic_thinking: f64,
    pub machiavellianism_manipulation_skill: f64,
    #[serde(default = "usual_opportunism")]
    pub machiavellianism_opportunism: f64,
    pub machiavellianism_emotional_detachment: f64,
    #[serde(default = "usual_goal_oriented")]
    pub machiavellianism_goal_oriented: f64,

    // --- psychopathy facets (traits) ---
    pub psychopathy_lack_of_remorse: f64,
    pub psychopathy_impulsivity: f64,
    #[serde(default = "usual_superficial_charm")]
    pub psychopathy_superficial_charm: f64,
    #[serde(default = "usual_pathological_lying")]
    pub psychopathy_pathological_lying: f64,
    pub psychopathy_callousness: f64,

    // --- combined (traits) ---
    pub overall_darkness: f64,

    // --- state (stepped) ---
    /// Real-time malicious intent, driven by current hate/anger and gated
    /// by remorse deficit (0-1).
    pub active_malice: f64,
    /// Real-time desire for revenge, driven by resentment/humiliation
    /// (0-1).
    pub vengeance_drive: f64,
    /// Whether somebody they hold a grudge against is near enough to strike.
    /// Worked out afresh before every choice, so never saved.
    #[serde(skip)]
    pub offender_in_reach: bool,
}

// What the schema's own default person has: also what people in states saved
// before these six facets existed are given.
fn usual_validation_seeking() -> f64 {
    0.3
}
fn usual_grandiosity() -> f64 {
    0.2
}
fn usual_opportunism() -> f64 {
    0.3
}
fn usual_goal_oriented() -> f64 {
    0.4
}
fn usual_superficial_charm() -> f64 {
    0.2
}
fn usual_pathological_lying() -> f64 {
    0.1
}

/// One of the three traits as adults answer for it, on the Short Dark Triad's
/// scale of 1 to 5 (Jones & Paulhus 2014, *Assessment* 21:28, study 2;
/// `dark_triad_norms` in the humans pack): mean and spread of the score of
/// men and of women, and Cronbach's alpha of its nine questions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraitNorm {
    pub men: (f64, f64),
    pub women: (f64, f64),
    pub alpha: f64,
    /// Share of the differences between people that is inherited
    /// (Veselka, Schermer & Vernon 2011, *Twin Res. Hum. Genet.* 14:158;
    /// `dark_triad_heritability`).
    pub heritability: f64,
}

pub const NARCISSISM: TraitNorm = TraitNorm {
    men: (2.96, 0.54),
    women: (2.77, 0.59),
    alpha: 0.68,
    heritability: 0.40,
};
pub const MACHIAVELLIANISM: TraitNorm = TraitNorm {
    men: (3.19, 0.57),
    women: (3.03, 0.53),
    alpha: 0.74,
    heritability: 0.01,
};
pub const PSYCHOPATHY: TraitNorm = TraitNorm {
    men: (2.38, 0.63),
    women: (2.00, 0.54),
    alpha: 0.72,
    heritability: 0.34,
};
/// How the scores go together (same source).
pub const MACHIAVELLIANISM_WITH_PSYCHOPATHY: f64 = 0.40;
pub const MACHIAVELLIANISM_WITH_NARCISSISM: f64 = 0.22;
pub const PSYCHOPATHY_WITH_NARCISSISM: f64 = 0.31;

/// Questions the test asks about each trait.
const QUESTIONS: f64 = 9.0;
/// Facets of each trait here. A facet stands for one question of the test: a
/// choice, since the test does not score facets.
const FACETS: usize = 5;

impl TraitNorm {
    /// How far answers to two questions on the trait go together.
    fn between_questions(self) -> f64 {
        self.alpha / (QUESTIONS - (QUESTIONS - 1.0) * self.alpha)
    }

    /// Mean and spread of one facet (0-1) among people of this sex.
    fn facet(self, sex: BiologicalSex) -> (f64, f64) {
        let (mean, spread) = match sex {
            BiologicalSex::Male => self.men,
            BiologicalSex::Female => self.women,
            BiologicalSex::Neutral => (
                (self.men.0 + self.women.0) / 2.0,
                (self.men.1 + self.women.1) / 2.0,
            ),
        };
        // The score is the mean of its questions, so they spread wider.
        let r = self.between_questions();
        let of_score = ((1.0 + (QUESTIONS - 1.0) * r) / QUESTIONS).sqrt();
        ((mean - 1.0) / 4.0, spread / of_score / 4.0)
    }
}

/// The `n`th standard normal draw that belongs to `agent_id` alone.
fn drawn(agent_id: &str, n: u32) -> f64 {
    let digest = blake3::hash(format!("human-dark-traits:{agent_id}:{n}").as_bytes());
    let even = |at: usize| {
        let bits = u64::from_le_bytes(digest.as_bytes()[at..at + 8].try_into().expect("8 bytes"));
        (bits as f64 + 1.0) / (u64::MAX as f64 + 2.0)
    };
    (-2.0 * even(0).min(1.0).ln()).sqrt() * (std::f64::consts::TAU * even(8)).cos()
}

type Facet<'a> = (&'static str, &'a mut f64);

impl DarkTriadSnapshot {
    fn narcissism_mut(&mut self) -> [Facet<'_>; FACETS] {
        [
            ("self_importance", &mut self.narcissism_self_importance),
            (
                "validation_seeking",
                &mut self.narcissism_validation_seeking,
            ),
            ("entitlement", &mut self.narcissism_entitlement),
            ("empathy_deficit", &mut self.narcissism_empathy_deficit),
            ("grandiosity", &mut self.narcissism_grandiosity),
        ]
    }

    fn machiavellianism_mut(&mut self) -> [Facet<'_>; FACETS] {
        [
            (
                "strategic_thinking",
                &mut self.machiavellianism_strategic_thinking,
            ),
            (
                "manipulation_skill",
                &mut self.machiavellianism_manipulation_skill,
            ),
            ("opportunism", &mut self.machiavellianism_opportunism),
            (
                "emotional_detachment",
                &mut self.machiavellianism_emotional_detachment,
            ),
            ("goal_oriented", &mut self.machiavellianism_goal_oriented),
        ]
    }

    fn psychopathy_mut(&mut self) -> [Facet<'_>; FACETS] {
        [
            ("lack_of_remorse", &mut self.psychopathy_lack_of_remorse),
            ("impulsivity", &mut self.psychopathy_impulsivity),
            ("superficial_charm", &mut self.psychopathy_superficial_charm),
            (
                "pathological_lying",
                &mut self.psychopathy_pathological_lying,
            ),
            ("callousness", &mut self.psychopathy_callousness),
        ]
    }

    /// All 15 facets by name, five to a trait: narcissism, Machiavellianism,
    /// then psychopathy.
    pub fn facets(&self) -> [(&'static str, f64); 3 * FACETS] {
        let mut copy = self.clone();
        let mut all = [("", 0.0); 3 * FACETS];
        for (n, facet) in copy.narcissism_mut().into_iter().enumerate() {
            all[n] = (facet.0, *facet.1);
        }
        for (n, facet) in copy.machiavellianism_mut().into_iter().enumerate() {
            all[FACETS + n] = (facet.0, *facet.1);
        }
        for (n, facet) in copy.psychopathy_mut().into_iter().enumerate() {
            all[2 * FACETS + n] = (facet.0, *facet.1);
        }
        all
    }

    fn set_overall_darkness(&mut self) {
        let facets = self.facets();
        self.overall_darkness =
            facets.iter().map(|(_, level)| level).sum::<f64>() / facets.len() as f64;
    }

    pub fn from_profile(profile: &HumanProfile) -> Self {
        let Some(schema) = profile.canonical_schema() else {
            return Self::defaults();
        };
        let d = &schema.dark_triad;
        let mut snapshot = Self {
            overall_darkness: nonzero_or(d.overall_darkness, 0.25),
            active_malice: nonzero_or(d.active_malice, 0.0),
            vengeance_drive: nonzero_or(d.vengeance_drive, 0.0),
            ..Self::defaults()
        };
        let authored = |values: &std::collections::BTreeMap<String, f32>,
                        facets: [Facet<'_>; FACETS]| {
            for (name, facet) in facets {
                if let Some(value) = values.get(name).filter(|v| **v != 0.0) {
                    *facet = f64::from(*value);
                }
            }
        };
        authored(&d.narcissism.values, snapshot.narcissism_mut());
        authored(&d.machiavellianism.values, snapshot.machiavellianism_mut());
        authored(&d.psychopathy.values, snapshot.psychopathy_mut());
        snapshot
    }

    /// The traits of somebody of this sex, as different from other people's as
    /// real people's are. The draws are keyed by `agent_id` alone, so the same
    /// person always has the same ones and nobody else's draws move.
    pub fn sampled(agent_id: &str, sex: BiologicalSex) -> Self {
        // The scores as measured hide how closely the traits themselves go
        // together, since each score carries error (Spearman's correction).
        let between =
            |observed: f64, a: TraitNorm, b: TraitNorm| observed / (a.alpha * b.alpha).sqrt();
        let mach_psych = between(
            MACHIAVELLIANISM_WITH_PSYCHOPATHY,
            MACHIAVELLIANISM,
            PSYCHOPATHY,
        );
        let mach_narc = between(
            MACHIAVELLIANISM_WITH_NARCISSISM,
            MACHIAVELLIANISM,
            NARCISSISM,
        );
        let psych_narc = between(PSYCHOPATHY_WITH_NARCISSISM, PSYCHOPATHY, NARCISSISM);
        let own = |n: u32| drawn(agent_id, n);
        let machiavellianism = own(0);
        let psych_own = (1.0 - mach_psych * mach_psych).sqrt();
        let psychopathy = mach_psych * machiavellianism + psych_own * own(1);
        let shared = (psych_narc - mach_psych * mach_narc) / psych_own;
        let narcissism = mach_narc * machiavellianism
            + shared * own(1)
            + (1.0 - mach_narc * mach_narc - shared * shared).sqrt() * own(2);

        let mut snapshot = Self::defaults();
        let answer = |norm: TraitNorm, level: f64, first: u32, facets: [Facet<'_>; FACETS]| {
            let (mean, spread) = norm.facet(sex);
            let shared = norm.between_questions();
            for (n, (_, facet)) in (first..).zip(facets) {
                let z = shared.sqrt() * level + (1.0 - shared).sqrt() * own(n);
                *facet = (mean + spread * z).clamp(0.0, 1.0);
            }
        };
        answer(NARCISSISM, narcissism, 3, snapshot.narcissism_mut());
        answer(
            MACHIAVELLIANISM,
            machiavellianism,
            8,
            snapshot.machiavellianism_mut(),
        );
        answer(PSYCHOPATHY, psychopathy, 13, snapshot.psychopathy_mut());
        snapshot.set_overall_darkness();
        snapshot
    }

    /// The traits of the child `agent_id`: as far from the average as their
    /// parents are on average, times the share that is inherited, and the
    /// rest their own.
    pub fn inherited(
        agent_id: &str,
        sex: BiologicalSex,
        parents: [(&Self, BiologicalSex); 2],
    ) -> Self {
        let mut child = Self::sampled(agent_id, sex);
        let own = child.facets();
        let theirs = parents.map(|(parent, _)| parent.facets());
        let pass_on = |norm: TraitNorm, first: usize, facets: [Facet<'_>; FACETS]| {
            let (mean, spread) = norm.facet(sex);
            for (n, (_, facet)) in (first..).zip(facets) {
                let of_parents = [0, 1]
                    .map(|p| {
                        let (mean, spread) = norm.facet(parents[p].1);
                        (theirs[p][n].1 - mean) / spread
                    })
                    .iter()
                    .sum::<f64>()
                    / 2.0;
                let inherited = norm.heritability * of_parents;
                // Two unrelated parents' average differs half as much as
                // people do, so this keeps the children as varied as they are.
                let rest = (1.0 - norm.heritability * norm.heritability / 2.0).sqrt();
                let z = inherited + rest * (own[n].1 - mean) / spread;
                *facet = (mean + spread * z).clamp(0.0, 1.0);
            }
        };
        pass_on(NARCISSISM, 0, child.narcissism_mut());
        pass_on(MACHIAVELLIANISM, FACETS, child.machiavellianism_mut());
        pass_on(PSYCHOPATHY, 2 * FACETS, child.psychopathy_mut());
        child.set_overall_darkness();
        child
    }

    /// Couple malice/vengeance expression to real-time emotional state
    /// instead of a static schema readout.
    pub fn step(&self, emotion: &super::emotion::EmotionSnapshot) -> Self {
        // Guilt at what they have done holds back those who can feel it.
        let held_back = emotion.current.guilt.max(emotion.current.shame)
            * (1.0 - self.psychopathy_lack_of_remorse);
        let hostile_signal =
            (emotion.current.hate * 0.5 + emotion.current.anger * 0.5).clamp(0.0, 1.0);
        let active_malice =
            (hostile_signal * self.psychopathy_lack_of_remorse * (1.0 - held_back)).clamp(0.0, 1.0);

        let grievance_signal =
            (emotion.current.resentment * 0.6 + emotion.current.humiliation * 0.4).clamp(0.0, 1.0);
        let vengeance_drive =
            (grievance_signal * (0.3 + self.overall_darkness * 0.7) * (1.0 - held_back))
                .clamp(0.0, 1.0);

        Self {
            active_malice,
            vengeance_drive,
            ..self.clone()
        }
    }

    /// Their wish for revenge on somebody they could strike now. Revenge has
    /// an object: with nobody they hold a grudge against in reach there is
    /// nobody to take it on, while malice will do with anyone.
    pub fn revenge_in_reach(&self) -> f64 {
        if self.offender_in_reach {
            self.vengeance_drive
        } else {
            0.0
        }
    }

    fn defaults() -> Self {
        Self {
            narcissism_self_importance: 0.3,
            narcissism_validation_seeking: usual_validation_seeking(),
            narcissism_entitlement: 0.3,
            narcissism_empathy_deficit: 0.2,
            narcissism_grandiosity: usual_grandiosity(),
            machiavellianism_strategic_thinking: 0.4,
            machiavellianism_manipulation_skill: 0.2,
            machiavellianism_opportunism: usual_opportunism(),
            machiavellianism_emotional_detachment: 0.3,
            machiavellianism_goal_oriented: usual_goal_oriented(),
            psychopathy_lack_of_remorse: 0.2,
            psychopathy_impulsivity: 0.3,
            psychopathy_superficial_charm: usual_superficial_charm(),
            psychopathy_pathological_lying: usual_pathological_lying(),
            psychopathy_callousness: 0.2,
            overall_darkness: 0.25,
            active_malice: 0.0,
            vengeance_drive: 0.0,
            offender_in_reach: false,
        }
    }
}

fn nonzero_or(value: f32, default: f64) -> f64 {
    if value == 0.0 {
        default
    } else {
        value as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::humans::emotion::EmotionSnapshot;
    use mk_core::human::{HumanId, HumanSchema};

    fn profile() -> HumanProfile {
        let schema = HumanSchema::canonical_minimal("dark_triad_test");
        HumanProfile::from_canonical_schema(HumanId::new(1), schema)
    }

    #[test]
    fn from_profile_uses_sane_defaults() {
        let snapshot = DarkTriadSnapshot::from_profile(&profile());
        assert!(snapshot.overall_darkness > 0.0);
        assert!(snapshot.psychopathy_lack_of_remorse >= 0.0);
    }

    #[test]
    fn hostile_emotion_raises_active_malice_when_remorse_deficient() {
        let mut snapshot = DarkTriadSnapshot::from_profile(&profile());
        snapshot.psychopathy_lack_of_remorse = 1.0;

        let mut hostile_emotion = EmotionSnapshot::from_profile(&profile());
        hostile_emotion.current.hate = 1.0;
        hostile_emotion.current.anger = 1.0;

        let calm_emotion = EmotionSnapshot::from_profile(&profile());

        let stepped_hostile = snapshot.step(&hostile_emotion);
        let stepped_calm = snapshot.step(&calm_emotion);

        assert!(stepped_hostile.active_malice >= stepped_calm.active_malice);
    }

    #[test]
    fn remorse_gates_malice_expression() {
        let mut remorseful = DarkTriadSnapshot::from_profile(&profile());
        remorseful.psychopathy_lack_of_remorse = 0.0;
        let mut remorseless = DarkTriadSnapshot::from_profile(&profile());
        remorseless.psychopathy_lack_of_remorse = 1.0;

        let mut hostile_emotion = EmotionSnapshot::from_profile(&profile());
        hostile_emotion.current.hate = 1.0;
        hostile_emotion.current.anger = 1.0;

        let stepped_remorseful = remorseful.step(&hostile_emotion);
        let stepped_remorseless = remorseless.step(&hostile_emotion);

        assert!(stepped_remorseful.active_malice <= stepped_remorseless.active_malice);
    }

    fn mean_and_spread(values: &[f64]) -> (f64, f64) {
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64;
        (mean, variance.sqrt())
    }

    fn correlation(a: &[f64], b: &[f64]) -> f64 {
        let ((mean_a, spread_a), (mean_b, spread_b)) = (mean_and_spread(a), mean_and_spread(b));
        let together: f64 = a
            .iter()
            .zip(b)
            .map(|(a, b)| (a - mean_a) * (b - mean_b))
            .sum();
        together / a.len() as f64 / spread_a / spread_b
    }

    #[test]
    fn people_differ_as_much_as_the_test_found() {
        for (sex, of) in [
            (
                BiologicalSex::Male,
                (|n: TraitNorm| n.men) as fn(TraitNorm) -> (f64, f64),
            ),
            (BiologicalSex::Female, |n: TraitNorm| n.women),
        ] {
            let people: Vec<_> = (0..4_000)
                .map(|n| DarkTriadSnapshot::sampled(&format!("person-{n}"), sex).facets())
                .collect();
            let score = |first: usize| -> Vec<f64> {
                people
                    .iter()
                    .map(|f| f[first..first + FACETS].iter().map(|(_, v)| v).sum::<f64>() / 5.0)
                    .collect()
            };
            let scores = [score(0), score(FACETS), score(2 * FACETS)];
            for (norm, found) in [NARCISSISM, MACHIAVELLIANISM, PSYCHOPATHY]
                .iter()
                .zip(&scores)
            {
                let (mean, _) = mean_and_spread(found);
                // Nobody scores below the bottom of the scale, which lifts the
                // lowest trait's mean a little.
                assert!((mean - (of(*norm).0 - 1.0) / 4.0).abs() < 0.03, "{mean}");
            }
            // Five questions tell the traits apart less well than nine do, so
            // the scores go together a little less than the test's own.
            assert!((0.2..0.4).contains(&correlation(&scores[1], &scores[2])));
            assert!((0.08..0.22).contains(&correlation(&scores[0], &scores[1])));
        }
        let one = |id: &str| DarkTriadSnapshot::sampled(id, BiologicalSex::Male).facets();
        assert_eq!(one("a"), one("a"));
        assert_ne!(one("a"), one("b"));
    }

    #[test]
    fn children_take_after_their_parents_as_far_as_twins_show() {
        let (mut parents, mut children) = ([vec![], vec![]], [vec![], vec![]]);
        let mut varied = vec![];
        for n in 0..6_000 {
            let mother = DarkTriadSnapshot::sampled(&format!("m{n}"), BiologicalSex::Female);
            let father = DarkTriadSnapshot::sampled(&format!("f{n}"), BiologicalSex::Male);
            let child = DarkTriadSnapshot::inherited(
                &format!("c{n}"),
                BiologicalSex::Female,
                [
                    (&mother, BiologicalSex::Female),
                    (&father, BiologicalSex::Male),
                ],
            );
            for (n, facet) in [(0, 2), (1, FACETS)] {
                parents[n].push((mother.facets()[facet].1 + father.facets()[facet].1) / 2.0);
                children[n].push(child.facets()[facet].1);
            }
            varied.push(mother.facets()[2].1);
        }
        // Correlation with the parents' average is heritability over root two.
        let entitlement = correlation(&parents[0], &children[0]);
        assert!(
            (entitlement - 0.40 / 2f64.sqrt()).abs() < 0.05,
            "{entitlement}"
        );
        assert!(correlation(&parents[1], &children[1]).abs() < 0.05);
        let (mothers, theirs) = (mean_and_spread(&varied), mean_and_spread(&children[0]));
        assert!((mothers.1 - theirs.1).abs() < 0.02, "as varied as before");
    }

    #[test]
    fn guilt_holds_back_those_who_can_feel_it() {
        let mut after_a_blow = EmotionSnapshot::from_profile(&profile());
        (after_a_blow.current.hate, after_a_blow.current.anger) = (0.8, 0.8);
        let before = after_a_blow.clone();
        after_a_blow.current.guilt = 0.8;
        let mut person = DarkTriadSnapshot::from_profile(&profile());
        person.psychopathy_lack_of_remorse = 0.3;
        assert!(
            person.step(&after_a_blow).active_malice < 0.6 * person.step(&before).active_malice
        );
        person.psychopathy_lack_of_remorse = 1.0;
        assert_eq!(
            person.step(&after_a_blow).active_malice,
            person.step(&before).active_malice
        );
    }

    #[test]
    fn states_saved_before_every_facet_existed_still_load() {
        let mut old = serde_json::to_value(DarkTriadSnapshot::from_profile(&profile())).unwrap();
        let fields = old.as_object_mut().unwrap();
        for gone in [
            "narcissism_validation_seeking",
            "narcissism_grandiosity",
            "machiavellianism_opportunism",
            "machiavellianism_goal_oriented",
            "psychopathy_superficial_charm",
            "psychopathy_pathological_lying",
        ] {
            fields.remove(gone).unwrap();
        }
        let old: DarkTriadSnapshot = serde_json::from_value(old).unwrap();
        assert_eq!(old.facets(), DarkTriadSnapshot::defaults().facets());
    }
}
