//! The coupled regional physical tick (Phase 2 Task 6): the island's
//! climate, weather, ocean, tides and hydrology stepped together,
//! deterministically, from the geophysics and the zonal background.
//!
//! Step order: zonal background → boundary forcing (stored in the state;
//! callers never pass one) → insolation → tides → climate (+ diurnal
//! cycle) → synoptic systems → weather (+ orographic rain + synoptic
//! modulation) → hydrology on the land cells → river water to the coarse
//! ocean → ocean. Geophysics (terrain) is static until Phase 4's slow
//! cadence; its hook is a no-op here.
//!
//! Grids: climate, weather, ocean, tides and insolation are **coarse**
//! (160 × 200); hydrology is **medium** (960 × 1,200) over the land only.
//! Nothing here allocates a planetary grid.

use serde::{Deserialize, Serialize};
use std::sync::Arc;

use mk_core::canon::CanonLocked;
use mk_core::flux::Ledger;
use mk_core::grid::Grid2;
use mk_core::time::Tick;
use mk_island::{DomainLevel, IslandDomain, RegionalBoundaryState};

use super::boundary::{sample_regional_boundaries, sample_regional_boundaries_with_background};
use super::climate::{
    coarse_latitudes, diurnal_offset_k, diurnal_range_k, regional_coriolis, step_regional_climate,
    DiurnalForcing, DiurnalSurface,
};
use super::geophysics::{
    bootstrap_regional_geophysics, RegionalGeophysics, RegionalGeophysicsError,
};
use super::hydrology::{
    bootstrap_regional_hydrology, discharge_m3_s, freshwater_to_coarse_ocean_kg,
    route_to_coarse_sea, step_regional_hydrology_diverted, Diversion, FlowNetwork,
};
use super::industry::flow_duration::RiverFlowRecord;
use super::levels::aggregate_medium_to_coarse;
use super::ocean::step_regional_ocean;
use super::synoptic::{apply_synoptic, SynopticState};
use super::tides::step_regional_tides;
use super::weather::{apply_orographic_precipitation, step_regional_weather};
use super::zonal::{ZonalBackgroundState, DEFAULT_BAND_COUNT};
use crate::climate::{ClimateForcing, ClimateState, Climatology};
use crate::hydrology::HydrologyState;
use crate::insolation::{step_insolation_on, InsolationField};
use crate::ocean::{OceanColumn, OceanForcing, OceanState};
use crate::tides::TidalState;
use crate::weather::WeatherState;

/// Climate steps per orbit during bootstrap spin-up (ten simulated days
/// each on the canon year), as the planetary world's spin-up.
const SPIN_UP_STEPS_PER_ORBIT: usize = 54;
/// Orbits of bootstrap spin-up: the first settles thermal inertia, the
/// second fills the climatology.
const SPIN_UP_ORBITS: usize = 2;
const SECONDS_PER_DAY: f64 = 86_400.0;

#[derive(Debug, Clone, PartialEq)]
pub enum RegionalPhysicalError {
    Geophysics(RegionalGeophysicsError),
    /// A field went non-finite: the named quantity.
    NonFinite(&'static str),
}

impl std::fmt::Display for RegionalPhysicalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Geophysics(e) => write!(f, "geophysics: {e:?}"),
            Self::NonFinite(what) => write!(f, "non-finite {what}"),
        }
    }
}

impl std::error::Error for RegionalPhysicalError {}

impl From<RegionalGeophysicsError> for RegionalPhysicalError {
    fn from(e: RegionalGeophysicsError) -> Self {
        Self::Geophysics(e)
    }
}

