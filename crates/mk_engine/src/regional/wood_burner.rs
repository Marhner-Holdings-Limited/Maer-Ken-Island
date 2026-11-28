//! The house's log burner with a wetback (the owner's rule, 2026-10-23;
//! deviation D59).
//!
//! The island is the start of a civilisation: a house begins with a log
//! burner that cooks on its top and in its oven, heats the house and,
//! through the wetback coil behind its firebox, the hot water cylinder.
//! Gas or electric stoves come only when someone buys one and has it put
//! in. The burner's use is what New Zealand houses with each solid-fuel
//! end-use measured (BRANZ SR155, Table 3, gross energy):
//!
//! - **Cooking**, a solid-fuel range's 942 kWh a year.
//! - **Space heating**, a solid-fuel heater's 4,446 kWh a year.
//! - **Hot water**, a wetback's 908 kWh a year.
//!
//! It burns that energy as a steady rate while anyone is at home, from wood
//! someone has split (D63), at air-dry wood's net calorific value (BRANZ
//! SR141, §6.6.1). With no split wood the burner is cold, and the time at
//! home without it is counted.

use serde::{Deserialize, Serialize};

use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// The length of the year HEEP's annual figures are per (an Earth year, s).
const EARTH_YEAR_S: f64 = 365.25 * 86_400.0;
/// Specific heat capacity of liquid water in kWh / (kg * K): 4184 J / 3.6e6 J/kWh.
const WATER_HEAT_CAPACITY_KWH_PER_KG_K: f64 = 4_184.0 / 3_600_000.0;
const JOULES_PER_KWH: f64 = 3_600_000.0;

/// The figures the burner runs on, read from the packs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WoodBurnerSpec {
    /// Gross wood energy a year for cooking, space heating and the wetback
    /// (kWh).
    pub cooking_kwh_per_year: f64,
    pub heating_kwh_per_year: f64,
    pub wetback_kwh_per_year: f64,
    /// Net calorific value of air-dry wood (kWh/kg).
    pub wood_kwh_per_kg: f64,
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
        if wood_kwh_per_kg <= 0.0 || wood_kwh_per_kg.is_nan() {
            return Err("air_dry_wood_net_calorific_value must be positive".to_string());
        }
        Ok(Self {
            cooking_kwh_per_year: use_kwh("range")?,
            heating_kwh_per_year: use_kwh("heating")?,
            wetback_kwh_per_year: use_kwh("wetback")?,
            wood_kwh_per_kg,
        })
    }

    /// Wood the burner takes per second while anyone is at home (kg/s).
    pub fn burn_kg_per_s(&self) -> f64 {
        (self.cooking_kwh_per_year + self.heating_kwh_per_year + self.wetback_kwh_per_year)
            / self.wood_kwh_per_kg.max(f64::MIN_POSITIVE)
            / EARTH_YEAR_S
    }

    /// Wood the burner wants over `dt_s` (kg) when space-heating demand scales
    /// with outdoor temperature below `config.base_temp_c`.
    pub fn wanted_kg_for_outdoor_temp(
        &self,
        anyone_home: bool,
        outdoor_temp_c: f64,
        config: &HeatingDemandConfig,
        dt_s: f64,
    ) -> f64 {
        if !anyone_home
            || !(dt_s.is_finite() && dt_s > 0.0)
            || !outdoor_temp_c.is_finite()
            || !config.is_valid()
        {
            return 0.0;
        }
        let mult = config.heating_multiplier(outdoor_temp_c);
        let annual_kwh = self.cooking_kwh_per_year
            + self.heating_kwh_per_year * mult
            + self.wetback_kwh_per_year;
        annual_kwh / self.wood_kwh_per_kg.max(f64::MIN_POSITIVE) / EARTH_YEAR_S * dt_s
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

/// Parameters scaling space-heating demand with outdoor temperature.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HeatingDemandConfig {
    /// Balance temperature (°C) below which space heating is required.
    pub base_temp_c: f64,
    /// Reference degree-day temperature delta (°C) corresponding to 1.0x HEEP
    /// annual space-heating demand.
    pub design_delta_t_c: f64,
    pub min_heating_fraction: f64,
    pub max_heating_fraction: f64,
}

