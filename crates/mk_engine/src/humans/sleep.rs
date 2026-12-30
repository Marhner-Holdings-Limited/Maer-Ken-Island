//! What a night's sleep is made of, and what it takes to wake somebody (D53).
//!
//! Sleep runs in cycles of an hour and a half or so ([`CYCLES_MIN`]), each
//! light, settled and deep sleep in turns and then a stretch of dreaming.
//! How much of the night each takes is [`SHARES`]; where a sleeper goes from
//! settled sleep is [`TO_LIGHT`] and [`TO_DEEP`]. How long a visit to settled
//! or deep sleep lasts follows from those: only one length gives those
//! shares. Deep sleep is deepest when sleep pressure is highest, so most of
//! it comes early in the night (Borbély 1982, as `circadian`).
//!
//! A noise wakes a sleeper with the odds a pooled study of 237 people and
//! 109,836 noises found ([`Slumber::stirred_by`]). Every figure is in
//! `fixtures/reference/humans/sleep.json`.

use mk_core::human::BiologicalSex;
use serde::{Deserialize, Serialize};

/// Boys shout as children did in the study until about this age. A choice.
const SHOUTS_AS_A_CHILD_UNTIL: f64 = 13.0;

/// Mean length of a visit to light sleep (min).
const LIGHT_MIN: f64 = 0.9;
/// Where people go from settled sleep (% of the times they leave it). Those
/// who wake for a moment drop off again through light sleep; the rest go to
/// dreaming, which here comes at the end of the cycle.
const TO_LIGHT: f64 = 32.4 + 22.6;
const TO_DEEP: f64 = 35.0;
/// Age from which a row holds, and the % of the night spent in light,
/// settled, deep and dreaming sleep. Children sleep as the youngest row.
const SHARES: [(f64, [f64; 4]); 4] = [
    (18.0, [6.0, 51.3, 21.4, 19.8]),
    (35.0, [8.0, 52.2, 20.4, 19.3]),
    (50.0, [8.7, 52.8, 18.1, 18.7]),
    (65.0, [9.3, 53.3, 19.9, 17.7]),
];
/// Mean and spread (min) of the first cycles of the night; later ones are as
/// the last.
const CYCLES_MIN: [(f64, f64); 4] = [(95.7, 27.5), (103.3, 19.5), (97.5, 31.1), (80.7, 12.9)];
/// Hours of a usual night, for the pressure deep sleep goes by.
const USUAL_NIGHT_H: f64 = 8.0;

/// The levels (dB(A) at the ear) the study played: quieter noises woke
/// nobody it could tell, and a louder one counts as its loudest.
const HEARD_DB: std::ops::RangeInclusive<f64> = 45.0..=80.0;
/// The study's quietest nights had four noises in eight hours.
const LONGEST_QUIET_MIN: f64 = 120.0;
/// How fast a noise came up (dB/s) and how long it lasted (s): the medians.
const RISE_DB_S: f64 = 5.8;
const LASTS_S: f64 = 20.0;

/// Coefficients of the study's log odds.
const INTERCEPT: f64 = -5.5220;
const PER_DB: f64 = 0.0635;
const PER_RISE: f64 = 0.0161;
const PER_SECOND: f64 = 0.0009;
const PER_QUIET_MIN: f64 = 0.0095;
const PER_EPOCH_ASLEEP: f64 = 0.0007;
const PER_EPOCH_IN_STAGE: f64 = -0.0085;
const PER_NOISE: f64 = 0.0011;
const PER_DB_AND_NOISE: f64 = -0.0001;
const PER_NOISE_A_NIGHT: f64 = -0.0025;
const DEEP: f64 = -0.6396;
const DREAMING: f64 = -0.2155;
const PER_YEAR_OF_AGE: f64 = 0.0013;
/// The study scored sleep in stretches of half a minute.
const EPOCHS_PER_MIN: f64 = 2.0;

/// The stages of sleep, as people would name them: N1, N2, N3 and REM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    Light,
    Settled,
    Deep,
    Dreaming,
}