/// Everything the island's physical systems carry between steps.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionalPhysicalState {
    pub geophysics: RegionalGeophysics,
    pub zonal_background: ZonalBackgroundState,
    /// This step's edge forcing: the state owns it.
    pub boundaries: RegionalBoundaryState,
    /// Instantaneous top-of-atmosphere insolation (W/m², coarse); a cell
    /// is in daylight where it is positive.
    pub insolation: InsolationField,
    /// Daily-mean climate (coarse).
    pub climate: ClimateState,
    /// Instantaneous departure from the daily mean (K, coarse): add to
    /// `climate.surface_temperature` for the temperature now.
    pub diurnal_offset_k: Grid2<f64>,
    pub synoptic: SynopticState,
    pub weather: WeatherState,
    /// Medium grid.
    pub hydrology: HydrologyState,
    pub ocean: OceanState,
    pub tides: TidalState,
    /// Annual-mean temperature and rain per coarse cell.
    pub climatology: Climatology,
    /// The last step's flux entries (tidal dissipation).
    pub ledger: Ledger,
    pub sim_time_seconds: f64,
    // Derived from the terrain, rebuilt if absent.
    elevation_coarse_m: Grid2<f64>,
    geothermal_coarse_w_m2: Grid2<f64>,
    diurnal_surface: DiurnalSurface,
    network: FlowNetwork,
    /// Fresh water the last step carried into the coarse ocean (kg).
    pub river_water_to_ocean_kg: f64,
    /// Flow-duration curves of the perennial river cells over the spin-up's
    /// last orbit. Empty in a state saved before they were recorded.
    #[serde(default)]
    pub river_flows: RiverFlowRecord,
    /// Water taken out of rivers and returned downstream, as the island's
    /// plants run (set by whoever runs them before each step).
    #[serde(default)]
    pub diversions: Vec<Diversion>,
    /// The fraction of its equilibrium vapour the air still carries in each
    /// coarse cell after the slopes upwind wrung their rain out of it
    /// (`weather::apply_orographic_precipitation`). Absent in a state saved
    /// before it was kept, until the next weather step; until then the
    /// humidity reads it as 1, the undepleted air. Not in the digest: it
    /// follows from the wind and terrain, which are.
    #[serde(default)]
    pub vapour_remaining: Option<Grid2<f64>>,
}

fn finite(grid: &Grid2<f64>, what: &'static str) -> Result<(), RegionalPhysicalError> {
    if grid.data().iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(RegionalPhysicalError::NonFinite(what))
    }
}

/// The sunlight above each coarse cell with the sun where it now is.
fn sunlight(
    canon: &CanonLocked,
    domain: &IslandDomain,
    orbit: &crate::orbit::OrbitState,
    rotation: &crate::rotation::RotationState,
    dt: f64,
) -> InsolationField {
    let coarse = DomainLevel::Coarse;
    let spec = domain.storage_spec(coarse);
    let latitudes = coarse_latitudes(domain);
    let longitudes: Vec<f64> = (0..spec.nlon)
        .map(|c| domain.longitude_rad_for_col(coarse, c))
        .collect();
    step_insolation_on(
        canon,
        orbit,
        rotation,
        &spec,
        &latitudes,
        &longitudes,
        &|_| domain.cell_area_m2(coarse),
        dt,
        &mut Ledger::new(),
    )
}

impl RegionalPhysicalState {
    /// Mean elevation per coarse cell (m), derived from the terrain when
    /// the state is built. Readable because the coarse grids — climate,
    /// weather — are indexed against it, and anything editing one of them
    /// needs the height of the cell it is editing.
    pub fn elevation_coarse_m(&self) -> &Grid2<f64> {
        &self.elevation_coarse_m
    }

    /// Generate the island's geophysics for `seed`, then spin the physical
    /// systems up through two orbits so the world starts on its seasonal
    /// cycle with a climatology, running rivers and full lakes. The
    /// returned state is at `sim_time_seconds = 0` (the same orbital phase
    /// the spin-up ended at).
    pub fn bootstrap(
        canon: &Arc<CanonLocked>,
        domain: &IslandDomain,
        seed: [u8; 32],
    ) -> Result<Self, RegionalPhysicalError> {
        let provisional = sample_regional_boundaries(seed, canon, domain, 0.0);
        let geophysics = bootstrap_regional_geophysics(canon, domain, &provisional, seed)?;
        Self::from_geophysics(canon, domain, seed, geophysics)
    }