impl HeatingDemandConfig {
    pub fn is_valid(&self) -> bool {
        self.base_temp_c.is_finite()
            && self.design_delta_t_c.is_finite()
            && self.design_delta_t_c > 0.0
            && self.min_heating_fraction.is_finite()
            && self.min_heating_fraction >= 0.0
            && self.max_heating_fraction.is_finite()
            && self.max_heating_fraction >= self.min_heating_fraction
    }

    pub fn heating_multiplier(&self, outdoor_temp_c: f64) -> f64 {
        if !self.is_valid() || !outdoor_temp_c.is_finite() {
            return 0.0;
        }
        let raw = (self.base_temp_c - outdoor_temp_c).max(0.0) / self.design_delta_t_c;
        raw.clamp(self.min_heating_fraction, self.max_heating_fraction)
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
}

impl WoodBurner {
    pub fn new(spec: WoodBurnerSpec) -> Self {
        Self {
            spec,
            wood_burned_kg: 0.0,
            cold_s: 0.0,
        }
    }

    /// Wood the burner wants for `dt_s` (kg): none if nobody is at home.
    pub fn wanted_kg(&self, anyone_home: bool, dt_s: f64) -> f64 {
        if !anyone_home || !(dt_s.is_finite() && dt_s > 0.0) {
            return 0.0;
        }
        self.spec.burn_kg_per_s() * dt_s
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
    fn a_year_at_home_burns_heeps_solid_fuel_cooking_heating_and_wetback() {
        let mut burner = WoodBurner::new(spec());
        let mut kg = 0.0;
        for _ in 0..365 {
            let want = burner.wanted_kg(true, 86_400.0);
            burner.record(want, want, 86_400.0);
            kg += want;
        }
        // 942 + 4,446 + 908 kWh at 4.0 kWh/kg: 1,574 kg a year.
        let kwh = kg * burner.spec.wood_kwh_per_kg;
        assert!((kwh / 6_296.0 - 365.0 / 365.25).abs() < 1e-9, "{kwh} kWh");
        assert_eq!(burner.wood_burned_kg, kg);
        assert_eq!(burner.cold_s, 0.0);
        // An empty house burns nothing.
        assert_eq!(burner.wanted_kg(false, 86_400.0), 0.0);
    }

    #[test]
    fn without_split_wood_the_burner_is_cold() {
        let mut burner = WoodBurner::new(spec());
        let want = burner.wanted_kg(true, 3_600.0);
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
            let want = s.wanted_kg_for_outdoor_temp(
                true,
                10.0,
                &HeatingDemandConfig {
                    base_temp_c: 18.0,
                    design_delta_t_c: 8.0,
                    min_heating_fraction: 0.0,
                    max_heating_fraction: 2.5,
                },
                dt_s,
            );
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
    fn outdoor_temperature_scales_heating_demand_and_caps_overtemp_dump() {
        let s = spec();
        let cfg = HeatingDemandConfig {
            base_temp_c: 18.0,
            design_delta_t_c: 8.0,
            min_heating_fraction: 0.0,
            max_heating_fraction: 2.5,
        };
        let cold_want = s.wanted_kg_for_outdoor_temp(true, 2.0, &cfg, 3_600.0);
        let warm_want = s.wanted_kg_for_outdoor_temp(true, 22.0, &cfg, 3_600.0);
        assert!(cold_want > warm_want);
        assert_eq!(s.wanted_kg_for_outdoor_temp(false, 2.0, &cfg, 3_600.0), 0.0);

        let mut cyl = HotWaterCylinder::new(100.0, 80.0, 15.0, 85.0, 20.0, 0.0).unwrap();
        let step = cyl.step(5.0, 0.0, 3_600.0).unwrap();
        assert_eq!(step.end_temp_c, 85.0);
        assert!(step.dumped_kwh > 0.0);
    }
}
