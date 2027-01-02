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