    /// As [`bootstrap`](Self::bootstrap) for geophysics already generated.
    pub fn from_geophysics(
        canon: &Arc<CanonLocked>,
        domain: &IslandDomain,
        seed: [u8; 32],
        geophysics: RegionalGeophysics,
    ) -> Result<Self, RegionalPhysicalError> {
        let coarse = DomainLevel::Coarse;
        let spec = domain.storage_spec(coarse);
        let elevation_coarse_m = aggregate_medium_to_coarse(&geophysics.elevation_m, domain);
        let geothermal_coarse_w_m2 = geophysics.volcanism.heat_flux_w_m2(&spec);
        let zonal_background = ZonalBackgroundState::bootstrap(canon, DEFAULT_BAND_COUNT);
        let boundaries =
            sample_regional_boundaries_with_background(seed, canon, domain, &zonal_background, 0.0);
        let network = FlowNetwork::build(&geophysics.elevation_m);
        let hydrology = bootstrap_regional_hydrology(&network, domain);
        let diurnal_surface =
            DiurnalSurface::from_elevation(&elevation_coarse_m, domain.cell_size_m(coarse));
        let synoptic = SynopticState::bootstrap(seed, &zonal_background, domain, canon);

        let mut ledger = Ledger::new();
        let tides = step_regional_tides(canon, 0.0, 0, domain, &elevation_coarse_m, &mut ledger);
        let mut state = Self {
            geophysics,
            zonal_background,
            boundaries,
            insolation: InsolationField {
                toa_w_m2: Grid2::new(&spec, 0.0),
                band1: Grid2::new(&spec, 0.0),
                band2: Grid2::new(&spec, 0.0),
            },
            climate: ClimateState::default_for_grid(&spec),
            diurnal_offset_k: Grid2::new(&spec, 0.0),
            synoptic,
            weather: WeatherState::new(&spec),
            hydrology,
            ocean: OceanState {
                columns: Grid2::new(&spec, OceanColumn::new(0.0, 0.0, 0.0)),
                currents: Grid2::new(
                    &spec,
                    crate::ocean::OceanVelocity {
                        u_east: 0.0,
                        v_north: 0.0,
                    },
                ),
                heat_absorbed_w_m2: 0.0,
                heat_released_w_m2: 0.0,
                water_gained_mm_day: 0.0,
                water_lost_mm_day: 0.0,
            },
            tides,
            climatology: Climatology::default(),
            ledger,
            sim_time_seconds: 0.0,
            elevation_coarse_m,
            geothermal_coarse_w_m2,
            diurnal_surface,
            network,
            river_water_to_ocean_kg: 0.0,
            river_flows: RiverFlowRecord::default(),
            vapour_remaining: None,
            diversions: Vec::new(),
        };

        // Settle straight to equilibrium at t = 0, as the planetary world
        // does, then spin through the orbits.
        state.settle(canon, domain, seed);
        let dt = canon.orbital_period_s / SPIN_UP_STEPS_PER_ORBIT as f64;
        let steps = SPIN_UP_ORBITS * SPIN_UP_STEPS_PER_ORBIT;
        // The last orbit's river flows, land cells only.
        let land: Vec<usize> = state
            .geophysics
            .elevation_m
            .data()
            .iter()
            .enumerate()
            .filter(|(_, &h)| h > 0.0)
            .map(|(i, _)| i)
            .collect();
        let mut year: Vec<Vec<f32>> = Vec::with_capacity(SPIN_UP_STEPS_PER_ORBIT);
        for step in 1..=steps {
            state.step(canon, domain, seed, step as f64 * dt, 0, dt as u64)?;
            if step > steps - SPIN_UP_STEPS_PER_ORBIT {
                let cols = state.hydrology.runoff.nlon();
                year.push(
                    land.iter()
                        .map(|&i| {
                            discharge_m3_s(&state.hydrology, domain, i / cols, i % cols) as f32
                        })
                        .collect(),
                );
            }
        }
        state.river_flows = RiverFlowRecord::from_year_at(&year, &land);
        // The planetary world starts at t = 0 on the spun-up state; the
        // orbital phase is the same.
        state.sim_time_seconds = 0.0;
        state.zonal_background.sim_time_seconds = 0.0;
        state.boundaries = sample_regional_boundaries_with_background(
            seed,
            canon,
            domain,
            &state.zonal_background,
            0.0,
        );
        // The season is the same but the time of day is not: a year is not a
        // whole number of days.
        let orbit = crate::orbit::step_orbit(canon, 0.0);
        let rotation = crate::rotation::step_rotation(0.0, orbit.mean_anomaly, canon);
        state.insolation = sunlight(canon, domain, &orbit, &rotation, 0.0);
        state.set_time_of_day_warmth(canon, domain, &orbit, &rotation);
        Ok(state)
    }

