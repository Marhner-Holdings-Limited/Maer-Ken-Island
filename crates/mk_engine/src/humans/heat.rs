//! Keeping cool: how hot work and hot weather make a body, and the sweat it
//! spends holding its temperature.
//!
//! This is ISO 7933:2023's *predicted heat strain*, stepped a minute at a
//! time. The heat a body makes at its work goes out through its breath, its
//! clothes and, for whatever is left, its sweat. Damp or still air takes less
//! of the sweat away; what cannot go warms the core. People here have lived
//! in this climate all their lives, so they sweat as the acclimatized do.
//!
//! The standard has people sweat for the heat coming in, not for what their
//! body already holds, so somebody overheated cools slowly at rest.
//!
//! The figures are in `fixtures/reference/humans/heat.json`, and a test holds
//! the model to the standard's own examples.

use serde::{Deserialize, Serialize};

use super::warmth::{Air, MET_W_M2};

/// The air temperatures and clothing the standard covers (°C, clo).
const AIR_C: (f64, f64) = (15.0, 50.0);
const CLOTHES_CLO: (f64, f64) = (0.1, 1.0);
/// The work it covers (W/m²): from the 2023 edition's least to the 2004
/// edition's most.
const WORK_W_M2: (f64, f64) = (56.0, 450.0);
/// The fastest air it covers (m/s).
const FASTEST_AIR_M_S: f64 = 3.0;
/// Most the acclimatized sweat (W/m²).
const MOST_SWEAT_W_M2: f64 = 500.0;
/// Core temperature the standard starts from, at rest and at ease (°C).
const RESTING_CORE_C: f64 = 36.8;
/// Rectal temperature at which the standard has people stop (°C).
pub const TOO_HOT_C: f64 = 38.0;
/// Water that carries off one W/m² for a minute, per m² of skin (kg).
const KG_PER_W_MIN: f64 = 2.67 / 1.8 / 60.0 / 1_000.0;

/// How a body stands against the heat.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Heat {
    pub skin_c: f64,
    pub core_c: f64,
    pub rectal_c: f64,
    /// The core temperature their work alone brings them to.
    working_core_c: f64,
    /// Share of the body at the skin's temperature.
    skin_share: f64,
    /// Heat their sweat could carry off (W/m²).
    pub sweat_w_m2: f64,
    /// Water sweated, and breathed out beyond what a body at rest breathes,
    /// in the last step (kg).
    pub lost_kg: f64,
}

/// Saturated vapour pressure at `t` °C, as the standard has it (kPa).
fn saturated_kpa(t: f64) -> f64 {
    0.6105 * (17.27 * t / (t + 237.3)).exp()
}

/// Core temperature (°C) that work of `w_m2` brings a body to.
fn core_at_work_c(w_m2: f64) -> f64 {
    0.0036 * w_m2.clamp(WORK_W_M2.0, WORK_W_M2.1) + 36.6
}

/// Pace at which the core follows the work (min).
const CORE_FOLLOWS_MIN: f64 = 10.0;

/// Heat breathed out as vapour at `work` W/m² (W/m²).
fn breath_w_m2(work: f64, air_c: f64, vapour_kpa: f64) -> f64 {
    0.00127 * work * (59.34 + 0.53 * air_c - 11.63 * vapour_kpa)
}

/// What the air, the clothes and the work come to, for as long as they hold.
struct Balance {
    work: f64,
    vapour_kpa: f64,
    air_c: f64,
    /// How hot what is about them would have to be to warm them as the sun
    /// does (°C).
    radiant_c: f64,
    air_m_s: f64,
    clo: f64,
    /// Heat lost by breathing, and the part of it that is vapour (W/m²).
    breath: f64,
    breath_vapour: f64,
    /// Clothing's surface as a multiple of the skin's, its insulation, and
    /// its resistance to vapour, as moving air and limbs leave them.
    surface: f64,
    clothing: f64,
    vapour_resistance: f64,
    /// Heat moving air takes for each degree (W/(m²·K)).
    convection: f64,
}

