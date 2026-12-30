//! The heat that sunshine puts on somebody out of doors.
//!
//! This is the *effective radiant field* of ASHRAE Standard 55: light reaches
//! a body straight from the sun, from the open sky and off the ground, and it
//! takes in seven tenths of it. People turn about, so the sun is taken to see
//! them from every side alike. Cloud covers the sun and dims the sky.
//!
//! The figures are in `fixtures/reference/humans/sunshine.json`, and a test
//! holds these constants to it.

/// Share of a standing body that faces its surroundings.
const FACING: f64 = 0.725;
/// Light a body and its clothes take in, over the heat they would.
const ABSORBS: f64 = 0.7 / 0.95;
/// Light from the open sky, over light straight from the sun.
const SKY_OVER_SUN: f64 = 0.2;
/// Heat radiated for each degree (W/(m²·K)).
const RADIATED_W_M2_K: f64 = 6.0;
/// Share of the facing body the sun sees, for each 15° it stands higher.
const SUN_SEES: [f64; 7] = [0.299, 0.299, 0.2683, 0.2194, 0.1739, 0.122, 0.082];
/// Light lost under cloud: `CUT` of it when overcast, less by this power of
/// the share of sky that is covered.
const CUT: f64 = 0.75;
const CUT_POWER: f64 = 3.4;

/// The light where somebody is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sunshine {
    /// Light that would fall on level ground from a clear sky (W/m²).
    pub clear_w_m2: f64,
    /// Sine of the sun's height in the sky.
    pub height: f64,
    /// Share of the sky under cloud.
    pub cloud: f64,
    /// Share of the light the ground throws back.
    pub ground_reflects: f64,
    /// Share of the ground under trees.
    pub shaded: f64,
}

impl Sunshine {
    /// Heat it puts on a body (W per m² of skin).
    pub fn on_a_body_w_m2(&self) -> f64 {
        let height = self.height.clamp(0.0, 1.0);
        if height <= 0.0 || self.clear_w_m2 <= 0.0 {
            return 0.0;
        }
        let cloud = self.cloud.clamp(0.0, 1.0);
        let sun = self.clear_w_m2 / (height + SKY_OVER_SUN) * (1.0 - cloud);
        let ground = self.clear_w_m2 * (1.0 - CUT * cloud.powf(CUT_POWER));
        let sky = (ground - sun * height).max(0.0);

        let step = height.asin().to_degrees() / 15.0;
        let below = (step as usize).min(SUN_SEES.len() - 2);
        let seen = SUN_SEES[below]
            + (SUN_SEES[below + 1] - SUN_SEES[below]) * (step - below as f64).min(1.0);
        // Half of what a body faces is sky, and half is ground.
        let light = seen * sun + 0.5 * (sky + ground * self.ground_reflects);
        FACING * ABSORBS * light * (1.0 - self.shaded.clamp(0.0, 1.0))
    }
}

/// How much hotter than the air things about somebody would have to be to put
/// `w_m2` on them (°C).
pub fn as_radiant_heat_c(w_m2: f64) -> f64 {
    w_m2 / (RADIATED_W_M2_K * FACING)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};

    fn open(clear_w_m2: f64, height: f64) -> Sunshine {
        Sunshine {
            clear_w_m2,
            height,
            cloud: 0.0,
            ground_reflects: 0.21,
            shaded: 0.0,
        }
    }

    #[test]
    fn the_figures_are_the_sources() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let get = |key: &str, row: &str, column: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .and_then(|i| i.table())
                .and_then(|t| t.get(row, column))
                .unwrap()
        };
        let body = |column: &str| get("sunshine_on_a_body", "standing", column);
        assert_eq!(FACING, body("facing"));
        assert_eq!(ABSORBS, body("absorbs_light") / body("absorbs_heat"));
        assert_eq!(SKY_OVER_SUN, body("sky_over_sun"));
        assert_eq!(RADIATED_W_M2_K, body("radiated"));
        for (i, share) in SUN_SEES.iter().enumerate() {
            let row = (i * 15).to_string();
            assert_eq!(*share, get("body_facing_the_sun", &row, "share"));
        }
        let cloud = |column: &str| get("cloud_and_sunshine", "kasten_czeplak", column);
        assert_eq!((CUT, CUT_POWER), (cloud("cut"), cloud("power")));
    }

    #[test]
    fn a_clear_day_puts_on_what_the_reference_code_says() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let table = library
            .item(ReferenceDomain::Humans, "sunshine_by_the_reference_code")
            .and_then(|i| i.table())
            .unwrap();
        assert!(!table.rows.is_empty());
        for row in &table.rows {
            let get = |c: &str| table.get(&row.label, c).unwrap();
            let height = get("altitude_deg").to_radians().sin();
            let clear = get("direct_w_m2") * (height + SKY_OVER_SUN);
            let got = open(clear, height).on_a_body_w_m2();
            assert!(
                (got / get("heat_w_m2") - 1.0).abs() < 1e-3,
                "{}: {got}",
                row.label
            );
        }
    }

    #[test]
    fn cloud_trees_and_night_take_the_sun_off_people() {
        let clear = open(800.0, 0.8);
        let on = |s: Sunshine| s.on_a_body_w_m2();
        let overcast = on(Sunshine {
            cloud: 1.0,
            ..clear
        });
        assert!(overcast > 0.0 && overcast < 0.6 * on(clear));
        let under_trees = on(Sunshine {
            shaded: 0.8,
            ..clear
        });
        assert!((under_trees / on(clear) - 0.2).abs() < 1e-12);
        assert_eq!(on(open(0.0, 0.0)), 0.0);
        assert_eq!(on(open(5.0, -0.1)), 0.0);
        assert!(on(open(1_000.0, 1.0)).is_finite());
    }
}