    /// How far each cell is from its daily mean temperature at this time of
    /// day.
    fn set_time_of_day_warmth(
        &mut self,
        canon: &CanonLocked,
        domain: &IslandDomain,
        orbit: &crate::orbit::OrbitState,
        rotation: &crate::rotation::RotationState,
    ) {
        let range = self.day_range_k(
            domain,
            canon,
            canon.solar_constant_w_m2 / (orbit.r_over_a * orbit.r_over_a),
            rotation.subsolar_latitude,
        );
        self.diurnal_offset_k = diurnal_offset_k(&range, domain, rotation.subsolar_longitude);
    }

    /// The climate at equilibrium under t = 0 forcing, before spin-up.
    fn settle(&mut self, canon: &Arc<CanonLocked>, domain: &IslandDomain, _seed: [u8; 32]) {
        let orbit = crate::orbit::step_orbit(canon, 0.0);
        let rotation = crate::rotation::step_rotation(0.0, orbit.mean_anomaly, canon);
        self.climate = step_regional_climate(
            &self.climate,
            &ClimateForcing {
                toa_solar_flux_w_m2: canon.solar_constant_w_m2 / (orbit.r_over_a * orbit.r_over_a),
                solar_declination_rad: rotation.subsolar_latitude,
                albedo: canon.albedo_baseline,
                surface_pressure_pa: canon.sea_level_pressure_pa,
                surface_gravity_m_s2: canon.surface_gravity_m_s2,
                geothermal_flux_w_m2: &self.geothermal_coarse_w_m2,
                volcanic_co2_mol_yr: 0.0,
                elevation_m: &self.elevation_coarse_m,
                dt_seconds: f64::INFINITY,
            },
            domain,
            &self.zonal_background,
            &self.boundaries.atmosphere,
            &self.boundaries.ocean,
            &self.weather.wind,
        );
    }

