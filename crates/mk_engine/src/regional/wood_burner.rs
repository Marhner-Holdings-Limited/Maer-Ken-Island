//! The house's log burner with a wetback (the owner's rule, 2026-10-23;
//! deviation D59).
//!
//! The island is the start of a civilisation: a house begins with a log
//! burner that cooks on its top and in its oven, warms the lounge and,
//! through the wetback coil behind its firebox, the hot water cylinder.
//! Gas or electric stoves come only when someone buys one and has it put
//! in. The burner's use is what New Zealand houses with each solid-fuel
//! end-use measured (BRANZ SR155, Table 3, gross energy):
//!
//! - **Cooking**, a solid-fuel range's 942 kWh a year, shared among the 2.90
//!   people such houses held, so a meal takes wood by how much is cooked.
//! - **Hot water**, a wetback's 908 kWh a year, as a steady rate while anyone
//!   is at home.
//!
//! Whoever sits down first cooks for everyone at home, for as long as
//! Americans spend preparing what they eat, and then they eat (`Kitchen`).
//! With no split wood they eat it as it is. The room is
//! heated when somebody awake at home would be cold without it: then the fire
//! burns what the room loses (HEEP's heat loss of a post-1978 house, per
//! square metre), through an enclosed burner's 60%, to hold the 18.8 °C such
//! rooms were measured at. The rest of the house stays as cold as it is
//! outdoors. All of it is wood someone has split (D63), at air-dry wood's
//! net calorific value (BRANZ SR141, §6.6.1). With no split wood the burner
//! is cold, and the time at home without it is counted.

use serde::{Deserialize, Serialize};

use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// The length of the year HEEP's annual figures are per (an Earth year, s).
const DAYS_PER_YEAR: f64 = 365.25;
const EARTH_YEAR_S: f64 = DAYS_PER_YEAR * 86_400.0;
/// Specific heat capacity of liquid water in kWh / (kg * K): 4184 J / 3.6e6 J/kWh.
const WATER_HEAT_CAPACITY_KWH_PER_KG_K: f64 = 4_184.0 / 3_600_000.0;
const JOULES_PER_KWH: f64 = 3_600_000.0;

/// The figures the burner runs on, read from the packs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WoodBurnerSpec {
    /// Gross wood energy to cook what one person eats in a day (kWh).
    #[serde(default)]
    pub cooking_kwh_per_person_day: f64,
    /// Time it takes somebody to prepare it (s).
    #[serde(default)]
    pub cooking_s_per_person_day: f64,
    /// Effort of doing so (MET).
    #[serde(default)]
    pub cooking_met: f64,
    /// Gross wood energy a year a house heated by wood burns to keep warm
    /// (kWh): what a woodstore is filled by, not what a cold room takes.
    #[serde(default)]
    pub heating_kwh_per_year: f64,
    /// Gross wood energy a year for the wetback (kWh).
    pub wetback_kwh_per_year: f64,
    /// Net calorific value of air-dry wood (kWh/kg).
    pub wood_kwh_per_kg: f64,
    /// Heat a house loses per square metre of floor for each degree it is
    /// warmer than outdoors (W/(m²·K)).
    #[serde(default)]
    pub loss_w_m2_k: f64,
    /// Share of the wood's energy that warms the room.
    #[serde(default)]
    pub efficiency: f64,
    /// How warm the burner keeps its room (°C).
    #[serde(default)]
    pub room_c: f64,
}

