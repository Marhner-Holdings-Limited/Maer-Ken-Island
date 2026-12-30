//! What somebody is like: how it comes from their parents, and how it
//! changes with age.
//!
//! The nine traits of the temperament matrix are where somebody stands now.
//! Three things move them:
//!
//! - **Birth.** A child is as far from the average as its parents are on
//!   average, times the share of personality that is inherited; the rest is
//!   its own.
//! - **Growing up and growing old.** The average person grows more
//!   conscientious and kinder into their twenties, steadier all their life,
//!   and less outgoing and less curious as they age.
//! - **Living.** Part of what somebody is like now is passing. It wears off
//!   over years and something else takes its place, so people change places
//!   with each other, but only so far.
//!
//! The changes are made at each birthday: a minute's worth is too small for
//! the traits' numbers to hold.
//!
//! Figures: `fixtures/reference/humans/character.json`.

use mk_core::human::{HumanProfile, TemperamentMatrix};
use serde::{Deserialize, Serialize};

const TRAITS: usize = 9;

/// How far the average person has moved since birth, in one adult's spread,
/// by age: extraversion, agreeableness, conscientiousness, emotional
/// stability and openness (Bleidorn et al. 2022, Figure 5).
const CHANGE: [(f64, [f64; 5]); 12] = [
    (0.0, [0.02, 0.1, 0.29, 0.01, -0.07]),
    (4.24, [0.01, 0.14, 0.41, 0.01, -0.11]),
    (8.48, [-0.03, 0.12, 0.37, 0.02, -0.13]),
    (12.72, [-0.05, 0.14, 0.35, 0.07, -0.1]),
    (16.96, [-0.04, 0.25, 0.44, 0.18, 0.01]),
    (21.2, [-0.03, 0.4, 0.61, 0.31, 0.12]),
    (30.0, [-0.18, 0.42, 0.78, 0.41, 0.03]),
    (40.0, [-0.32, 0.42, 0.88, 0.55, -0.09]),
    (50.0, [-0.45, 0.4, 0.89, 0.72, -0.23]),
    (60.0, [-0.54, 0.36, 0.81, 0.9, -0.4]),
    (70.0, [-0.62, 0.29, 0.63, 1.11, -0.6]),
    (80.0, [-0.67, 0.2, 0.36, 1.35, -0.82]),
];

/// Which of [`CHANGE`]'s columns each trait follows. Empathy stands for
/// agreeableness. The study has nothing on how the other four change, so
/// their average stays where it is.
const FOLLOWS: [Option<usize>; TRAITS] = [
    Some(0),
    None,
    Some(3),
    Some(1),
    None,
    None,
    None,
    Some(2),
    Some(4),
];

/// The age people are sampled at the average of. A choice: the middle of
/// adult life.
const SAMPLED_AT_YEARS: f64 = 40.0;

/// Each trait's average and spread among people sampled by
/// `HumanSchema::sample_individual`, in the matrix's order.
const NORMS: [(f64, f64); TRAITS] = [
    (0.427, 0.110),
    (0.422, 0.103),
    (0.425, 0.103),
    (0.425, 0.095),
    (0.451, 0.131),
    (0.499, 0.101),
    (0.446, 0.133),
    (0.426, 0.114),
    (0.427, 0.108),
];

/// Lasting and passing parts of the correlation of a trait with itself years
/// later, and how fast the passing part wears off (per year). What is missing
/// from their sum is the error of asking the same person twice (Bleidorn et
/// al. 2022, Table 6).
const LASTING: f64 = 0.590;
const PASSING: f64 = 0.320;
const WEARS_OFF_PER_YEAR: f64 = 0.121;
/// Share of the differences between people that is passing.
const PASSING_SHARE: f64 = PASSING / (LASTING + PASSING);

/// Share of the differences between people that is inherited (Vukasovic and
/// Bratko 2015, over all traits).
const HERITABILITY: f64 = 0.40;

/// The part of somebody's traits that is passing, in one adult's spread.
/// Nothing for the founders, whose traits are who they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Character {
    pub passing: [f64; TRAITS],
}