    /// Advance to `sim_time_seconds` over `dt_seconds`. A zero step
    /// changes nothing.
    pub fn step(
        &mut self,
        canon: &Arc<CanonLocked>,
        domain: &IslandDomain,
        seed: [u8; 32],
        sim_time_seconds: f64,
        _tick: Tick,
        dt_seconds: u64,
    ) -> Result<(), RegionalPhysicalError> {
        if dt_seconds == 0 {
            return Ok(());
        }
        let dt = dt_seconds as f64;
        let t = sim_time_seconds;
        let coarse = DomainLevel::Coarse;
        let spec = domain.storage_spec(coarse);

        // 1-2. Background and the boundary forcing it implies.
        self.zonal_background.step(canon, t, dt);
        self.boundaries = sample_regional_boundaries_with_background(
            seed,
            canon,
            domain,
            &self.zonal_background,
            t,
        );

        // 3. Insolation at the domain's latitudes and longitudes.
        let orbit = crate::orbit::step_orbit(canon, t);
        let rotation = crate::rotation::step_rotation(t, orbit.mean_anomaly, canon);
        self.insolation = sunlight(canon, domain, &orbit, &rotation, dt);

        // 4. Tides.
        self.ledger = Ledger::new();
        self.tides = step_regional_tides(
            canon,
            t,
            dt_seconds,
            domain,
            &self.elevation_coarse_m,
            &mut self.ledger,
        );

        // 5. Climate: tidal heat warms the ocean as upstream does.
        let ocean_cells = self
            .elevation_coarse_m
            .data()
            .iter()
            .filter(|&&h| h <= 0.0)
            .count() as f64;
        let tidal_w_m2 = if ocean_cells > 0.0 {
            self.tides.heating_power_w.max(0.0) / (ocean_cells * domain.cell_area_m2(coarse))
        } else {
            0.0
        };
        let mut surface_heat_flux = self.geothermal_coarse_w_m2.clone();
        for (flux, &h) in surface_heat_flux
            .data_mut()
            .iter_mut()
            .zip(self.elevation_coarse_m.data())
        {
            if h <= 0.0 {
                *flux += tidal_w_m2;
            }
        }
        self.climate = step_regional_climate(
            &self.climate,
            &ClimateForcing {
                toa_solar_flux_w_m2: canon.solar_constant_w_m2 / (orbit.r_over_a * orbit.r_over_a),
                solar_declination_rad: rotation.subsolar_latitude,
                albedo: canon.albedo_baseline,
                surface_pressure_pa: canon.sea_level_pressure_pa,
                surface_gravity_m_s2: canon.surface_gravity_m_s2,
                geothermal_flux_w_m2: &surface_heat_flux,
                volcanic_co2_mol_yr: self.geophysics.volcanism.total_co2_mol_yr(&spec),
                elevation_m: &self.elevation_coarse_m,
                dt_seconds: dt,
            },
            domain,
            &self.zonal_background,
            &self.boundaries.atmosphere,
            &self.boundaries.ocean,
            &self.weather.wind,
        );

        // 6-7. Synoptic systems, then weather: the diagnostic field,
        // orographic redistribution, synoptic modulation.
        self.synoptic
            .step(&self.zonal_background, domain, canon, dt, seed);
        self.weather = step_regional_weather(
            canon,
            &self.climate,
            &self.elevation_coarse_m,
            domain,
            &self.zonal_background,
            &self.boundaries.atmosphere,
        );
        self.vapour_remaining = Some(apply_orographic_precipitation(
            &mut self.weather,
            &self.elevation_coarse_m,
            domain,
        ));
        apply_synoptic(&mut self.weather, &mut self.synoptic, domain, canon, dt);

        // Diurnal departure from the daily mean: the day's range from the
        // sunshine, the soil's water and the weather's cloud.
        self.set_time_of_day_warmth(canon, domain, &orbit, &rotation);
        self.climatology.update(
            &self.climate.surface_temperature,
            &self.weather.precipitation,
            dt,
            (t - 0.5 * dt) / canon.orbital_period_s,
        );

        // 8. Hydrology on the land cells; 9. its river water to the ocean.
        self.hydrology = step_regional_hydrology_diverted(
            canon,
            &self.hydrology,
            &self.weather,
            &self.climate,
            &self.geophysics.elevation_m,
            domain,
            &self.network,
            dt,
            &self.diversions,
        );
        // The step's water goes into the ledger (D29): rain from the air,
        // infiltration, evaporation back to it, deep drainage, and what
        // reaches the sea, so the island can audit its soil and standing
        // water against what was booked.
        crate::conservation::book_hydrology_step(&mut self.ledger, &self.hydrology.budget);
        // Every outlet's water reaches a sea column, even where the outlet
        // sits in a coarse cell that is mostly land.
        let river_kg = route_to_coarse_sea(
            &freshwater_to_coarse_ocean_kg(&self.hydrology, &self.network, domain, dt),
            &self.elevation_coarse_m,
        );
        self.river_water_to_ocean_kg = river_kg.data().iter().sum();
        let coarse_area = domain.cell_area_m2(coarse);
        let mut ocean_precipitation = self.weather.precipitation.clone();
        for (p, kg) in ocean_precipitation
            .data_mut()
            .iter_mut()
            .zip(river_kg.data())
        {
            // kg over a coarse cell -> mm/day over it.
            *p += kg / coarse_area / (dt / SECONDS_PER_DAY);
        }

        // 10. Ocean.
        let coriolis = regional_coriolis(domain, coarse, canon);
        self.ocean = step_regional_ocean(
            canon,
            &self.ocean.columns,
            &OceanForcing {
                wind: &self.weather.wind,
                climate: &self.climate,
                precipitation_mm_day: &ocean_precipitation,
                coriolis: &coriolis,
                elevation_m: &self.elevation_coarse_m,
                dt_seconds: dt,
            },
            domain,
            &self.boundaries.ocean,
        );

        // 11. Slow geophysics cadence: terrain is static until Phase 4's
        // scheduler gives it a cadence.
        self.sim_time_seconds = t;

        finite(&self.climate.surface_temperature, "surface temperature")?;
        finite(&self.climate.atmos_temperature, "air temperature")?;
        finite(&self.weather.precipitation, "precipitation")?;
        finite(&self.weather.moisture, "moisture")?;
        finite(&self.diurnal_offset_k, "diurnal offset")?;
        let b = self.hydrology.budget;
        if ![
            b.precipitation_kg,
            b.surface_to_ocean_kg,
            b.surface_evaporation_kg,
            b.soil_evaporation_kg,
            b.deep_drainage_kg,
        ]
        .iter()
        .all(|v| v.is_finite())
        {
            return Err(RegionalPhysicalError::NonFinite("water budget"));
        }
        Ok(())
    }