impl Balance {
    /// `walks_m_s` is how fast they are walking, if they are: they meet the
    /// air at least as fast as that. Otherwise the standard reckons how much
    /// their limbs move from how hard they work.
    fn new(air: Air, met: f64, walks_m_s: Option<f64>, clo: f64) -> Self {
        let air_c = air.temperature_c.clamp(AIR_C.0, AIR_C.1);
        let radiant_c = air_c + super::sunshine::as_radiant_heat_c(air.sun_w_m2.max(0.0));
        let vapour_kpa = saturated_kpa(air_c) * air.humidity;
        let air_m_s = air.wind_m_s.clamp(0.0, FASTEST_AIR_M_S);
        let clo = clo.clamp(CLOTHES_CLO.0, CLOTHES_CLO.1);
        let work = (met * MET_W_M2).clamp(WORK_W_M2.0, WORK_W_M2.1);
        let walk = walks_m_s
            .unwrap_or_else(|| (0.0052 * (work - 58.0)).min(0.7))
            .clamp(0.0, 1.5);
        let met_m_s = air_m_s.max(walks_m_s.unwrap_or(0.0));

        let surface = 1.0 + 0.28 * clo;
        let still_air = 0.111;
        let by_wind = |a: f64, b: f64, c: f64, d: f64| {
            ((a * met_m_s - b) * met_m_s + (c * walk - d) * walk).exp()
        };
        let dressed = (1.044 * by_wind(0.066, 0.398, 0.094, 0.378)).min(1.0);
        let bare = by_wind(0.047, 0.472, 0.117, 0.342).min(1.0);
        let stirred = if clo <= 0.6 {
            ((0.6 - clo) * bare + clo * dressed) / 0.6
        } else {
            dressed
        };
        let total = (clo * 0.155 + still_air / surface) * stirred;
        let permeability = (0.38 * ((2.6 * stirred - 6.5) * stirred + 4.9)).min(0.9);

        let breath_c = 28.56 + 0.115 * air_c + 0.641 * vapour_kpa;
        let breath_vapour = breath_w_m2(work, air_c, vapour_kpa);
        let forced = if met_m_s > 1.0 {
            8.7 * met_m_s.powf(0.6)
        } else {
            3.5 + 5.2 * met_m_s
        };
        Self {
            work,
            vapour_kpa,
            air_c,
            radiant_c,
            air_m_s,
            clo,
            breath: 0.001516 * work * (breath_c - air_c) + breath_vapour,
            breath_vapour,
            surface,
            clothing: total - bare * still_air / surface,
            vapour_resistance: total / permeability / 16.7,
            // Warm clothes stir the air themselves. The standard starts them a
            // tenth of a degree off what is about them.
            convection: forced.max(2.38 * (radiant_c + 0.1 - air_c).powf(0.25)),
        }
    }

    /// Skin temperature they settle at (°C).
    fn skin_c(&self, rectal_c: f64) -> f64 {
        let dressed =
            12.165 + 0.02017 * self.air_c + 0.04361 * self.radiant_c + 0.19354 * self.vapour_kpa
                - 0.25315 * self.air_m_s
                + 0.005346 * self.work
                + 0.51274 * rectal_c;
        let bare = 7.191 + 0.064 * self.air_c + 0.061 * self.radiant_c + 0.198 * self.vapour_kpa
            - 0.348 * self.air_m_s
            + 0.616 * rectal_c;
        bare + (dressed - bare) * (2.5 * (self.clo - 0.2)).clamp(0.0, 1.0)
    }

    /// Heat the clothes pass on by contact with the air and by radiation
    /// (W/m²): below zero, what they take in.
    fn dry_w_m2(&self, skin_c: f64) -> f64 {
        // Standing; cotton all but blocks what a bare skin would radiate.
        const RADIATING: f64 = 0.77 * 5.67e-8 * ((1.0 - 0.54) * 0.97 + 0.54 * (1.0 - 0.42));
        let about_k = self.radiant_c + 273.0;
        let mut clothes_c = self.air_c + 0.1;
        let mut passed = 0.0;
        for _ in 0..40 {
            let clothes_k = clothes_c + 273.0;
            let radiation =
                RADIATING * (clothes_k * clothes_k + about_k * about_k) * (clothes_k + about_k);
            let taken = self.surface * (self.convection + radiation);
            let outside =
                self.surface * (self.convection * self.air_c + radiation * self.radiant_c);
            passed = taken * clothes_c - outside;
            let next = (outside + skin_c / self.clothing) / (taken + 1.0 / self.clothing);
            if (next - clothes_c).abs() <= 0.001 {
                break;
            }
            clothes_c = 0.5 * (clothes_c + next);
        }
        passed
    }
}