/// One stretch of sleep, from dropping off to waking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slumber {
    pub stage: Stage,
    /// Minutes in this stage, and until it ends by itself.
    pub in_stage_min: f64,
    left_min: f64,
    pub asleep_min: f64,
    /// Cycles finished, minutes into this one, and its length.
    pub cycles: u32,
    into_cycle_min: f64,
    cycle_min: f64,
    /// Noises heard tonight, and minutes since the last or since dropping
    /// off.
    noises: u32,
    quiet_min: f64,
}

fn shares(age_years: f64) -> [f64; 4] {
    SHARES
        .iter()
        .rev()
        .find(|(from, _)| age_years >= *from)
        .map_or(SHARES[0].1, |(_, shares)| *shares)
}

/// Mean length (min) of a visit to settled and to deep sleep, on a usual
/// night's pressure. As many visits to a stage end as begin, so a stage's
/// share of the night is how often it is gone to times how long it lasts.
fn mean_visits_min(age_years: f64) -> (f64, f64) {
    let [light, settled, deep, _] = shares(age_years);
    let to_light = TO_LIGHT / (TO_LIGHT + TO_DEEP);
    let settled_min = LIGHT_MIN * to_light * settled / light;
    let deep_min = settled_min / (1.0 - to_light) * deep / settled;
    (settled_min, deep_min)
}

/// Mean sleep pressure over a usual night after a usual day.
fn usual_pressure() -> f64 {
    use super::circadian::{NORMAL_WAKING_SLEEP_PRESSURE, SLEEP_PRESSURE_DECAY_HOURS};
    let decays = USUAL_NIGHT_H / SLEEP_PRESSURE_DECAY_HOURS;
    NORMAL_WAKING_SLEEP_PRESSURE * -(-decays).exp_m1() / decays
}

/// A length whose mean is `mean_min` and that is as likely to end in any
/// minute as in any other.
fn lasts(mean_min: f64, draw: f64) -> f64 {
    -mean_min * (1.0 - draw).max(f64::MIN_POSITIVE).ln()
}

fn cycle_lasts(cycles: u32, draws: [f64; 2]) -> f64 {
    let (mean, spread) = CYCLES_MIN[(cycles as usize).min(CYCLES_MIN.len() - 1)];
    let z = (-2.0 * (1.0 - draws[0]).max(f64::MIN_POSITIVE).ln()).sqrt()
        * (std::f64::consts::TAU * draws[1]).cos();
    mean + spread * z.clamp(-2.0, 2.0)
}

impl Slumber {
    /// Somebody drops off. `draw` gives numbers in 0..1.
    pub fn drops_off(draw: &mut impl FnMut() -> f64) -> Self {
        Self {
            stage: Stage::Light,
            in_stage_min: 0.0,
            left_min: lasts(LIGHT_MIN, draw()),
            asleep_min: 0.0,
            cycles: 0,
            into_cycle_min: 0.0,
            cycle_min: cycle_lasts(0, [draw(), draw()]),
            noises: 0,
            quiet_min: 0.0,
        }
    }

    /// Sleep on for `dt_min` under sleep pressure `pressure` (0-1).
    pub fn step(
        &mut self,
        dt_min: f64,
        age_years: f64,
        pressure: f64,
        draw: &mut impl FnMut() -> f64,
    ) {
        let shares = shares(age_years);
        let dreams_from = self.cycle_min * (1.0 - shares[3] / shares.iter().sum::<f64>());
        let (settled_min, deep_min) = mean_visits_min(age_years);
        let mut left = dt_min.max(0.0);
        self.quiet_min += left;
        while left > 0.0 {
            let dreaming = self.stage == Stage::Dreaming;
            let ends = if dreaming {
                self.cycle_min - self.into_cycle_min
            } else {
                self.left_min.min(dreams_from - self.into_cycle_min)
            }
            .max(0.0);
            let slept = ends.min(left);
            self.in_stage_min += slept;
            self.left_min -= slept;
            self.asleep_min += slept;
            self.into_cycle_min += slept;
            left -= slept;
            if slept < ends {
                return;
            }
            if dreaming {
                self.cycles += 1;
                self.into_cycle_min = 0.0;
                self.cycle_min = cycle_lasts(self.cycles, [draw(), draw()]);
                self.goes_to(Stage::Light, LIGHT_MIN, draw());
                // The next cycle's own times.
                return self.step_on(left, age_years, pressure, draw);
            }
            if self.into_cycle_min >= dreams_from {
                self.goes_to(Stage::Dreaming, 0.0, 0.0);
            } else if self.stage != Stage::Settled {
                self.goes_to(Stage::Settled, settled_min, draw());
            } else if draw() < TO_LIGHT / (TO_LIGHT + TO_DEEP) {
                self.goes_to(Stage::Light, LIGHT_MIN, draw());
            } else {
                let deep_min = deep_min * pressure.clamp(0.0, 1.0) / usual_pressure();
                self.goes_to(Stage::Deep, deep_min, draw());
            }
        }
    }