impl WoodBurnerSpec {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let d = ReferenceDomain::Industry;
        let use_kwh = |label: &str| {
            library
                .item(d, "household_solid_fuel_end_uses")
                .and_then(|i| i.table())
                .and_then(|t| t.get(label, "annual_kwh"))
                .ok_or_else(|| format!("household_solid_fuel_end_uses/{label}"))
        };
        let wood_kwh_per_kg = library
            .item(d, "air_dry_wood_net_calorific_value")
            .and_then(|i| i.point())
            .ok_or("air_dry_wood_net_calorific_value")?;
        let heating = |label: &str| {
            library
                .item(d, "house_heating")
                .and_then(|i| i.table())
                .and_then(|t| t.get(label, "value"))
                .ok_or_else(|| format!("house_heating/{label}"))
        };
        let occupants = library
            .item(d, "measured_house_occupants")
            .and_then(|i| i.point())
            .filter(|n| *n > 0.0)
            .ok_or("measured_house_occupants")?;
        let preparation_h = library
            .item(d, "food_preparation")
            .and_then(|i| i.table())
            .and_then(|t| t.get("everybody", "hours"))
            .ok_or("food_preparation/everybody")?;
        if wood_kwh_per_kg <= 0.0 || wood_kwh_per_kg.is_nan() {
            return Err("air_dry_wood_net_calorific_value must be positive".to_string());
        }
        Ok(Self {
            cooking_kwh_per_person_day: use_kwh("range")? / DAYS_PER_YEAR / occupants,
            cooking_s_per_person_day: preparation_h * 3_600.0,
            cooking_met: library
                .item(d, "cooking_met")
                .and_then(|i| i.point())
                .ok_or("cooking_met")?,
            heating_kwh_per_year: use_kwh("heating")?,
            wetback_kwh_per_year: use_kwh("wetback")?,
            wood_kwh_per_kg,
            loss_w_m2_k: heating("heat_loss_w_per_m2_k")?,
            efficiency: heating("enclosed_burner_efficiency")?,
            room_c: heating("enclosed_burner_room_c")?,
        })
    }

    /// Wood energy (kWh) that keeps `room_m2` warm for `dt_s` with it
    /// `outdoors_c` outside.
    pub fn heating_kwh(&self, room_m2: f64, outdoors_c: f64, dt_s: f64) -> f64 {
        if self.efficiency <= 0.0 {
            return 0.0;
        }
        let lost_w = self.loss_w_m2_k * room_m2 * (self.room_c - outdoors_c).max(0.0);
        lost_w / self.efficiency * dt_s / JOULES_PER_KWH
    }

    /// Wood to cook what `days` people eat in a day (kg).
    pub fn cooking_kg(&self, days: f64) -> f64 {
        self.cooking_kwh_per_person_day * days / self.wood_kwh_per_kg.max(f64::MIN_POSITIVE)
    }

    /// Wood the burner takes per second for hot water while anyone is at
    /// home (kg/s).
    pub fn burn_kg_per_s(&self) -> f64 {
        self.wetback_kwh_per_year / self.wood_kwh_per_kg.max(f64::MIN_POSITIVE) / EARTH_YEAR_S
    }

    /// Wood a house burns to keep warm, averaged over the year (kg/s).
    pub fn heating_kg_per_s(&self) -> f64 {
        self.heating_kwh_per_year / self.wood_kwh_per_kg.max(f64::MIN_POSITIVE) / EARTH_YEAR_S
    }

    /// Wetback thermal energy delivered to the hot-water cylinder (kWh) over
    /// `dt_s` given `burned_kg` of `wanted_kg`.
    pub fn wetback_heat_kwh(&self, wanted_kg: f64, burned_kg: f64, dt_s: f64) -> f64 {
        if !(wanted_kg.is_finite()
            && wanted_kg > 0.0
            && burned_kg.is_finite()
            && burned_kg > 0.0
            && dt_s.is_finite()
            && dt_s > 0.0)
        {
            return 0.0;
        }
        let frac = (burned_kg / wanted_kg).clamp(0.0, 1.0);
        self.wetback_kwh_per_year * (dt_s / EARTH_YEAR_S) * frac
    }
}

/// Result of stepping [`HotWaterCylinder`].
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct CylinderStep {
    pub delivered_kwh: f64,
    pub shortfall_kwh: f64,
    pub standby_loss_kwh: f64,
    pub dumped_kwh: f64,
    pub end_temp_c: f64,
}

/// Wetback-heated hot-water cylinder with thermal capacity, ambient standby
/// loss, and temperature-clamped energy conservation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HotWaterCylinder {
    pub volume_l: f64,
    pub min_temp_c: f64,
    pub max_temp_c: f64,
    pub ambient_temp_c: f64,
    pub standby_loss_w_per_k: f64,
    pub temp_c: f64,
    pub energy_added_kwh: f64,
    pub energy_drawn_kwh: f64,
    pub standby_loss_kwh: f64,
    pub dumped_kwh: f64,
}

impl HotWaterCylinder {
    pub fn new(
        volume_l: f64,
        initial_temp_c: f64,
        min_temp_c: f64,
        max_temp_c: f64,
        ambient_temp_c: f64,
        standby_loss_w_per_k: f64,
    ) -> Result<Self, String> {
        if !volume_l.is_finite()
            || volume_l <= 0.0
            || !initial_temp_c.is_finite()
            || !min_temp_c.is_finite()
            || !max_temp_c.is_finite()
            || min_temp_c >= max_temp_c
            || !ambient_temp_c.is_finite()
            || !standby_loss_w_per_k.is_finite()
            || standby_loss_w_per_k < 0.0
        {
            return Err("invalid hot-water cylinder parameters".to_string());
        }
        Ok(Self {
            volume_l,
            min_temp_c,
            max_temp_c,
            ambient_temp_c,
            standby_loss_w_per_k,
            temp_c: initial_temp_c.clamp(min_temp_c, max_temp_c),
            energy_added_kwh: 0.0,
            energy_drawn_kwh: 0.0,
            standby_loss_kwh: 0.0,
            dumped_kwh: 0.0,
        })
    }