impl Default for Heat {
    /// At rest and at ease.
    fn default() -> Self {
        Self {
            skin_c: 34.1,
            core_c: RESTING_CORE_C,
            rectal_c: RESTING_CORE_C,
            working_core_c: RESTING_CORE_C,
            skin_share: 0.3,
            sweat_w_m2: 0.0,
            lost_kg: 0.0,
        }
    }
}

impl Heat {
    /// `dt_s` more of making `met` in `air`, wearing `clo`, walking at
    /// `walks_m_s` if that is what they are doing.
    pub fn step(
        self,
        air: Air,
        met: f64,
        walks_m_s: Option<f64>,
        clo: f64,
        size: Size,
        dt_s: f64,
    ) -> Self {
        /// Longest the standard goes without looking again (min).
        const STEP_MIN: f64 = 1.0;
        /// Past this long everything has settled (min).
        const SETTLED_MIN: f64 = 24.0 * 60.0;
        let skin_m2 = super::warmth::skin_m2(size.height_cm, size.weight_kg);
        if dt_s <= 0.0 || skin_m2 <= 0.0 {
            return Self {
                lost_kg: 0.0,
                ..self
            };
        }
        let balance = Balance::new(air, met, walks_m_s, clo);
        // Heat that warms this body a degree in a minute (W/m²).
        let warms = MET_W_M2 * size.weight_kg / skin_m2;
        let all_min = dt_s / 60.0;
        let run_min = all_min.min(SETTLED_MIN);
        let steps = (run_min / STEP_MIN).ceil().max(1.0);
        let step_min = run_min / steps;
        let mut now = self;
        let mut carried = 0.0;
        for _ in 0..steps as u32 {
            now = now.minute(&balance, warms, step_min);
            carried += now.sweat_w_m2 * step_min;
        }
        carried *= all_min / run_min;
        let resting = breath_w_m2(WORK_W_M2.0, balance.air_c, balance.vapour_kpa);
        let breathed = (balance.breath_vapour - resting) * all_min;
        now.lost_kg = (carried + breathed) * KG_PER_W_MIN * skin_m2;
        now
    }