    /// The rest of a step that ran into a new cycle.
    fn step_on(
        &mut self,
        left_min: f64,
        age_years: f64,
        pressure: f64,
        draw: &mut impl FnMut() -> f64,
    ) {
        self.quiet_min -= left_min;
        self.step(left_min, age_years, pressure, draw);
    }

    fn goes_to(&mut self, stage: Stage, mean_min: f64, draw: f64) {
        self.stage = stage;
        self.in_stage_min = 0.0;
        self.left_min = lasts(mean_min, draw);
    }

    /// Half woken, they drop back to light sleep.
    pub fn lighten(&mut self, draw: f64) {
        self.goes_to(Stage::Light, LIGHT_MIN, draw);
    }

    /// Chance that a noise of `level_db` (dB(A) at the ear) wakes them.
    /// The study counted dropping back to light sleep as waking, and had
    /// nobody in light sleep to begin with: they wake as from settled sleep.
    pub fn odds_of_waking(&self, level_db: f64, age_years: f64) -> f64 {
        if level_db < *HEARD_DB.start() {
            return 0.0;
        }
        let level_db = level_db.min(*HEARD_DB.end());
        let noises = f64::from(self.noises) + 1.0;
        let log_odds = INTERCEPT
            + PER_DB * level_db
            + PER_RISE * RISE_DB_S
            + PER_SECOND * LASTS_S
            + PER_QUIET_MIN * self.quiet_min.min(LONGEST_QUIET_MIN)
            + PER_EPOCH_ASLEEP * EPOCHS_PER_MIN * self.asleep_min
            + PER_EPOCH_IN_STAGE * EPOCHS_PER_MIN * self.in_stage_min
            + (PER_NOISE + PER_DB_AND_NOISE * level_db + PER_NOISE_A_NIGHT) * noises
            + PER_YEAR_OF_AGE * age_years
            + match self.stage {
                Stage::Deep => DEEP,
                Stage::Dreaming => DREAMING,
                Stage::Light | Stage::Settled => 0.0,
            };
        1.0 / (1.0 + (-log_odds).exp())
    }

    /// A noise reaches them. Returns whether it woke them.
    pub fn stirred_by(&mut self, level_db: f64, age_years: f64, draw: f64) -> bool {
        let wakes = draw < self.odds_of_waking(level_db, age_years);
        if level_db >= *HEARD_DB.start() {
            self.noises += 1;
            self.quiet_min = 0.0;
        }
        wakes
    }
}

/// Level (dB(A)) of a shout this far (m) from whoever shouts: Pearsons,
/// Bennett & Fidell (1977), `fixtures/reference/humans/voice.json`.
pub fn shout_db(away_m: f64, sex: BiologicalSex, age_years: f64) -> f64 {
    let at_1_m = if age_years >= SHOUTS_AS_A_CHILD_UNTIL && sex == BiologicalSex::Male {
        89.0
    } else {
        82.0
    };
    at_1_m - 20.0 * away_m.max(1.0).log10()
}