    /// Peak-to-peak temperature range (K) of the coming local day at every
    /// coarse cell, from the sunshine of the present season and the
    /// current soil water and cloud ([`diurnal_range_k`]).
    pub fn diurnal_range_k(&self, domain: &IslandDomain, canon: &CanonLocked) -> Grid2<f64> {
        let orbit = crate::orbit::step_orbit(canon, self.sim_time_seconds);
        let rotation =
            crate::rotation::step_rotation(self.sim_time_seconds, orbit.mean_anomaly, canon);
        let mut surface = self.diurnal_surface.clone();
        if surface.land_range_share.len() != self.elevation_coarse_m.data().len() {
            surface = DiurnalSurface::from_elevation(
                &self.elevation_coarse_m,
                domain.cell_size_m(DomainLevel::Coarse),
            );
        }
        self.range_with(
            &surface,
            domain,
            canon,
            canon.solar_constant_w_m2 / (orbit.r_over_a * orbit.r_over_a),
            rotation.subsolar_latitude,
        )
    }

    /// As [`diurnal_range_k`](Self::diurnal_range_k) for the given sun,
    /// rebuilding the surface description first if the state was saved
    /// without one.
    fn day_range_k(
        &mut self,
        domain: &IslandDomain,
        canon: &CanonLocked,
        toa_flux_w_m2: f64,
        declination_rad: f64,
    ) -> Grid2<f64> {
        if self.diurnal_surface.land_range_share.len() != self.elevation_coarse_m.data().len() {
            self.diurnal_surface = DiurnalSurface::from_elevation(
                &self.elevation_coarse_m,
                domain.cell_size_m(DomainLevel::Coarse),
            );
        }
        self.range_with(
            &self.diurnal_surface,
            domain,
            canon,
            toa_flux_w_m2,
            declination_rad,
        )
    }

    fn range_with(
        &self,
        surface: &DiurnalSurface,
        domain: &IslandDomain,
        canon: &CanonLocked,
        toa_flux_w_m2: f64,
        declination_rad: f64,
    ) -> Grid2<f64> {
        let soil_moisture = self.coarse_land_soil_moisture(domain);
        diurnal_range_k(
            surface,
            &self.elevation_coarse_m,
            &DiurnalForcing {
                toa_flux_w_m2,
                declination_rad,
                sea_level_pressure_pa: canon.sea_level_pressure_pa,
                surface_temperature_k: &self.climate.surface_temperature,
                soil_moisture: &soil_moisture,
                precipitation_mm_day: &self.weather.precipitation,
            },
            domain,
            canon,
        )
    }

