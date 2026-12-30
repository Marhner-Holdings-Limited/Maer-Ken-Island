//! Body growth from birth to adulthood.
//!
//! A person's sampled body is their *adult* body. Growth is expressed as the
//! fraction of that adult size reached at each age, taken from the WHO
//! median length/height-for-age and weight-for-age tables
//! (`fixtures/reference/humans/life_history.json`, WHO 2006/2007), and applied
//! as a ratio from one age to the next, so no extra state is stored and an
//! adult (age 18 or more, fraction exactly 1) is never changed.
//!
//! Limits: medians only, so no individual growth spurts or catch-up growth;
//! weight past 5 years follows height with a fitted power law (the pack's
//! weight table ends at 5 years); the adult reference weights are derived
//! from the 18-year median BMI (about 20.5 boys, 20.4 girls) and height.

use mk_core::human::BiologicalSex;

/// Age at which the sampled adult size is reached.
pub const ADULT_AGE_YEARS: f64 = 18.0;

/// (age in years, median height in cm): WHO 2006 / 2007.
const HEIGHT_BOYS: [(f64, f64); 6] = [
    (0.0, 49.9),
    (1.0, 75.7),
    (2.0, 87.8),
    (5.0, 110.0),
    (10.0, 137.8),
    (18.0, 176.1),
];
const HEIGHT_GIRLS: [(f64, f64); 6] = [
    (0.0, 49.1),
    (1.0, 74.0),
    (2.0, 86.4),
    (5.0, 109.4),
    (10.0, 138.6),
    (18.0, 163.1),
];
/// (age in years, median weight in kg), birth to 5 years: WHO 2006.
const WEIGHT_BOYS: [(f64, f64); 4] = [(0.0, 3.3), (1.0, 9.6), (2.0, 12.2), (5.0, 18.3)];
const WEIGHT_GIRLS: [(f64, f64); 4] = [(0.0, 3.2), (1.0, 8.9), (2.0, 11.5), (5.0, 18.2)];
/// Adult reference weight: median BMI at 18 years times the 18-year height squared.
const ADULT_WEIGHT_BOYS_KG: f64 = 20.5 * 1.761 * 1.761;
const ADULT_WEIGHT_GIRLS_KG: f64 = 20.4 * 1.631 * 1.631;

fn interpolate(table: &[(f64, f64)], age: f64) -> f64 {
    let age = age.max(table[0].0);
    for pair in table.windows(2) {
        let ((a0, v0), (a1, v1)) = (pair[0], pair[1]);
        if age <= a1 {
            return v0 + (v1 - v0) * (age - a0) / (a1 - a0);
        }
    }
    table[table.len() - 1].1
}

/// One sex's growth tables.
struct Tables {
    height: &'static [(f64, f64)],
    weight: &'static [(f64, f64)],
    adult_weight_kg: f64,
}

fn tables(sex: BiologicalSex) -> Tables {
    match sex {
        BiologicalSex::Male => Tables {
            height: &HEIGHT_BOYS,
            weight: &WEIGHT_BOYS,
            adult_weight_kg: ADULT_WEIGHT_BOYS_KG,
        },
        _ => Tables {
            height: &HEIGHT_GIRLS,
            weight: &WEIGHT_GIRLS,
            adult_weight_kg: ADULT_WEIGHT_GIRLS_KG,
        },
    }
}

/// The adult reference weight (kg) the weight fractions are relative to.
pub fn adult_reference_weight_kg(sex: BiologicalSex) -> f64 {
    tables(sex).adult_weight_kg
}

/// Share of the differences in adult height, among men and among women, that
/// is genetic: the middle of the ranges found in 143,390 pairs of twins, 0.69
/// to 0.84 and 0.53 to 0.78 (Jelenkovic et al. 2016, *eLife* 5:e20320;
/// `fixtures/reference/humans/genome.json`).
const HEIGHT_HERITABILITY_MEN: f64 = 0.765;
const HEIGHT_HERITABILITY_WOMEN: f64 = 0.655;

