//! Keeping warm: what the weather takes out of a clothed body, what people
//! put on against it, how cold they feel, and what being cold costs.
//!
//! The heat balance is ISO 11079's: the heat a body makes at its work, less
//! what it loses through its clothes, its breath and its damp skin, at the
//! wind and air temperature where it stands. The standard gives two skin
//! conditions: *neutral*, where a person is comfortable, and *minimal*, where
//! the skin has drawn its blood in and they are cold but holding. So:
//!
//! - people wear what keeps them comfortable, from shorts and a shirt to the
//!   warmest set of clothes a person has;
//! - short of comfort they feel cold, from 0 at neutral to 1 at minimal;
//! - past minimal they shiver, which burns food, up to 4.9 times the
//!   resting rate;
//! - what shivering cannot make good, the core loses.
//!
//! The figures are in `fixtures/reference/humans/cold.json`, and a test holds
//! these constants to it.

use serde::{Deserialize, Serialize};

/// The air on somebody.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Air {
    pub temperature_c: f64,
    /// Wind at their height (m/s).
    pub wind_m_s: f64,
    /// Its relative humidity (0-1).
    pub humidity: f64,
    /// Under a roof, with a bed to sleep in.
    pub roofed: bool,
    /// In the warmest room they can get to.
    pub at_the_fire: bool,
    /// Heat the sun puts on them where they stand (W per m² of skin).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sun_w_m2: f64,
    /// Whether there is anything near to get into the shade of.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shade_near: bool,
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

impl Air {
    /// The same air in the shade, if there is any.
    pub fn out_of_the_sun(self) -> Self {
        if self.shade_near {
            Self {
                sun_w_m2: 0.0,
                ..self
            }
        } else {
            self
        }
    }
}

/// How a body stands against the cold.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Warmth {
    /// What they have on (clo).
    pub worn_clo: f64,
    /// How cold they feel: 0 comfortable, 1 about to shiver.
    pub cold: f64,
    /// Heat they make by shivering (MET).
    pub shivering_met: f64,
    /// Heat the body loses that nothing makes good (W/m²).
    pub losing_w_m2: f64,
}

/// One MET (W/m²).
pub const MET_W_M2: f64 = 58.15;
/// One clo (m²·K/W).
const CLO_M2_K_W: f64 = 0.155;
/// Air permeability of clothing of the standard's own tables (l/(m²·s)).
const AIR_PERMEABILITY: f64 = 8.0;
/// The winds the standard covers (m/s).
const WINDS_M_S: (f64, f64) = (0.4, 18.0);
/// Fastest walk the standard reads out of the work being done (m/s).
const FASTEST_WALK_M_S: f64 = 1.2;

/// Walking shorts and a short-sleeved shirt.
pub const LIGHTEST_CLO: f64 = 0.36;
/// Long underwear, flannel shirt, thick jersey, thick trousers, a heavy
/// coat, thick socks and boots.
pub const WARMEST_CLO: f64 = 1.97;
/// The warmest bed measured.
pub const WARMEST_BED_CLO: f64 = 4.89;
/// Most heat a shivering body makes, as a multiple of rest.
const PEAK_SHIVERING_MET: f64 = 4.9;
/// Core temperature below which people no longer shiver (°C).
const SHIVERS_ABOVE_C: f64 = 32.0;
/// Heat it takes to warm a body (J/(kg·K)).
const BODY_HEAT_J_KG_K: f64 = 0.97 * 3_600.0;
/// Wind at the height of a person, as a share of the wind at 10 m.
pub const WIND_AT_BODY_HEIGHT: f64 = 2.0 / 3.0;

#[derive(Debug, Clone, Copy)]
enum Skin {
    Neutral,
    Minimal,
}

/// Saturated vapour pressure at `t` °C (kPa).
fn saturated_kpa(t: f64) -> f64 {
    0.1333 * (18.6686 - 4_030.183 / (t + 235.0)).exp()
}