    /// Soil water as a fraction of field capacity, averaged over the land
    /// (medium cells above sea level) of each coarse cell; zero where a
    /// coarse cell has no medium land.
    fn coarse_land_soil_moisture(&self, domain: &IslandDomain) -> Grid2<f64> {
        let elevation = &self.geophysics.elevation_m;
        let land: Vec<f64> = elevation
            .data()
            .iter()
            .map(|&h| if h > 0.0 { 1.0 } else { 0.0 })
            .collect();
        let wet: Vec<f64> = self
            .hydrology
            .soil_water
            .data()
            .iter()
            .zip(&land)
            .map(|(w, l)| w.moisture_fraction * l)
            .collect();
        let spec = domain.storage_spec(DomainLevel::Medium);
        let land = aggregate_medium_to_coarse(&Grid2::from_data(&spec, land), domain);
        let wet = aggregate_medium_to_coarse(&Grid2::from_data(&spec, wet), domain);
        let data = wet
            .data()
            .iter()
            .zip(land.data())
            .map(|(w, l)| if *l > 0.0 { w / l } else { 0.0 })
            .collect();
        Grid2::from_data(&domain.storage_spec(DomainLevel::Coarse), data)
    }

    /// The coarse elevation the atmosphere and ocean see (m).
    pub fn coarse_elevation_m(&self) -> &Grid2<f64> {
        &self.elevation_coarse_m
    }

    /// The land drainage network.
    pub fn flow_network(&self) -> &FlowNetwork {
        &self.network
    }

    /// A blake3 digest of the whole prognostic state (every field's exact
    /// bits), for determinism checks and replay.
    pub fn state_hash(&self) -> [u8; 32] {
        let mut h = blake3::Hasher::new();
        let mut feed = |xs: &[f64]| super::par::hash_f64s(&mut h, xs);
        feed(self.climate.surface_temperature.data());
        feed(self.climate.atmos_temperature.data());
        feed(self.climate.subsurface_temperature.data());
        feed(&[self.climate.co2_concentration]);
        feed(self.diurnal_offset_k.data());
        feed(self.insolation.toa_w_m2.data());
        feed(
            &self
                .weather
                .wind
                .data()
                .iter()
                .flat_map(|w| [w.u_east, w.v_north])
                .collect::<Vec<_>>(),
        );
        feed(self.weather.moisture.data());
        feed(self.weather.precipitation.data());
        feed(
            &self
                .ocean
                .columns
                .data()
                .iter()
                .flat_map(|c| [c.depth, c.surface_temp, c.mean_temp, c.salinity, c.density])
                .collect::<Vec<_>>(),
        );
        feed(
            &self
                .ocean
                .currents
                .data()
                .iter()
                .flat_map(|c| [c.u_east, c.v_north])
                .collect::<Vec<_>>(),
        );
        feed(self.tides.potential.data());
        feed(&self.tides.equilibrium_height_m);
        feed(
            &self
                .hydrology
                .soil_water
                .data()
                .iter()
                .map(|s| s.storage_mm)
                .collect::<Vec<_>>(),
        );
        feed(self.hydrology.surface_water.data());
        feed(self.hydrology.runoff.data());
        feed(&[
            self.hydrology.budget.precipitation_kg,
            self.hydrology.budget.surface_to_ocean_kg,
            self.sim_time_seconds,
            self.river_water_to_ocean_kg,
        ]);
        let json = |v: &dyn erased::Json| v.json();
        h.update(json(&self.synoptic).as_bytes());
        h.update(json(&self.zonal_background).as_bytes());
        h.update(json(&self.climatology).as_bytes());
        *h.finalize().as_bytes()
    }
}

/// Serialising to JSON through one trait object keeps `state_hash` free of
/// generic noise.
mod erased {
    pub trait Json {
        fn json(&self) -> String;
    }
    impl<T: serde::Serialize> Json for T {
        fn json(&self) -> String {
            serde_json::to_string(self).expect("state serialises")
        }
    }
}