    /// Thermal capacity of the water volume (kWh / K).
    pub fn thermal_capacity_kwh_per_k(&self) -> f64 {
        self.volume_l * WATER_HEAT_CAPACITY_KWH_PER_KG_K
    }

    /// Usable thermal energy stored above `min_temp_c` (kWh).
    pub fn stored_energy_kwh(&self) -> f64 {
        (self.temp_c - self.min_temp_c).max(0.0) * self.thermal_capacity_kwh_per_k()
    }

    /// Advances the cylinder by `dt_s`, adding `wetback_heat_kwh`, applying
    /// ambient standby loss, and serving `draw_kwh`.
    pub fn step(
        &mut self,
        wetback_heat_kwh: f64,
        draw_kwh: f64,
        dt_s: f64,
    ) -> Result<CylinderStep, String> {
        if !wetback_heat_kwh.is_finite()
            || wetback_heat_kwh < 0.0
            || !draw_kwh.is_finite()
            || draw_kwh < 0.0
            || !dt_s.is_finite()
            || dt_s < 0.0
        {
            return Err("cylinder step inputs must be finite and non-negative".to_string());
        }

        let cap = self.thermal_capacity_kwh_per_k();
        let max_stored = (self.max_temp_c - self.min_temp_c) * cap;

        // 1. Add wetback heat and dump any excess above max_temp_c.
        let mut stored = self.stored_energy_kwh() + wetback_heat_kwh;
        self.energy_added_kwh += wetback_heat_kwh;
        let dumped_kwh = if stored > max_stored {
            let excess = stored - max_stored;
            stored = max_stored;
            self.dumped_kwh += excess;
            excess
        } else {
            0.0
        };

        // 2. Ambient standby loss (never cools below ambient or min_temp_c).
        let temp_after_heat = self.min_temp_c + stored / cap;
        let floor_temp = self
            .ambient_temp_c
            .max(self.min_temp_c)
            .min(self.max_temp_c);
        let max_loss = (temp_after_heat - floor_temp).max(0.0) * cap;
        let raw_loss =
            (temp_after_heat - self.ambient_temp_c).max(0.0) * self.standby_loss_w_per_k * dt_s
                / JOULES_PER_KWH;
        let standby_loss_kwh = raw_loss.min(max_loss);
        stored -= standby_loss_kwh;
        self.standby_loss_kwh += standby_loss_kwh;

        // 3. Serve hot-water draw.
        let delivered_kwh = draw_kwh.min(stored);
        let shortfall_kwh = draw_kwh - delivered_kwh;
        stored -= delivered_kwh;
        self.energy_drawn_kwh += delivered_kwh;

        self.temp_c = (self.min_temp_c + stored / cap).clamp(self.min_temp_c, self.max_temp_c);

        Ok(CylinderStep {
            delivered_kwh,
            shortfall_kwh,
            standby_loss_kwh,
            dumped_kwh,
            end_temp_c: self.temp_c,
        })
    }
}

/// The burner: what it has burned, and the time it was cold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WoodBurner {
    pub spec: WoodBurnerSpec,
    /// Air-dry wood burned so far (kg).
    pub wood_burned_kg: f64,
    /// Seconds someone was at home with no split wood to burn.
    pub cold_s: f64,
    /// Whether it is warming the room now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub heating: bool,
    #[serde(default, skip_serializing_if = "Kitchen::is_bare")]
    pub kitchen: Kitchen,
}

/// What is on the stove, and what is cooked and waiting to be eaten.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Kitchen {
    /// Cooked food nobody has eaten yet (kg), still part of the pantry.
    pub cooked_kg: f64,
    pub on_the_stove: Option<Dish>,
}

/// Food being cooked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dish {
    pub food_kg: f64,
    /// Work (s) and wood (kg) it still needs.
    pub left_s: f64,
    pub wood_left_kg: f64,
    /// When somebody last saw to it, so that two cooks are no quicker.
    pub tended_at_s: u64,
}

impl Kitchen {
    fn is_bare(&self) -> bool {
        *self == Self::default()
    }
}

impl WoodBurner {
    pub fn new(spec: WoodBurnerSpec) -> Self {
        Self {
            spec,
            wood_burned_kg: 0.0,
            cold_s: 0.0,
            heating: false,
            kitchen: Kitchen::default(),
        }
    }

    /// Wood the burner wants for `dt_s` (kg), with `heating_kwh` to warm the
    /// room: none if nobody is at home.
    pub fn wanted_kg(&self, anyone_home: bool, heating_kwh: f64, dt_s: f64) -> f64 {
        if !anyone_home || !(dt_s.is_finite() && dt_s > 0.0) {
            return 0.0;
        }
        self.spec.burn_kg_per_s() * dt_s
            + heating_kwh.max(0.0) / self.spec.wood_kwh_per_kg.max(f64::MIN_POSITIVE)
    }