fn values(t: &TemperamentMatrix) -> [f32; TRAITS] {
    [
        t.introversion_extroversion,
        t.emotional_intensity,
        t.emotional_stability,
        t.empathy,
        t.assertiveness,
        t.sensitivity_to_environment,
        t.adaptability,
        t.conscientiousness,
        t.openness_to_experience,
    ]
}

/// Set the traits, in the profile and in the schema it came from.
fn set(profile: &mut HumanProfile, v: [f64; TRAITS]) {
    let v = v.map(|v| v.clamp(0.0, 1.0) as f32);
    profile.temperament_matrix =
        TemperamentMatrix::with_values(v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8]);
    if let Some(schema) = profile.canonical_schema.as_mut() {
        let t = &mut schema.temperament_matrix;
        t.introversion_extroversion = v[0];
        t.emotional_intensity = v[1];
        t.emotional_stability = v[2];
        t.empathy = v[3];
        t.assertiveness = v[4];
        t.sensitivity_to_environment = v[5];
        t.adaptability = v[6];
        t.conscientiousness = v[7];
        t.openness_to_experience = v[8];
    }
}

/// How far the average person has moved on trait `n` since birth.
fn change(n: usize, age_years: f64) -> f64 {
    let Some(column) = FOLLOWS[n] else {
        return 0.0;
    };
    let age = age_years.max(0.0);
    for pair in CHANGE.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        if age <= to {
            return a[column] + (b[column] - a[column]) * (age - from) / (to - from);
        }
    }
    CHANGE[CHANGE.len() - 1].1[column]
}

/// The average of trait `n` at `age_years`.
fn average(n: usize, age_years: f64) -> f64 {
    let (mean, spread) = NORMS[n];
    mean + spread * (change(n, age_years) - change(n, SAMPLED_AT_YEARS))
}

/// How far from the average for their age somebody's traits are, in one
/// adult's spread.
fn standing(profile: &HumanProfile, age_years: f64) -> [f64; TRAITS] {
    let v = values(&profile.temperament_matrix);
    std::array::from_fn(|n| (f64::from(v[n]) - average(n, age_years)) / NORMS[n].1)
}

/// A draw from the standard normal distribution.
fn normal(draw: &mut impl FnMut() -> f64) -> f64 {
    super::lifecycle::standard_normal_quantile(draw())
}