    fn minute(self, b: &Balance, warms: f64, dt: f64) -> Self {
        let toward = |from: f64, to: f64, minutes: f64| to + (from - to) * (-dt / minutes).exp();
        let working_core_c = toward(
            self.working_core_c,
            core_at_work_c(b.work),
            CORE_FOLLOWS_MIN,
        );
        let kept = warms * (working_core_c - self.working_core_c) / dt * (1.0 - self.skin_share);
        let skin_c = toward(self.skin_c, b.skin_c(self.rectal_c), 3.0);

        let most = (saturated_kpa(skin_c) - b.vapour_kpa) / b.vapour_resistance;
        let left = b.work - kept - b.breath - b.dry_w_m2(skin_c);
        let needed = left.max(0.0);
        // Sweat that drips off a wet skin carries nothing away.
        let wanted = if needed == 0.0 {
            0.0
        } else if most <= 0.0 || needed / most >= 1.7 {
            MOST_SWEAT_W_M2
        } else {
            let wet = needed / most;
            let useful = if wet > 1.0 {
                (2.0 - wet) * (2.0 - wet) / 2.0
            } else {
                1.0 - wet * wet / 2.0
            };
            (needed / useful.max(0.05)).min(MOST_SWEAT_W_M2)
        };
        let sweat_w_m2 = toward(self.sweat_w_m2, wanted, 10.0);
        let most = most.max(0.0);
        let carried = if sweat_w_m2 <= 0.0 {
            0.0
        } else {
            let k = most / sweat_w_m2.max(1e-6);
            let wet = if k >= 0.5 {
                (k * k + 2.0).sqrt() - k
            } else {
                1.0
            };
            wet.min(1.0) * most
        };

        // What is not carried off warms the body, skin and core together.
        let warmed = (needed - carried + kept) * dt / warms;
        let mut core_c = self.core_c;
        let mut skin_share = self.skin_share;
        for _ in 0..40 {
            skin_share = (0.3 - 0.09 * (core_c - 36.8)).clamp(0.1, 0.3);
            let next = (warmed + self.skin_c * self.skin_share / 2.0 - skin_c * skin_share / 2.0
                + self.core_c * (1.0 - self.skin_share / 2.0))
                / (1.0 - skin_share / 2.0);
            if (next - core_c).abs() <= 0.001 {
                core_c = next;
                break;
            }
            core_c = 0.5 * (core_c + next);
        }
        // The standard covers one shift in the heat, and leaves out a body
        // that loses more than it makes: that cools it, but no further than
        // its work keeps it warm. Below that the skin shuts its blood out
        // and the cold ([`super::warmth`]) takes over.
        if left < 0.0 && core_c > working_core_c {
            core_c += left * dt / warms;
        }
        let core_c = core_c.max(working_core_c);
        let rectal_c = self.rectal_c + (2.0 * core_c - 1.962 * self.rectal_c - 1.31) / 9.0 * dt;
        Self {
            skin_c,
            core_c,
            rectal_c,
            working_core_c,
            skin_share,
            sweat_w_m2,
            lost_kg: 0.0,
        }
    }

    /// Heat they still have to lose, over what making `met` leaves them with,
    /// as the work that would make it (MET), if it goes at the pace their
    /// core follows their work.
    pub fn left_over_met(&self, met: f64, size: Size) -> f64 {
        let skin_m2 = super::warmth::skin_m2(size.height_cm, size.weight_kg);
        if skin_m2 <= 0.0 {
            return 0.0;
        }
        let over_c = (self.core_c - core_at_work_c(met * MET_W_M2)).max(0.0);
        over_c * size.weight_kg / skin_m2 / CORE_FOLLOWS_MIN
    }

    /// How far their core is above rest (°C).
    pub fn over_c(&self) -> f64 {
        (self.core_c - RESTING_CORE_C).max(0.0)
    }

    /// How hot they feel: 0 at what their work alone brings them to, 1 where
    /// the standard has them stop.
    pub fn felt(&self) -> f64 {
        // The rectal temperature that core settles at.
        let usual_c = (2.0 * self.working_core_c.max(RESTING_CORE_C) - 1.31) / 1.962;
        ((self.rectal_c - usual_c) / (TOO_HOT_C - usual_c).max(0.1)).clamp(0.0, 1.0)
    }
}