/// How fast the standard has somebody walk who is making `met` (m/s).
fn walks_m_s(met: f64) -> f64 {
    (0.0052 * (met * MET_W_M2 - 58.0)).clamp(0.0, FASTEST_WALK_M_S)
}

/// Heat a body making `met` stores in `air` wearing `clo` with its skin in
/// that condition (W/m²): below zero, what it is short of.
fn stored_w_m2(air: Air, met: f64, walk_m_s: f64, clo: f64, skin: Skin) -> f64 {
    let made = met * MET_W_M2;
    let (skin_c, damp) = match skin {
        Skin::Neutral => (35.7 - 0.0285 * made, 0.001 * made),
        Skin::Minimal => (33.34 - 0.0354 * made, 0.06),
    };
    let wind = air.wind_m_s.clamp(WINDS_M_S.0, WINDS_M_S.1);
    let stirred = (-0.15 * wind - 0.22 * walk_m_s).exp();
    let still_air = 0.092 * stirred - 0.0045;
    let blown_through =
        0.54 * stirred * AIR_PERMEABILITY.powf(0.075) - 0.06 * AIR_PERMEABILITY.ln() + 0.5;

    // Clothes add to the surface that loses heat.
    let clothing = clo * CLO_M2_K_W;
    let mut surface = 1.0;
    let mut dry = 0.0;
    let mut cloth = 0.0;
    for _ in 0..5 {
        dry = (clothing + 0.085 / surface) * blown_through;
        cloth = (dry - still_air / surface).max(0.0);
        surface = 1.0 + 1.197 * cloth;
    }

    let outside_kpa = air.humidity * saturated_kpa(air.temperature_c);
    let sweat = damp * (saturated_kpa(skin_c) - outside_kpa) / (0.06 / 0.38 * (still_air + cloth));
    let breath_c = 29.0 + 0.2 * air.temperature_c;
    let breath = made
        * (0.0173 * (saturated_kpa(breath_c) - outside_kpa)
            + 0.0014 * (breath_c - air.temperature_c));
    // The sun warms the outside of the clothes, so only its heat that would
    // have had to cross the air about them comes to the skin.
    let felt_c = air.temperature_c + air.sun_w_m2 * still_air / surface;
    made - sweat - breath - (skin_c - felt_c) / dry
}

/// The clothing (clo) that holds a body in balance, up to `most`.
fn needed_clo(air: Air, met: f64, walk_m_s: f64, skin: Skin, most: f64) -> f64 {
    if stored_w_m2(air, met, walk_m_s, 0.0, skin) >= 0.0 {
        return 0.0;
    }
    if stored_w_m2(air, met, walk_m_s, most, skin) < 0.0 {
        return most;
    }
    let (mut low, mut high) = (0.0, most);
    for _ in 0..24 {
        let mid = 0.5 * (low + high);
        if stored_w_m2(air, met, walk_m_s, mid, skin) < 0.0 {
            low = mid;
        } else {
            high = mid;
        }
    }
    high
}