    /// Record a step that burned `burned_kg` of the `wanted_kg` it wanted
    /// over `dt_s`: any shortfall is time with the burner cold.
    pub fn record(&mut self, wanted_kg: f64, burned_kg: f64, dt_s: f64) {
        self.wood_burned_kg += burned_kg.max(0.0);
        if wanted_kg > 0.0 && burned_kg < wanted_kg {
            self.cold_s += dt_s * (1.0 - burned_kg.max(0.0) / wanted_kg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> WoodBurnerSpec {
        let library = ReferenceLibrary::load(&crate::validation::default_reference_dir()).unwrap();
        WoodBurnerSpec::from_reference(&library).unwrap()
    }

    #[test]
    fn a_year_at_home_burns_heeps_wetback_and_a_house_cooks_as_heeps_did() {
        let mut burner = WoodBurner::new(spec());
        let mut kg = 0.0;
        for _ in 0..365 {
            let want = burner.wanted_kg(true, 0.0, 86_400.0);
            burner.record(want, want, 86_400.0);
            kg += want;
        }
        // 908 kWh at 4.0 kWh/kg: 227 kg a year.
        let kwh = kg * burner.spec.wood_kwh_per_kg;
        assert!((kwh / 908.0 - 365.0 / 365.25).abs() < 1e-9, "{kwh} kWh");
        // A house of 2.90 eating all year cooks on 942 kWh, and two people
        // on less.
        let cooked = burner.spec.cooking_kg(2.90 * 365.25) * burner.spec.wood_kwh_per_kg;
        assert!((cooked - 942.0).abs() < 1e-9, "{cooked} kWh");
        assert_eq!(burner.wood_burned_kg, kg);
        assert_eq!(burner.cold_s, 0.0);
        // An empty house burns nothing.
        assert_eq!(burner.wanted_kg(false, 5.0, 86_400.0), 0.0);
    }

    #[test]
    fn without_split_wood_the_burner_is_cold() {
        let mut burner = WoodBurner::new(spec());
        let want = burner.wanted_kg(true, 1.0, 3_600.0);
        burner.record(want, 0.25 * want, 3_600.0);
        assert!((burner.cold_s - 2_700.0).abs() < 1e-9);
        assert_eq!(burner.wood_burned_kg, 0.25 * want);
    }

    #[test]
    fn hot_water_cylinder_conserves_energy_and_tracks_standby_loss() {
        let s = spec();
        let mut cyl = HotWaterCylinder::new(180.0, 20.0, 15.0, 85.0, 18.0, 1.5).unwrap();
        let initial_stored = cyl.stored_energy_kwh();

        // Warm cylinder for 24 hours with wetback heat and periodic draws.
        let dt_s = 3_600.0;
        for hour in 0..24 {
            let want = s.burn_kg_per_s() * dt_s;
            let wetback = s.wetback_heat_kwh(want, want, dt_s);
            let draw = if hour == 7 || hour == 19 { 0.5 } else { 0.0 };
            cyl.step(wetback, draw, dt_s).unwrap();
        }

        let lhs = initial_stored + cyl.energy_added_kwh;
        let rhs =
            cyl.stored_energy_kwh() + cyl.energy_drawn_kwh + cyl.standby_loss_kwh + cyl.dumped_kwh;
        assert!((lhs - rhs).abs() < 1e-9, "energy mismatch: {lhs} vs {rhs}");
        assert!(cyl.standby_loss_kwh > 0.0);
        assert!(cyl.energy_drawn_kwh > 0.0);

        // Serde round-trip preserves exact state.
        let json = serde_json::to_string(&cyl).unwrap();
        let decoded: HotWaterCylinder = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, cyl);
    }

    #[test]
    fn a_full_cylinder_dumps_what_it_cannot_hold() {
        let mut cyl = HotWaterCylinder::new(100.0, 80.0, 15.0, 85.0, 20.0, 0.0).unwrap();
        let step = cyl.step(5.0, 0.0, 3_600.0).unwrap();
        assert_eq!(step.end_temp_c, 85.0);
        assert!(step.dumped_kwh > 0.0);
    }

    /// The fire burns what the room loses, more the colder it is out, and
    /// nothing when it is as warm out as in.
    #[test]
    fn the_fire_burns_what_the_room_loses() {
        let s = spec();
        // 25 m² at 3.8 W/(m²·K), 10 °C colder out, from a 60% burner.
        let hour = s.heating_kwh(25.0, s.room_c - 10.0, 3_600.0);
        assert!((hour - 25.0 * 3.8 * 10.0 / 0.6 / 1_000.0).abs() < 1e-9);
        assert!(s.heating_kwh(25.0, 0.0, 3_600.0) > hour);
        assert_eq!(s.heating_kwh(25.0, 25.0, 3_600.0), 0.0);
    }
}