/// Level (dB(A)) of a baby's cry this far from its mouth (m).
pub fn cry_db(away_m: f64) -> f64 {
    const LEVEL_DB: f64 = 90.0;
    const AT_M: f64 = 0.3;
    // Sound spreading out in the open loses 6 dB for every doubling.
    LEVEL_DB - 20.0 * (away_m.max(AT_M) / AT_M).log10()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::humans::circadian::{NORMAL_WAKING_SLEEP_PRESSURE, SLEEP_PRESSURE_DECAY_HOURS};
    use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};
    use mk_core::rng::{RngKey, RngRegistry, SubsystemId};

    const NIGHTS: u64 = 1_000;

    fn draws(night: u64) -> impl FnMut() -> f64 {
        let rng = RngRegistry::new([7; 32]);
        let mut n = 0;
        move || {
            n += 1;
            rng.gen_f64_range(RngKey::new(SubsystemId::Humans, n, 0, night), 0.0, 1.0)
        }
    }

    /// Eight hours of sleep after a usual day, minute by minute.
    fn night(seed: u64, age: f64, mut each_minute: impl FnMut(u32, &Slumber)) {
        let mut draw = draws(seed);
        let mut slumber = Slumber::drops_off(&mut draw);
        for minute in 0..8 * 60 {
            let hours = f64::from(minute) / 60.0;
            let pressure =
                NORMAL_WAKING_SLEEP_PRESSURE * (-hours / SLEEP_PRESSURE_DECAY_HOURS).exp();
            slumber.step(1.0, age, pressure, &mut draw);
            each_minute(minute, &slumber);
        }
    }

    fn table(key: &str) -> crate::validation::ReferenceTable {
        ReferenceLibrary::load(&default_reference_dir())
            .unwrap()
            .item(ReferenceDomain::Humans, key)
            .and_then(|i| i.table())
            .unwrap()
            .clone()
    }

    #[test]
    fn the_figures_are_the_packs() {
        let shares = table("sleep_stage_shares");
        for (from, row) in SHARES {
            for (stage, share) in ["n1", "n2", "n3", "rem"].iter().zip(row) {
                assert_eq!(shares.get(&format!("{from}"), stage), Some(share));
            }
        }
        let cycles = table("sleep_cycle_length");
        for (n, (mean, sd)) in CYCLES_MIN.iter().enumerate() {
            let label = format!("{}", n + 1);
            assert_eq!(cycles.get(&label, "mean"), Some(*mean));
            assert_eq!(cycles.get(&label, "sd"), Some(*sd));
        }
        let leaving = table("leaving_stage_2");
        let to = |stage: &str| leaving.get(stage, "percent").unwrap();
        assert_eq!(to("n1") + to("wake"), TO_LIGHT);
        assert_eq!(to("n3"), TO_DEEP);
        let odds = table("awakening_by_noise");
        for (label, value) in [
            ("intercept", INTERCEPT),
            ("max_spl_road", PER_DB),
            ("rise_time", PER_RISE),
            ("noise_duration_s", PER_SECOND),
            ("noise_free_interval_min", PER_QUIET_MIN),
            ("elapsed_sleep_epochs", PER_EPOCH_ASLEEP),
            ("elapsed_in_stage_epochs", PER_EPOCH_IN_STAGE),
            ("noise_number", PER_NOISE),
            ("max_spl_by_noise_number", PER_DB_AND_NOISE),
            ("noises_per_night", PER_NOISE_A_NIGHT),
            ("stage_s3", DEEP),
            ("rem", DREAMING),
            ("age_years", PER_YEAR_OF_AGE),
        ] {
            assert_eq!(odds.get(label, "coefficient"), Some(value), "{label}");
        }
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let point = |key: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .and_then(|i| i.point())
                .unwrap()
        };
        assert_eq!(point("stage_1_visit_min"), LIGHT_MIN);
        let voice = |who: &str| {
            library
                .item(ReferenceDomain::Humans, "voice_level_at_1_m")
                .and_then(|i| i.table())
                .and_then(|t| t.get("shout", who))
                .unwrap()
        };
        use mk_core::human::BiologicalSex::{Female, Male};
        assert_eq!(shout_db(1.0, Male, 30.0), voice("men"));
        assert_eq!(shout_db(1.0, Female, 30.0), voice("women"));
        assert_eq!(shout_db(1.0, Male, 8.0), voice("children"));
        assert!((shout_db(1.0, Male, 30.0) - shout_db(2.0, Male, 30.0) - 6.02).abs() < 0.01);
        assert!((cry_db(0.3) - point("infant_cry_db_at_30_cm")).abs() < 1e-9);
        assert!((cry_db(0.6) - cry_db(0.3) + 6.02).abs() < 0.01);
    }

    #[test]
    fn a_night_has_as_much_of_each_stage_as_was_measured() {
        for (age, row) in SHARES {
            let mut minutes = [0.0; 4];
            for seed in 0..NIGHTS {
                night(seed, age, |_, s| minutes[s.stage as usize] += 1.0);
            }
            let slept: f64 = minutes.iter().sum();
            for (stage, share) in row.iter().enumerate() {
                let measured = share / row.iter().sum::<f64>() * 100.0;
                let ours = minutes[stage] / slept * 100.0;
                assert!(
                    (ours - measured).abs() < 3.0,
                    "at {age}, stage {stage}: {ours:.1}% against {measured:.1}%"
                );
            }
        }
    }

    /// Not fitted: the visits were counted in one study and the shares
    /// measured in others.
    #[test]
    fn people_settle_about_as_often_as_was_counted() {
        let counted = table("stage_visits_per_night").get("n2", "mean").unwrap();
        let [_, settled, _, _] = shares(38.0);
        let slept = 394.6;
        let visits = slept * settled / 100.0 / mean_visits_min(38.0).0;
        assert!(
            (visits / counted - 1.0).abs() < 0.15,
            "{visits:.0} visits against {counted}"
        );
    }

    #[test]
    fn deep_sleep_comes_early_and_dreaming_after_an_hour_or_more() {
        let (mut early, mut late) = (0, 0);
        let mut first_dream = Vec::new();
        for seed in 0..NIGHTS {
            let mut dreamt = false;
            night(seed, 30.0, |minute, s| {
                if s.stage == Stage::Deep {
                    early += u32::from(minute < 160);
                    late += u32::from(minute >= 320);
                }
                if s.stage == Stage::Dreaming && !dreamt {
                    dreamt = true;
                    first_dream.push(minute);
                }
            });
        }
        assert!(early > 2 * late, "{early} against {late}");
        first_dream.sort();
        let median = first_dream[first_dream.len() / 2];
        assert!((60..=100).contains(&median), "{median} min");
    }

    #[test]
    fn a_louder_noise_wakes_more_and_deep_sleep_is_harder_to_break() {
        let mut slumber = Slumber::drops_off(&mut draws(0));
        slumber.stage = Stage::Settled;
        slumber.asleep_min = 200.0;
        let at = |s: &Slumber, db: f64| s.odds_of_waking(db, 30.0);
        assert_eq!(at(&slumber, 40.0), 0.0);
        assert!(at(&slumber, 50.0) < at(&slumber, 60.0));
        assert!(at(&slumber, 60.0) < at(&slumber, 75.0));
        assert_eq!(at(&slumber, 80.0), at(&slumber, 120.0));
        let settled = at(&slumber, 65.0);
        slumber.stage = Stage::Dreaming;
        let dreaming = at(&slumber, 65.0);
        slumber.stage = Stage::Deep;
        let deep = at(&slumber, 65.0);
        assert!(deep < dreaming && dreaming < settled);
    }

    #[test]
    fn people_get_used_to_a_noise_that_keeps_coming() {
        let mut slumber = Slumber::drops_off(&mut draws(0));
        slumber.quiet_min = 90.0;
        let first = slumber.odds_of_waking(65.0, 30.0);
        assert!(!slumber.stirred_by(65.0, 30.0, 1.0));
        assert!(slumber.odds_of_waking(65.0, 30.0) < first);
        assert!(slumber.stirred_by(65.0, 30.0, 0.0));
    }

    #[test]
    fn one_long_step_sleeps_as_long_as_many_short_ones() {
        let mut draw = draws(3);
        let mut slumber = Slumber::drops_off(&mut draw);
        slumber.step(300.0, 30.0, 0.3, &mut draw);
        assert!((slumber.asleep_min - 300.0).abs() < 1e-9);
        assert!((slumber.quiet_min - 300.0).abs() < 1e-9);
        assert!(slumber.cycles >= 2);
    }
}