impl Warmth {
    /// How somebody making `met` at a core of `core_c` stands in `air`,
    /// dressed for it, or in bed when `asleep` under a roof. `left_over_met`
    /// is the heat of earlier work they still have to lose
    /// ([`super::heat::Heat::left_over_met`]): nobody puts a jersey on until
    /// they have cooled down.
    pub fn feel(air: Air, met: f64, left_over_met: f64, core_c: f64, asleep: bool) -> Self {
        /// More clothing than any weather on Earth asks for (clo).
        const ANY_AMOUNT: f64 = 20.0;
        let warmest = if asleep && air.roofed {
            WARMEST_BED_CLO
        } else {
            WARMEST_CLO
        };
        let walk_m_s = walks_m_s(met);
        let met = met + left_over_met;
        let comfortable = needed_clo(air, met, walk_m_s, Skin::Neutral, ANY_AMOUNT);
        let mut warmth = Self {
            worn_clo: comfortable.clamp(LIGHTEST_CLO, warmest),
            cold: 0.0,
            shivering_met: 0.0,
            losing_w_m2: 0.0,
        };
        if comfortable <= warmest {
            return warmth;
        }
        let enough = needed_clo(air, met, walk_m_s, Skin::Minimal, ANY_AMOUNT);
        warmth.cold = if comfortable > enough {
            ((comfortable - warmest) / (comfortable - enough)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let short = (-stored_w_m2(air, met, walk_m_s, warmest, Skin::Minimal)).max(0.0);
        if short > 0.0 {
            let can = if core_c >= SHIVERS_ABOVE_C {
                (PEAK_SHIVERING_MET - met).max(0.0)
            } else {
                0.0
            };
            warmth.shivering_met = (short / MET_W_M2).min(can);
            warmth.losing_w_m2 = (short - warmth.shivering_met * MET_W_M2).max(0.0);
        }
        warmth
    }

    /// How far (°C) the core of a body of this size falls in `dt_s`.
    pub fn core_falls_c(&self, height_cm: f64, weight_kg: f64, dt_s: f64) -> f64 {
        if self.losing_w_m2 <= 0.0 || weight_kg <= 0.0 {
            return 0.0;
        }
        self.losing_w_m2 * skin_m2(height_cm, weight_kg) * dt_s / (weight_kg * BODY_HEAT_J_KG_K)
    }
}

/// Skin of a body (m²; DuBois and DuBois 1916).
pub fn skin_m2(height_cm: f64, weight_kg: f64) -> f64 {
    0.202 * weight_kg.powf(0.425) * (height_cm / 100.0).max(0.0).powf(0.725)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};

    fn out(temperature_c: f64, wind_m_s: f64) -> Air {
        Air {
            temperature_c,
            wind_m_s,
            // The humidity of the standard's own tables.
            humidity: 0.85,
            roofed: false,
            at_the_fire: false,
            sun_w_m2: 0.0,
            shade_near: false,
        }
    }

    /// The standard's Table F.1, neutral criterion.
    #[test]
    fn the_heat_balance_gives_the_standards_own_table() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let table = library
            .item(ReferenceDomain::Humans, "clothing_needed_for_comfort")
            .and_then(|i| i.table())
            .unwrap();
        assert!(!table.rows.is_empty());
        for row in &table.rows {
            let get = |c: &str| table.get(&row.label, c).unwrap();
            let air = out(get("air_c"), get("wind_m_s"));
            let clo = needed_clo(
                air,
                get("work_w_m2") / MET_W_M2,
                get("walk_m_s"),
                Skin::Neutral,
                20.0,
            );
            let wanted = get("clo");
            assert!(
                (clo - wanted).abs() < 0.11,
                "{}: {clo:.2} clo, the standard says {wanted}",
                row.label
            );
        }
    }