/// The adult height (cm) of a child of two parents of adult heights
/// `mother_cm` and `father_cm`, given the height `drawn_cm` they would have
/// had as nobody's child in particular.
///
/// A child is expected to be as far from the mean of their own sex, in
/// standard deviations, as their parents are between them, times the
/// heritability; the rest of the spread is their own.
pub fn inherited_height_cm(male: bool, mother_cm: f64, father_cm: f64, drawn_cm: f64) -> f64 {
    let from_mean = |male: bool, cm: f64| {
        let (mean, sd) = mk_core::human::individual::adult_height_cm(male);
        (cm - mean) / sd
    };
    let heritability = if male {
        HEIGHT_HERITABILITY_MEN
    } else {
        HEIGHT_HERITABILITY_WOMEN
    };
    let parents = (from_mean(false, mother_cm) + from_mean(true, father_cm)) / 2.0;
    let (mean, sd) = mk_core::human::individual::adult_height_cm(male);
    // Within the heights people are sampled at.
    (mean + sd * inherited(heritability, parents, from_mean(male, drawn_cm))).clamp(135.0, 215.0)
}

/// How far a child is from the mean, given how far their parents are between
/// them and how far the child was drawn, all in standard deviations.
fn inherited(heritability: f64, parents: f64, drawn: f64) -> f64 {
    heritability * parents + (1.0 - heritability.powi(2) / 2.0).sqrt() * drawn
}

/// Share of the differences in body-mass index that is genetic, men and
/// women alike: 87,782 pairs of twins, at 19 years (Silventoinen et al. 2016,
/// doi:10.3945/ajcn.116.130252; `fixtures/reference/humans/looks.json`).
const BMI_HERITABILITY: f64 = 0.75;

/// The adult body-mass index of a child of two parents who grew to
/// `mother` and `father`, given the one they were `drawn`. Inherited as
/// height is ([`inherited_height_cm`]).
pub fn inherited_bmi(mother: f64, father: f64, drawn: f64) -> f64 {
    let (mean, sd) = mk_core::human::individual::ADULT_BMI;
    let from_mean = |bmi: f64| (bmi - mean) / sd;
    let parents = (from_mean(mother) + from_mean(father)) / 2.0;
    // Within the range people are sampled at.
    (mean + sd * inherited(BMI_HERITABILITY, parents, from_mean(drawn))).clamp(16.0, 40.0)
}

/// Height at `age_years` as a fraction of adult height (1 from 18 years).
pub fn height_fraction(sex: BiologicalSex, age_years: f64) -> f64 {
    if age_years >= ADULT_AGE_YEARS {
        return 1.0;
    }
    let height = tables(sex).height;
    interpolate(height, age_years) / height[height.len() - 1].1
}

/// Weight at `age_years` as a fraction of adult weight (1 from 18 years).
pub fn weight_fraction(sex: BiologicalSex, age_years: f64) -> f64 {
    if age_years >= ADULT_AGE_YEARS {
        return 1.0;
    }
    let Tables {
        weight,
        adult_weight_kg: adult_kg,
        ..
    } = tables(sex);
    if age_years <= 5.0 {
        return interpolate(weight, age_years) / adult_kg;
    }
    // Past 5 years weight follows height by a power law fitted so that the
    // curve is continuous at 5 years and reaches 1 at 18.
    let g5 = weight[weight.len() - 1].1 / adult_kg;
    let h5 = height_fraction(sex, 5.0);
    let exponent = (1.0 / g5).ln() / (1.0 / h5).ln();
    (g5 * (height_fraction(sex, age_years) / h5).powf(exponent)).min(1.0)
}