/// How big a body is.
#[derive(Debug, Clone, Copy)]
pub struct Size {
    pub height_cm: f64,
    pub weight_kg: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};

    const MAN: Size = Size {
        height_cm: 180.0,
        weight_kg: 75.0,
    };

    fn air(temperature_c: f64, wind_m_s: f64, humidity: f64) -> Air {
        Air {
            temperature_c,
            wind_m_s,
            humidity,
            roofed: false,
            at_the_fire: false,
            sun_w_m2: 0.0,
            shade_near: true,
        }
    }

    /// ISO 7933:2023's worked examples for the acclimatized with nothing
    /// hotter than the air about: eight hours each.
    #[test]
    fn eight_hours_of_work_come_out_as_the_standard_says() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let table = library
            .item(ReferenceDomain::Humans, "eight_hours_in_the_heat")
            .and_then(|i| i.table())
            .unwrap();
        assert!(!table.rows.is_empty());
        for row in &table.rows {
            let get = |c: &str| table.get(&row.label, c).unwrap();
            let met = get("work_w") / crate::humans::warmth::skin_m2(180.0, 75.0) / MET_W_M2;
            let about = air(get("air_c"), get("wind_m_s"), get("humidity"));
            let after = Heat::default().step(about, met, None, get("clo"), MAN, 8.0 * 3_600.0);
            // The standard's figure has all the vapour of the breath in it.
            let b = Balance::new(about, met, None, get("clo"));
            let resting = breath_w_m2(WORK_W_M2.0, b.air_c, b.vapour_kpa);
            let skin_m2 = crate::humans::warmth::skin_m2(180.0, 75.0);
            let lost = after.lost_kg + resting * 480.0 * KG_PER_W_MIN * skin_m2;
            assert!(
                (lost / get("water_lost_kg") - 1.0).abs() < 0.025,
                "{}: lost {lost:.2} kg",
                row.label
            );
            assert!(
                (after.core_c - get("core_c")).abs() < 0.3,
                "{}: core {:.2}",
                row.label,
                after.core_c
            );
        }
    }

    /// The same against that code with hotter things about than the air, which
    /// is how the standard takes the sun.
    #[test]
    fn eight_hours_in_the_sun_come_out_as_the_reference_code_has_them() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let table = library
            .item(
                ReferenceDomain::Humans,
                "eight_hours_in_the_sun_by_the_reference_code",
            )
            .and_then(|i| i.table())
            .unwrap();
        assert!(!table.rows.is_empty());
        for row in &table.rows {
            let get = |c: &str| table.get(&row.label, c).unwrap();
            let skin_m2 = crate::humans::warmth::skin_m2(180.0, 75.0);
            let met = get("work_w") / skin_m2 / MET_W_M2;
            let walks = Some(get("walk_m_s")).filter(|w| *w > 0.0);
            let shade = air(get("air_c"), get("wind_m_s"), get("humidity"));
            let sun_w_m2 =
                (get("radiant_c") - get("air_c")) / crate::humans::sunshine::as_radiant_heat_c(1.0);
            let about = Air { sun_w_m2, ..shade };
            let eight = |air| Heat::default().step(air, met, walks, get("clo"), MAN, 8.0 * 3_600.0);
            let after = eight(about);
            let b = Balance::new(about, met, walks, get("clo"));
            let resting = breath_w_m2(WORK_W_M2.0, b.air_c, b.vapour_kpa);
            let lost = after.lost_kg + resting * 480.0 * KG_PER_W_MIN * skin_m2;
            assert!(
                (lost / get("water_lost_kg") - 1.0).abs() < 0.025,
                "{}: lost {lost:.2} kg",
                row.label
            );
            assert!(
                (after.core_c - get("core_c")).abs() < 0.3,
                "{}: core {:.2}",
                row.label,
                after.core_c
            );
            assert!(after.lost_kg > eight(about.out_of_the_sun()).lost_kg);
        }
    }

    /// The same against the code the examples come from, standing and walking.
    #[test]
    fn eight_hours_come_out_as_the_reference_code_has_them() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let table = library
            .item(ReferenceDomain::Humans, "eight_hours_by_the_reference_code")
            .and_then(|i| i.table())
            .unwrap();
        assert!(!table.rows.is_empty());
        for row in &table.rows {
            let get = |c: &str| table.get(&row.label, c).unwrap();
            let skin_m2 = crate::humans::warmth::skin_m2(180.0, 75.0);
            let met = get("work_w") / skin_m2 / MET_W_M2;
            let walks = Some(get("walk_m_s")).filter(|w| *w > 0.0);
            let about = air(get("air_c"), get("wind_m_s"), get("humidity"));
            let after = Heat::default().step(about, met, walks, get("clo"), MAN, 8.0 * 3_600.0);
            let b = Balance::new(about, met, walks, get("clo"));
            let resting = breath_w_m2(WORK_W_M2.0, b.air_c, b.vapour_kpa);
            let lost = after.lost_kg + resting * 480.0 * KG_PER_W_MIN * skin_m2;
            assert!(
                (lost - get("water_lost_kg")).abs() < 0.01 * get("water_lost_kg") + 0.01,
                "{}: lost {lost:.3} kg",
                row.label
            );
            // The code never lets go of heat stored before the sweat came;
            // here somebody walking in cool air does, down to what the
            // walking alone brings them to (0.024 °C less in that row).
            assert!(
                (after.core_c - get("core_c")).abs() < 0.03,
                "{}: core {:.3}",
                row.label,
                after.core_c
            );
        }
    }

    /// A week of walks and rests in mild weather: sweat that outlasts the
    /// work does not chill anybody a little more each time.
    #[test]
    fn a_week_of_coming_and_going_leaves_them_as_they_were() {
        let mild = air(16.0, 0.3, 0.85);
        let mut body = Heat::default();
        let mut days = Vec::new();
        for _ in 0..7 {
            let mut lost_kg = 0.0;
            for minute in 0..24 * 60 {
                let (met, walks, clo) = match (minute / 20) % 3 {
                    0 if minute < 16 * 60 => (3.55, Some(4.8 / 3.6), 0.36),
                    _ => (1.0, None, 1.0),
                };
                body = body.step(mild, met, walks, clo, MAN, 60.0);
                lost_kg += body.lost_kg;
                assert!(body.core_c > 36.7 && body.core_c < 38.0, "{body:?}");
            }
            days.push(lost_kg);
        }
        assert!((days[6] - days[1]).abs() < 0.02, "{days:?}");
    }

    #[test]
    fn work_stops_where_the_pack_says() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let stops = library.item(ReferenceDomain::Humans, "work_stops_at");
        assert_eq!(stops.and_then(|i| i.point()), Some(TOO_HOT_C));
    }

    #[test]
    fn how_the_time_is_cut_up_changes_nothing() {
        let hot = air(33.0, 0.5, 0.6);
        let at_once = Heat::default().step(hot, 4.0, None, 0.36, MAN, 3_600.0);
        let mut by_minute = Heat::default();
        let mut lost = 0.0;
        for _ in 0..60 {
            by_minute = by_minute.step(hot, 4.0, None, 0.36, MAN, 60.0);
            lost += by_minute.lost_kg;
        }
        assert!((at_once.core_c - by_minute.core_c).abs() < 1e-9);
        assert!((at_once.lost_kg - lost).abs() < 1e-9);
    }

    #[test]
    fn work_and_heat_make_people_sweat_and_rest_cools_them() {
        let hour = |c, met| Heat::default().step(air(c, 0.5, 0.7), met, None, 0.36, MAN, 3_600.0);
        let resting = hour(18.0, 1.0);
        assert!(resting.lost_kg < 0.02, "{resting:?}");
        assert!(resting.felt() < 0.1, "{resting:?}");
        assert!(hour(18.0, 5.0).lost_kg > 0.2);
        assert!(hour(33.0, 5.0).lost_kg > hour(18.0, 5.0).lost_kg);
        // Hard work in hot damp air is more than sweat can carry off.
        let spent = Heat::default().step(air(36.0, 0.2, 0.9), 5.0, None, 0.36, MAN, 2.0 * 3_600.0);
        assert_eq!(spent.felt(), 1.0, "{spent:?}");
        assert!(spent.over_c() > 1.2);
        let rested = spent.step(air(24.0, 1.0, 0.7), 1.0, None, 0.36, MAN, 2.0 * 3_600.0);
        assert!(rested.rectal_c < spent.rectal_c - 1.0, "{rested:?}");
        let day_after = rested.step(air(20.0, 1.0, 0.7), 1.0, None, 0.36, MAN, 86_400.0);
        assert!(day_after.felt() < 1e-6, "{day_after:?}");
    }

    #[test]
    fn a_long_step_is_a_day_that_goes_on() {
        let warm = air(28.0, 0.5, 0.7);
        let day = Heat::default().step(warm, 1.5, None, 0.36, MAN, 86_400.0);
        let week = Heat::default().step(warm, 1.5, None, 0.36, MAN, 7.0 * 86_400.0);
        assert!((week.lost_kg / day.lost_kg - 7.0).abs() < 0.01);
        assert!((week.core_c - day.core_c).abs() < 1e-6);
    }
}