impl Character {
    /// Whether nothing about them is passing.
    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }

    /// Somebody just sampled as the average age, moved to what they would be
    /// like at `age_years`. `draw` gives uniform draws from 0 to 1.
    pub fn sampled(
        profile: &mut HumanProfile,
        age_years: f64,
        mut draw: impl FnMut() -> f64,
    ) -> Self {
        let from_average = standing(profile, SAMPLED_AT_YEARS);
        set(
            profile,
            std::array::from_fn(|n| average(n, age_years) + NORMS[n].1 * from_average[n]),
        );
        // How much of where they stand is passing, given where they stand.
        let own = (PASSING_SHARE * (1.0 - PASSING_SHARE)).sqrt();
        Self {
            passing: from_average.map(|z| PASSING_SHARE * z + own * normal(&mut draw)),
        }
    }

    /// The newborn child of two parents, given as their profiles and ages.
    pub fn inherited(
        child: &mut HumanProfile,
        parents: [(&HumanProfile, f64); 2],
        mut draw: impl FnMut() -> f64,
    ) -> Self {
        let parents = parents.map(|(profile, age_years)| standing(profile, age_years));
        // Two unrelated parents' average differs half as much as people do,
        // so this keeps the children as varied as they are.
        let lasting = (1.0 - PASSING_SHARE - HERITABILITY.powi(2) / 2.0).sqrt();
        let mut character = Self::default();
        let mut born = [0.0; TRAITS];
        for n in 0..TRAITS {
            let passing = PASSING_SHARE.sqrt() * normal(&mut draw);
            character.passing[n] = passing;
            let z = HERITABILITY * (parents[0][n] + parents[1][n]) / 2.0
                + lasting * normal(&mut draw)
                + passing;
            born[n] = average(n, 0.0) + NORMS[n].1 * z;
        }
        set(child, born);
        character
    }

    /// Move somebody's traits on for each birthday between two ages. Whether
    /// there was one.
    pub fn grow_older(
        &mut self,
        profile: &mut HumanProfile,
        from_years: f64,
        to_years: f64,
        mut draw: impl FnMut() -> f64,
    ) -> bool {
        let (from, to) = (from_years.max(0.0).floor(), to_years.max(0.0).floor());
        if to <= from {
            return false;
        }
        let mut v = values(&profile.temperament_matrix).map(f64::from);
        let kept = (-WEARS_OFF_PER_YEAR * (to - from)).exp();
        let new = (PASSING_SHARE * (1.0 - kept * kept)).sqrt();
        for (n, v) in v.iter_mut().enumerate() {
            let passing = kept * self.passing[n] + new * normal(&mut draw);
            *v += NORMS[n].1 * (change(n, to) - change(n, from) + passing - self.passing[n]);
            self.passing[n] = passing;
        }
        set(profile, v);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::humans::HumanBeing;
    use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};
    use mk_core::human::BiologicalSex;
    use mk_core::rng::{RngKey, RngRegistry, SubsystemId};

    const PEOPLE: u64 = 2_000;

    fn draws(of: u64) -> impl FnMut() -> f64 {
        let rng = RngRegistry::new([9; 32]);
        let mut n = 0;
        move || {
            n += 1;
            rng.gen_f64_01(RngKey::new(SubsystemId::Humans, n, 0, of))
        }
    }

    /// Somebody sampled from the genome and the stars, before their age and
    /// what is passing are counted.
    fn person(n: u64) -> HumanProfile {
        use chrono::TimeZone;
        use rand::SeedableRng;
        let mut rng = rand::rngs::StdRng::seed_from_u64(n);
        let birth = chrono::Utc.timestamp_opt(700_000_000 + n as i64 * 777_777, 0);
        let schema = mk_core::human::HumanSchema::sample_individual(
            format!("person-{n}"),
            mk_core::human::schema::BiologicalSexSchema::Female,
            birth.unwrap(),
            mk_core::human::astrology::GeoCoordinates {
                latitude: -41.0,
                longitude: 174.0,
            },
            "here",
            &mut rng,
        )
        .unwrap();
        HumanProfile::from_canonical_schema(mk_core::human::HumanId::new(n), schema)
    }

    fn sampled(n: u64, age: f64) -> (HumanProfile, Character) {
        let mut profile = person(n);
        let character = Character::sampled(&mut profile, age, draws(n));
        (profile, character)
    }

    fn mean_and_spread(v: &[f64]) -> (f64, f64) {
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        let variance = v.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / v.len() as f64;
        (mean, variance.sqrt())
    }

    fn correlation(a: &[f64], b: &[f64]) -> f64 {
        let ((ma, sa), (mb, sb)) = (mean_and_spread(a), mean_and_spread(b));
        let both: f64 = a.iter().zip(b).map(|(a, b)| (a - ma) * (b - mb)).sum();
        both / a.len() as f64 / (sa * sb)
    }

    #[test]
    fn the_figures_are_the_packs() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let item = |key: &str| library.item(ReferenceDomain::Humans, key).unwrap();
        let moved = item("personality_change_with_age").table().unwrap();
        let columns = [
            "extraversion",
            "agreeableness",
            "conscientiousness",
            "emotional_stability",
            "openness",
        ];
        for (age, row) in CHANGE {
            for (column, d) in columns.iter().zip(row) {
                assert_eq!(moved.get(&format!("{age}"), column), Some(d));
            }
        }
        let stability = item("personality_stability").table().unwrap();
        for (column, value) in [
            ("lasting", LASTING),
            ("passing", PASSING),
            ("rate_per_year", WEARS_OFF_PER_YEAR),
        ] {
            assert_eq!(stability.get("adults", column), Some(value));
        }
        assert_eq!(item("personality_heritability").point(), Some(HERITABILITY));
    }

    #[test]
    fn the_norms_are_those_of_the_people_sampled() {
        let people: Vec<_> = (0..PEOPLE)
            .map(|n| values(&person(n).temperament_matrix).map(f64::from))
            .collect();
        for (n, norm) in NORMS.iter().enumerate() {
            let (mean, spread) = mean_and_spread(&people.iter().map(|v| v[n]).collect::<Vec<_>>());
            assert!(
                (mean - norm.0).abs() < 0.01 && (spread - norm.1).abs() < 0.01,
                "trait {n}: {mean:.3} and {spread:.3}, not {norm:?}"
            );
        }
    }

    #[test]
    fn people_grow_steadier_and_less_outgoing_with_age() {
        let stood = |age: f64, n: usize| {
            let v: Vec<f64> = (0..PEOPLE)
                .map(|p| {
                    let (mut profile, mut character) = sampled(p, 20.0);
                    character.grow_older(&mut profile, 20.0, age, draws(p + PEOPLE));
                    f64::from(values(&profile.temperament_matrix)[n])
                })
                .collect();
            mean_and_spread(&v)
        };
        for (n, column) in FOLLOWS.iter().enumerate() {
            let ((young, spread), (old, spread_old)) = (stood(20.0, n), stood(70.0, n));
            let expected = change(n, 70.0) - change(n, 20.0);
            let moved = (old - young) / NORMS[n].1;
            assert!(
                (moved - expected).abs() < 0.12,
                "{n}: {moved} for {expected}"
            );
            assert!(column.is_some() || expected == 0.0);
            // They change places, and stay as different from each other.
            assert!(
                (spread_old / spread - 1.0).abs() < 0.08,
                "{spread} {spread_old}"
            );
        }
    }

    #[test]
    fn people_stay_as_like_themselves_as_real_people_do() {
        for years in [1.0, 10.0, 40.0] {
            let (mut before, mut after) = (Vec::new(), Vec::new());
            for p in 0..PEOPLE {
                let (mut profile, mut character) = sampled(p, 30.0);
                before.push(standing(&profile, 30.0)[4]);
                let mut draw = draws(p + PEOPLE);
                for year in 0..years as u32 {
                    let age = 30.0 + f64::from(year);
                    assert!(character.grow_older(&mut profile, age, age + 1.0, &mut draw));
                }
                after.push(standing(&profile, 30.0 + years)[4]);
            }
            let expected =
                (LASTING + PASSING * (-WEARS_OFF_PER_YEAR * years).exp()) / (LASTING + PASSING);
            let r = correlation(&before, &after);
            assert!(
                (r - expected).abs() < 0.04,
                "{years} years: {r}, not {expected}"
            );
        }
    }

    #[test]
    fn children_take_after_their_parents_as_real_ones_do() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let measured = library
            .item(
                ReferenceDomain::Humans,
                "personality_parent_child_correlation",
            )
            .and_then(|i| i.point())
            .unwrap();
        let (mut mothers, mut children) = (Vec::new(), Vec::new());
        for n in 0..PEOPLE {
            let (mother, _) = sampled(n, 30.0);
            let (father, _) = sampled(n + PEOPLE, 35.0);
            let mut child = person(n + 2 * PEOPLE);
            let mut draw = draws(n + 3 * PEOPLE);
            let mut character =
                Character::inherited(&mut child, [(&mother, 30.0), (&father, 35.0)], &mut draw);
            character.grow_older(&mut child, 0.0, 25.0, &mut draw);
            mothers.push(standing(&mother, 30.0));
            children.push(standing(&child, 25.0));
        }
        let mut r = 0.0;
        for n in 0..TRAITS {
            let of = |v: &[[f64; TRAITS]]| v.iter().map(|v| v[n]).collect::<Vec<_>>();
            r += correlation(&of(&mothers), &of(&children)) / TRAITS as f64;
            let (_, spread) = mean_and_spread(&of(&children));
            assert!((spread - 1.0).abs() < 0.08, "trait {n}: {spread}");
        }
        assert!((r - measured).abs() < 0.03, "{r}, not {measured}");
    }

    #[test]
    fn nothing_changes_between_birthdays_and_old_saves_still_load() {
        let mut human = HumanBeing::new("someone".to_string(), BiologicalSex::Female);
        let before = human.profile.temperament_matrix;
        let moved = human
            .character
            .grow_older(&mut human.profile, 30.2, 30.9, || unreachable!());
        assert!(!moved && human.profile.temperament_matrix == before);

        let founder = HumanBeing::gem_d_founder();
        assert_eq!(founder.character, Character::default());
        let saved = serde_json::to_value(&founder).unwrap();
        assert!(saved.get("character").is_none());
        let loaded: HumanBeing = serde_json::from_value(saved).unwrap();
        assert_eq!(loaded.character, Character::default());
    }
}