/// The factor by which height and weight change when a person ages from
/// `from_years` to `to_years`: `(height, weight)`. Exactly `(1, 1)` once both
/// ages are adult.
pub fn growth_ratio(sex: BiologicalSex, from_years: f64, to_years: f64) -> (f64, f64) {
    if from_years >= ADULT_AGE_YEARS && to_years >= ADULT_AGE_YEARS {
        return (1.0, 1.0);
    }
    (
        height_fraction(sex, to_years) / height_fraction(sex, from_years),
        weight_fraction(sex, to_years) / weight_fraction(sex, from_years),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tall_parents_have_tall_children_nearer_the_mean() {
        let average = inherited_height_cm(true, 159.0, 171.0, 171.0);
        assert!((average - 171.0).abs() < 1e-9);
        // Both parents two standard deviations up.
        let tall = inherited_height_cm(true, 172.6, 185.8, 171.0);
        assert!((tall - (171.0 + 2.0 * 0.765 * 7.4)).abs() < 1e-9, "{tall}");
        let daughter = inherited_height_cm(false, 172.6, 185.8, 159.0);
        assert!((daughter - (159.0 + 2.0 * 0.655 * 6.8)).abs() < 1e-9);
        // Brothers and sisters still differ.
        assert!(inherited_height_cm(true, 172.6, 185.8, 180.0) > tall);
    }

    #[test]
    fn heavy_parents_have_heavier_children_nearer_the_mean() {
        assert!((inherited_bmi(24.0, 24.0, 24.0) - 24.0).abs() < 1e-9);
        let heavy = inherited_bmi(31.0, 31.0, 24.0);
        assert!((heavy - (24.0 + 0.75 * 7.0)).abs() < 1e-9, "{heavy}");
        assert!(inherited_bmi(31.0, 31.0, 28.0) > heavy);
        let library =
            crate::validation::ReferenceLibrary::load(&crate::validation::default_reference_dir())
                .unwrap();
        let cited = library
            .item(
                crate::validation::ReferenceDomain::Humans,
                "bmi_heritability",
            )
            .and_then(|i| i.point())
            .unwrap();
        assert_eq!(cited, BMI_HERITABILITY);
    }

    #[test]
    fn heights_vary_no_more_from_one_generation_to_the_next() {
        // The parents' part and the child's own add back to the whole.
        for h in [HEIGHT_HERITABILITY_MEN, HEIGHT_HERITABILITY_WOMEN] {
            let parents = h * h / 2.0;
            let own = 1.0 - h * h / 2.0;
            assert!((parents + own - 1.0).abs() < 1e-12);
        }
        let library =
            crate::validation::ReferenceLibrary::load(&crate::validation::default_reference_dir())
                .unwrap();
        let table = library
            .item(
                crate::validation::ReferenceDomain::Humans,
                "height_heritability",
            )
            .and_then(|i| i.table())
            .unwrap();
        for (row, h) in [
            ("men", HEIGHT_HERITABILITY_MEN),
            ("women", HEIGHT_HERITABILITY_WOMEN),
        ] {
            let middle = (table.get(row, "low").unwrap() + table.get(row, "high").unwrap()) / 2.0;
            assert!((h - middle).abs() < 1e-9, "{row}");
        }
    }

    #[test]
    fn fractions_reproduce_the_who_tables_for_a_median_adult() {
        for (sex, heights, weights, adult_kg) in [
            (
                BiologicalSex::Male,
                &HEIGHT_BOYS[..],
                &WEIGHT_BOYS[..],
                ADULT_WEIGHT_BOYS_KG,
            ),
            (
                BiologicalSex::Female,
                &HEIGHT_GIRLS[..],
                &WEIGHT_GIRLS[..],
                ADULT_WEIGHT_GIRLS_KG,
            ),
        ] {
            let adult_cm = heights[heights.len() - 1].1;
            for &(age, cm) in heights {
                let got = adult_cm * height_fraction(sex, age);
                assert!(
                    (got - cm).abs() / cm < 1e-9,
                    "{sex:?} height at {age}: {got} vs {cm}"
                );
            }
            for &(age, kg) in weights {
                let got = adult_kg * weight_fraction(sex, age);
                assert!(
                    (got - kg).abs() / kg < 1e-9,
                    "{sex:?} weight at {age}: {got} vs {kg}"
                );
            }
        }
    }

    #[test]
    fn weight_is_continuous_monotone_and_ends_at_adult_size() {
        for sex in [BiologicalSex::Male, BiologicalSex::Female] {
            let mut last = (0.0, 0.0);
            for step in 0..=360 {
                let age = f64::from(step) * 0.05;
                let (h, w) = (height_fraction(sex, age), weight_fraction(sex, age));
                assert!(h >= last.0 && w >= last.1, "{sex:?} not monotone at {age}");
                assert!(h <= 1.0 && w <= 1.0);
                last = (h, w);
            }
            assert_eq!(weight_fraction(sex, 18.0), 1.0);
            // A ten-year-old is roughly 30-35 kg when the adult is 55-65 kg.
            let ten = weight_fraction(sex, 10.0)
                * if sex == BiologicalSex::Male {
                    63.6
                } else {
                    54.3
                };
            assert!(
                (26.0..=38.0).contains(&ten),
                "{sex:?} 10-year-old weighs {ten:.1} kg"
            );
        }
    }

    #[test]
    fn adults_are_never_changed() {
        assert_eq!(growth_ratio(BiologicalSex::Male, 25.0, 25.001), (1.0, 1.0));
        assert_eq!(growth_ratio(BiologicalSex::Female, 18.0, 40.0), (1.0, 1.0));
    }
}