    #[test]
    fn the_constants_are_the_packs() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let point = |key: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .and_then(|i| i.point())
                .unwrap_or_else(|| panic!("{key}"))
        };
        assert_eq!(PEAK_SHIVERING_MET, point("peak_shivering"));
        assert_eq!(SHIVERS_ABOVE_C, point("shivering_stops_below"));
        assert_eq!(WARMEST_BED_CLO, point("warmest_bed"));
        assert_eq!(BODY_HEAT_J_KG_K, point("heat_to_warm_a_body") * 3_600.0);
        assert!((WIND_AT_BODY_HEIGHT - point("wind_at_face_height")).abs() < 1e-3);
        let clothes = library
            .item(ReferenceDomain::Humans, "warm_clothes")
            .and_then(|i| i.table())
            .unwrap();
        let all: f64 = clothes.rows.iter().map(|r| r.values[0]).sum();
        assert!((WARMEST_CLO - all).abs() < 1e-9, "{all}");
        assert_eq!(LIGHTEST_CLO, point("summer_clothes"));
        let mets = library
            .item(ReferenceDomain::Humans, "met_by_activity")
            .and_then(|i| i.table())
            .unwrap();
        for (activity, met) in [
            ("sitting_quietly", crate::humans::lifecycle::SITTING_MET),
            ("sleeping", crate::humans::lifecycle::SLEEPING_MET),
        ] {
            let row = mets.rows.iter().find(|r| r.label == activity).unwrap();
            assert!((met - 0.5 * (row.values[0] + row.values[1])).abs() < 1e-9);
        }
        // DuBois's own standard body: 1.7 m and 70 kg have 1.8 m² of skin.
        assert!((skin_m2(170.0, 70.0) - 1.81).abs() < 0.02);
    }

    #[test]
    fn people_dress_then_feel_cold_then_shiver_then_lose_their_heat() {
        let sat = |t: f64, wind: f64| Warmth::feel(out(t, wind), 1.15, 0.0, 37.0, false);
        let summer = sat(28.0, 1.0);
        assert_eq!(summer.worn_clo, LIGHTEST_CLO);
        assert_eq!(summer.cold, 0.0);
        let mild = sat(20.0, 0.4);
        assert!(mild.worn_clo > LIGHTEST_CLO && mild.worn_clo < WARMEST_CLO);
        let just_in = Warmth::feel(out(20.0, 0.4), 1.15, 1.0, 37.0, false);
        assert!(just_in.worn_clo < mild.worn_clo, "still hot from work");
        assert_eq!((mild.cold, mild.shivering_met), (0.0, 0.0));
        let chilly = sat(13.0, 0.4);
        assert_eq!(chilly.worn_clo, WARMEST_CLO);
        assert!(chilly.cold > 0.0 && chilly.cold < 1.0, "{chilly:?}");
        assert_eq!(chilly.shivering_met, 0.0);
        let freezing = sat(0.0, 2.0);
        assert_eq!(freezing.cold, 1.0);
        assert!(freezing.shivering_met > 0.0);
        assert_eq!(freezing.losing_w_m2, 0.0, "shivering still holds");
        let bitter = sat(-40.0, 15.0);
        assert!(bitter.losing_w_m2 > 0.0, "{bitter:?}");
        // The wind makes the same air colder, and work makes it warmer.
        assert!(sat(5.0, 10.0).shivering_met > sat(5.0, 1.0).shivering_met);
        assert_eq!(
            Warmth::feel(out(0.0, 2.0), 3.55, 0.0, 37.0, false).cold,
            0.0
        );
    }

    #[test]
    fn a_bed_keeps_a_sleeper_warm_and_the_ground_does_not() {
        let asleep = |roofed| {
            let air = Air {
                roofed,
                ..out(8.0, 0.4)
            };
            Warmth::feel(air, 0.95, 0.0, 37.0, true)
        };
        assert_eq!(asleep(true).cold, 0.0, "{:?}", asleep(true));
        assert!(asleep(false).shivering_met > 0.0);
    }

    #[test]
    fn the_sun_saves_a_jersey() {
        let shade = out(10.0, 1.0);
        let sun = Air {
            sun_w_m2: 150.0,
            shade_near: true,
            ..shade
        };
        let wears = |air| Warmth::feel(air, 1.8, 0.0, 37.0, false).worn_clo;
        assert!(
            wears(sun) < wears(shade) - 0.2,
            "{} {}",
            wears(sun),
            wears(shade)
        );
        assert_eq!(wears(sun.out_of_the_sun()), wears(shade));
    }

    #[test]
    fn someone_too_cold_to_shiver_cools_faster() {
        let cold = out(-10.0, 5.0);
        let shivers = Warmth::feel(cold, 1.15, 0.0, 36.0, false);
        let cannot = Warmth::feel(cold, 1.15, 0.0, 31.0, false);
        assert_eq!(cannot.shivering_met, 0.0);
        let hour = |w: Warmth, h, kg| w.core_falls_c(h, kg, 3_600.0);
        assert!(hour(cannot, 170.0, 70.0) > hour(shivers, 170.0, 70.0));
        // A child has more skin for its weight, so it cools faster.
        assert!(hour(cannot, 90.0, 13.0) > hour(cannot, 170.0, 70.0));
    }
}
