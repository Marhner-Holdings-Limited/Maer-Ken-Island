//! Regional weather (Phase 2 Task 3) on the coarse grid.
//!
//! Upstream's wind, humidity and rain-out equations with the domain's
//! latitudes, flat row spacing and Coriolis. Upstream rescales rain so the
//! *planet's* area mean equals the energy-limited global evaporation; a
//! window cannot compute that, so each row's mean rain is normalised to
//! the zonal background's rate at the row's latitude, and the spatial
//! pattern (land against sea, humidity) comes from the local equations.
//! The outermost cells relax toward the edge wind. Orographic rain is
//! added by [`apply_orographic_precipitation`].

use mk_core::canon::CanonLocked;
use mk_core::grid::Grid2;
use mk_island::{AtmosphereBoundaryForcing, DomainLevel, Edge, IslandDomain};

use super::climate::{coarse_latitudes, regional_coriolis};
use super::edge::relax_to_edges;
use super::maritime::{adjustment_length_m, carry_from_sea};
use super::zonal::ZonalBackgroundState;
use crate::climate::ClimateState;
use crate::weather::{
    meridional_wind_from_gradient, rainout_weight, relative_humidity, saturation_specific_humidity,
    zonal_wind, WeatherState, WindVector, VAPOUR_COLUMN_FRACTION,
};

/// Fraction of the lifted vapour that falls on the slope (a lifted parcel
/// does not rain out completely), calibrated so the owner's island, a
/// range over 2 km high in mid-latitude westerlies, reaches the reference
/// windward/leeward ratio's typical value of 5 (Southern Alps; the pack's
/// band is 3-8, `fixtures/reference/climate`): measured over a year, 0.15
/// gives 4.4, 0.2 gives 5.2 and 0.25 gives 5.9, and at 0.2 the wettest
/// ridge receives 12.8 m a year against the pack's 10-12 m on the Alps'
/// main divide. It is the only calibrated number in the orographic rain:
/// the shadow follows from the vapour the windward slopes take out of the
/// air.
pub const OROGRAPHIC_EFFICIENCY: f64 = 0.2;
/// Scale height (m) of water vapour: it is concentrated in the lowest
/// ~2 km, so lifting a column's vapour through that depth condenses it.
const VAPOUR_SCALE_HEIGHT_M: f64 = 2_000.0;
const SECONDS_PER_DAY: f64 = 86_400.0;

fn edge_value(
    atmosphere: &AtmosphereBoundaryForcing,
    edge: Edge,
    index: usize,
    values: impl Fn(&mk_island::EdgeAtmosphereForcing) -> &[f64],
) -> Option<f64> {
    atmosphere
        .edges
        .iter()
        .find(|e| e.edge == edge)
        .and_then(|e| values(e).get(index).copied())
        .filter(|v| v.is_finite())
        // Surface winds beyond a hurricane's are outside the model.
        .map(|v| v.clamp(-MAX_EDGE_WIND_M_S, MAX_EDGE_WIND_M_S))
}

/// Largest surface wind component (m/s) an edge may force.
const MAX_EDGE_WIND_M_S: f64 = 60.0;

/// Weather for the current coarse climate: wind, precipitable water and
/// precipitation. `elevation_m` is the coarse elevation (sea level 0).
pub fn step_regional_weather(
    canon: &CanonLocked,
    climate: &ClimateState,
    elevation_m: &Grid2<f64>,
    domain: &IslandDomain,
    background: &ZonalBackgroundState,
    atmosphere: &AtmosphereBoundaryForcing,
) -> WeatherState {
    let coarse = DomainLevel::Coarse;
    let spec = domain.storage_spec(coarse);
    let (rows, cols) = (spec.nlat, spec.nlon);
    let latitudes = coarse_latitudes(domain);
    let coriolis = regional_coriolis(domain, coarse, canon);
    let pressure_hpa = canon.sea_level_pressure_pa / 100.0;
    let air_column_kg_m2 = canon.sea_level_pressure_pa / canon.surface_gravity_m_s2.max(1e-9);
    // Row spacing as an angle at the planet's surface, so the upstream
    // meridional-gradient scaling (K per radian) keeps its units.
    let row_spacing_rad = domain.cell_size_m(coarse) / canon.planet_radius_m.max(1.0);

    let (mut u, mut v) = (vec![0.0; rows * cols], vec![0.0; rows * cols]);
    for (row, &lat) in latitudes.iter().enumerate().take(rows) {
        let south = row.saturating_sub(1);
        let north = (row + 1).min(rows - 1);
        let span = (north - south).max(1) as f64 * row_spacing_rad;
        for col in 0..cols {
            let idx = row * cols + col;
            u[idx] = zonal_wind(lat, *coriolis.get(row, col));
            let d_t_dlat = (climate.surface_temperature.get(north, col)
                - climate.surface_temperature.get(south, col))
                / span;
            v[idx] = meridional_wind_from_gradient(d_t_dlat);
        }
    }

    relax_to_edges(&mut u, rows, cols, |edge, i| {
        edge_value(atmosphere, edge, i, |e| &e.wind_u_m_s)
    });
    relax_to_edges(&mut v, rows, cols, |edge, i| {
        edge_value(atmosphere, edge, i, |e| &e.wind_v_m_s)
    });
    let wind = Grid2::from_data(
        &spec,
        u.into_iter()
            .zip(v)
            .map(|(u_east, v_north)| WindVector { u_east, v_north })
            .collect(),
    );

    // Humidity: upstream gives land a continental 0.62 against the sea's
    // 0.80, which over an island is the wrong air -- the air over its land
    // came off the sea. What the wind carries inland is the air's vapour,
    // its specific humidity, which advection conserves; it approaches the
    // land's own equilibrium over the same adjustment length as the sea's
    // heat (deviation D38, as D37 for temperature). Relative humidity is
    // what that vapour is at each cell's own temperature: air carried over
    // colder, higher ground comes nearer saturation, never above it.
    // Carrying relative humidity instead, as this once did, lost the
    // vapour of any air that cooled on its way inland without raining it.
    let land: Vec<bool> = elevation_m.data().iter().map(|&h| h > 0.0).collect();
    let saturation: Vec<f64> = climate
        .surface_temperature
        .data()
        .iter()
        .map(|&t| saturation_specific_humidity(t, pressure_hpa))
        .collect();
    let equilibrium_q: Vec<f64> = (0..rows * cols)
        .map(|idx| relative_humidity(latitudes[idx / cols], !land[idx]) * saturation[idx])
        .collect();
    let carried_q = carry_from_sea(
        &equilibrium_q,
        &land,
        &wind,
        rows,
        cols,
        domain.cell_size_m(coarse),
    );

    let mut moisture = vec![0.0; rows * cols];
    let mut weight = vec![0.0; rows * cols];
    for idx in 0..rows * cols {
        let q = carried_q[idx].clamp(0.0, saturation[idx]);
        let rh = if saturation[idx] > 0.0 {
            q / saturation[idx]
        } else {
            0.0
        };
        let precipitable_water = q * air_column_kg_m2 * VAPOUR_COLUMN_FRACTION;
        moisture[idx] = precipitable_water;
        weight[idx] = rainout_weight(precipitable_water, rh);
    }

    // Each row's mean rain is the background's rate at that latitude.
    let mut precipitation = weight;
    for row in 0..rows {
        let slice = &mut precipitation[row * cols..(row + 1) * cols];
        let mean_weight = slice.iter().sum::<f64>() / cols as f64;
        let target = background.precipitation_at(latitudes[row]);
        let scale = if mean_weight > 0.0 {
            target / mean_weight
        } else {
            0.0
        };
        for p in slice {
            *p *= scale;
        }
    }

    WeatherState {
        wind,
        moisture: Grid2::from_data(&spec, moisture),
        precipitation: Grid2::from_data(&spec, precipitation),
    }
}

/// Near-surface relative humidity (0-1) at a coarse cell and air
/// temperature, read back from the vapour the weather carries there:
/// [`step_regional_weather`] puts `rh × q_sat(T) × column ×
/// VAPOUR_COLUMN_FRACTION` in each cell, and the orographic vapour budget
/// leaves only `vapour_remaining` of it in the air (the rest fell as the
/// slope's rain), so this inverts the same expression on what is left.
/// `weather.moisture` keeps the undepleted column because the synoptic
/// step and the digests read it; the budget's fraction is applied here.
///
/// `air_temperature_k` is the temperature the humidity is wanted at: the
/// vapour is a fixed amount, so the same air is drier in the warm of the
/// afternoon than at dawn.
pub fn relative_humidity_at(
    canon: &CanonLocked,
    weather: &WeatherState,
    vapour_remaining: Option<&Grid2<f64>>,
    air_temperature_k: f64,
    row: usize,
    col: usize,
) -> f64 {
    let pressure_hpa = canon.sea_level_pressure_pa / 100.0;
    let air_column_kg_m2 = canon.sea_level_pressure_pa / canon.surface_gravity_m_s2.max(1e-9);
    let capacity = saturation_specific_humidity(air_temperature_k, pressure_hpa)
        * air_column_kg_m2
        * VAPOUR_COLUMN_FRACTION;
    if capacity > 0.0 {
        let remaining = vapour_remaining
            .and_then(|f| f.get_safe(row, col).copied())
            .unwrap_or(1.0);
        (weather.moisture.get(row, col) * remaining / capacity).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Orographic rain over `elevation_m` (coarse), with the vapour budget it
/// draws on.
///
/// Air forced up a slope (`lift = wind · ∇h`, m/s) condenses vapour at
/// `efficiency × lift / H` of its column per second, and that rain is
/// taken out of the air: a column crossing a windward slope leaves it
/// drier, by `exp(-efficiency × lift × t / H)` over its crossing time `t`.
/// The vapour the air still carries is a fraction `f` of what it would
/// hold in equilibrium; every cell's ordinary rain scales with it, so the
/// rain shadow persists downwind of a range for as long as the air stays
/// depleted, recovering by evapotranspiration over the same adjustment
/// length as the air's heat and humidity ([`super::maritime`]). Over the
/// sea the air is replenished at once.
///
/// Nothing is rescaled afterwards. The rain a range wrings out is vapour
/// that would otherwise have passed on, so the island's total rises above
/// the background's by exactly what the windward slopes condensed; the
/// background normalisation of [`step_regional_weather`] still holds over
/// the open sea (deviations D26 and D38).
///
/// Adds the slopes' rain to `weather.precipitation` in place, and returns
/// the vapour budget's fraction `f` per coarse cell (1 over the sea and on
/// a grid too small for slopes), for [`relative_humidity_at`].
pub fn apply_orographic_precipitation(
    weather: &mut WeatherState,
    elevation_m: &Grid2<f64>,
    domain: &IslandDomain,
) -> Grid2<f64> {
    let (rows, cols) = (elevation_m.nlat(), elevation_m.nlon());
    let mut fraction = elevation_m.clone();
    fraction.data_mut().iter_mut().for_each(|f| *f = 1.0);
    if rows < 3 || cols < 3 {
        return fraction;
    }
    let size = domain.cell_size_m(DomainLevel::Coarse);
    let h = |r: usize, c: usize| elevation_m.get(r, c).max(0.0);
    let land: Vec<bool> = elevation_m.data().iter().map(|&e| e > 0.0).collect();
    // Rate (1/s) at which each land cell's lift condenses its column.
    let mut condensing = vec![0.0; rows * cols];
    for r in 0..rows {
        let (rs, rn) = (r.saturating_sub(1), (r + 1).min(rows - 1));
        for c in 0..cols {
            let idx = r * cols + c;
            if !land[idx] {
                continue;
            }
            let (cw, ce) = (c.saturating_sub(1), (c + 1).min(cols - 1));
            let dh_dx = (h(r, ce) - h(r, cw)) / ((ce - cw).max(1) as f64 * size);
            let dh_dy = (h(rn, c) - h(rs, c)) / ((rn - rs).max(1) as f64 * size);
            let wind = weather.wind.get(r, c);
            let lift = wind.u_east * dh_dx + wind.v_north * dh_dy;
            condensing[idx] = OROGRAPHIC_EFFICIENCY * lift.max(0.0) / VAPOUR_SCALE_HEIGHT_M;
        }
    }
    let budget = carry_vapour(&land, &condensing, &weather.wind, rows, cols, size);
    let columns = weather.moisture.data().to_vec();
    for (idx, rain) in weather.precipitation.data_mut().iter_mut().enumerate() {
        if land[idx] {
            let wrung = columns[idx].max(0.0) * budget.condensed[idx] * SECONDS_PER_DAY;
            *rain = *rain * budget.remaining[idx] + wrung;
        }
    }
    fraction.data_mut().copy_from_slice(&budget.remaining);
    fraction
}

/// The vapour budget along the wind: per cell, the fraction of its
/// equilibrium vapour the air still carries, and the fraction of it
/// condensed per second on the cell's slope.
struct VapourBudget {
    remaining: Vec<f64>,
    condensed: Vec<f64>,
}

/// Solve the vapour fraction `f` along the wind: 1 over the sea; over land
/// the arriving air (upwind cells weighted by the wind's components) loses
/// `1 - exp(-k t)` of its vapour to the slope's condensation `k` over its
/// crossing time `t`, then recovers toward 1 over the crossing distance by
/// `exp(-d / L)`. Fast sweeping to convergence, as for the air's heat.
fn carry_vapour(
    land: &[bool],
    condensing: &[f64],
    wind: &Grid2<WindVector>,
    rows: usize,
    cols: usize,
    cell_m: f64,
) -> VapourBudget {
    let length = adjustment_length_m();
    let mut f = vec![1.0; rows * cols];
    let mut condensed = vec![0.0; rows * cols];
    let orders: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];
    for _ in 0..(rows + cols).max(1) {
        let mut largest_change: f64 = 0.0;
        for (rows_back, cols_back) in orders {
            for ri in 0..rows {
                let row = if rows_back { rows - 1 - ri } else { ri };
                for ci in 0..cols {
                    let col = if cols_back { cols - 1 - ci } else { ci };
                    let i = row * cols + col;
                    if !land[i] {
                        continue;
                    }
                    let w = *wind.get(row, col);
                    let (u, v) = (w.u_east, w.v_north);
                    let speed = u.hypot(v);
                    let weight = u.abs() + v.abs();
                    let (updated, rate) = if speed <= f64::EPSILON || weight <= f64::EPSILON {
                        // Still air carries nothing in or out.
                        (1.0, 0.0)
                    } else {
                        let up_col = if u > 0.0 {
                            col.saturating_sub(1)
                        } else {
                            (col + 1).min(cols - 1)
                        };
                        let up_row = if v > 0.0 {
                            row.saturating_sub(1)
                        } else {
                            (row + 1).min(rows - 1)
                        };
                        let arriving = (u.abs() * f[row * cols + up_col]
                            + v.abs() * f[up_row * cols + col])
                            / weight;
                        let crossing = cell_m * weight / speed;
                        let seconds = crossing / speed;
                        let left = arriving * (-condensing[i] * seconds).exp();
                        // Condensed per second, as a fraction of the
                        // equilibrium column: what the crossing took out,
                        // spread over the time it took.
                        let rate = if seconds > 0.0 {
                            (arriving - left) / seconds
                        } else {
                            0.0
                        };
                        let kept = (-crossing / length).exp();
                        (1.0 + (left - 1.0) * kept, rate)
                    };
                    largest_change = largest_change.max((updated - f[i]).abs());
                    f[i] = updated;
                    condensed[i] = rate;
                }
            }
        }
        if largest_change <= 1e-12 {
            break;
        }
    }
    VapourBudget {
        remaining: f,
        condensed,
    }
}

/// Parameters for D3 diurnal sea/land breezes and katabatic/anabatic slope winds.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DiurnalWindConfig {
    /// Coastal breeze speed per kelvin of land-sea surface temperature contrast (m s⁻¹ K⁻¹).
    pub sea_breeze_gain_m_s_per_k: f64,
    /// Maximum sea/land breeze speed magnitude (m s⁻¹).
    pub max_breeze_m_s: f64,
    /// Slope-wind speed factor per kelvin of surface-air thermal anomaly (m s⁻¹ K⁻¹).
    pub katabatic_gain_m_s_per_k: f64,
    /// Maximum katabatic/anabatic slope wind magnitude (m s⁻¹).
    pub max_katabatic_m_s: f64,
}

impl Default for DiurnalWindConfig {
    fn default() -> Self {
        Self {
            sea_breeze_gain_m_s_per_k: 0.6,
            max_breeze_m_s: 8.0,
            katabatic_gain_m_s_per_k: 15.0,
            max_katabatic_m_s: 10.0,
        }
    }
}

impl DiurnalWindConfig {
    fn is_valid(&self) -> bool {
        self.sea_breeze_gain_m_s_per_k.is_finite()
            && self.sea_breeze_gain_m_s_per_k >= 0.0
            && self.max_breeze_m_s.is_finite()
            && self.max_breeze_m_s >= 0.0
            && self.katabatic_gain_m_s_per_k.is_finite()
            && self.katabatic_gain_m_s_per_k >= 0.0
            && self.max_katabatic_m_s.is_finite()
            && self.max_katabatic_m_s >= 0.0
    }
}

/// Apply D3 diurnal coastal sea/land breezes and terrain-driven katabatic/anabatic
/// winds as an opt-in perturbation to `weather.wind`.
///
/// - **Sea/land breeze:** Onshore when adjacent land is warmer than sea,
///   offshore when land is cooler than sea.
/// - **Katabatic/anabatic wind:** Downslope (`-∇z`) when surface temperature is
///   below `ambient_land_temp_k` (nocturnal drainage), upslope when warmer.
pub fn apply_diurnal_breeze_and_katabatic_winds(
    weather: &mut WeatherState,
    surface_temp_k: &Grid2<f64>,
    elevation_m: &Grid2<f64>,
    domain: &IslandDomain,
    ambient_land_temp_k: f64,
    config: &DiurnalWindConfig,
) {
    if !ambient_land_temp_k.is_finite() || !config.is_valid() {
        return;
    }
    let coarse = DomainLevel::Coarse;
    let spec = domain.storage_spec(coarse);
    let (rows, cols) = (spec.nlat, spec.nlon);
    let len = rows * cols;
    let cell_m = domain.cell_size_m(coarse);
    if rows == 0
        || cols == 0
        || !(cell_m.is_finite() && cell_m > 0.0)
        || weather.wind.data().len() != len
        || surface_temp_k.data().len() != len
        || elevation_m.data().len() != len
    {
        return;
    }

    let elev = elevation_m.data();
    let temp = surface_temp_k.data();
    let mut delta_u = vec![0.0; len];
    let mut delta_v = vec![0.0; len];

    for r in 0..rows {
        let (rs, rn) = (r.saturating_sub(1), (r + 1).min(rows - 1));
        for c in 0..cols {
            let idx = r * cols + c;
            let t_here = temp[idx];
            let z_here = elev[idx];
            if !t_here.is_finite() || !z_here.is_finite() {
                continue;
            }
            let is_land = z_here > 0.0;
            let (cw, ce) = (c.saturating_sub(1), (c + 1).min(cols - 1));

            // 1. Coastal sea/land breeze from neighboring land-sea thermal contrast.
            let mut inland_x: f64 = 0.0;
            let mut inland_y: f64 = 0.0;
            let mut contrast_sum = 0.0;
            let mut contrast_count = 0usize;
            for (nr, nc, dx, dy) in [
                (r, ce, 1.0, 0.0),
                (r, cw, -1.0, 0.0),
                (rn, c, 0.0, 1.0),
                (rs, c, 0.0, -1.0),
            ] {
                if nr == r && nc == c {
                    continue;
                }
                let n_idx = nr * cols + nc;
                let n_elev = elev[n_idx];
                let n_temp = temp[n_idx];
                if !n_elev.is_finite() || !n_temp.is_finite() {
                    continue;
                }
                let n_land = n_elev > 0.0;
                if is_land != n_land {
                    // Vector pointing from sea toward land.
                    if n_land {
                        inland_x += dx;
                        inland_y += dy;
                        contrast_sum += n_temp - t_here;
                    } else {
                        inland_x -= dx;
                        inland_y -= dy;
                        contrast_sum += t_here - n_temp;
                    }
                    contrast_count += 1;
                }
            }
            if contrast_count > 0 {
                let norm = inland_x.hypot(inland_y);
                if norm > f64::EPSILON {
                    let mean_dt = contrast_sum / contrast_count as f64;
                    let raw_speed = config.sea_breeze_gain_m_s_per_k * mean_dt;
                    let clamped = raw_speed.clamp(-config.max_breeze_m_s, config.max_breeze_m_s);
                    delta_u[idx] += clamped * (inland_x / norm);
                    delta_v[idx] += clamped * (inland_y / norm);
                }
            }

            // 2. Katabatic (downslope on cooling) / anabatic (upslope on heating) flow.
            if is_land {
                let (zw, ze, zs, zn) = (
                    elev[r * cols + cw],
                    elev[r * cols + ce],
                    elev[rs * cols + c],
                    elev[rn * cols + c],
                );
                if zw.is_finite() && ze.is_finite() && zs.is_finite() && zn.is_finite() {
                    let dh_dx = (ze - zw) / ((ce - cw).max(1) as f64 * cell_m);
                    let dh_dy = (zn - zs) / ((rn - rs).max(1) as f64 * cell_m);
                    let slope = dh_dx.hypot(dh_dy);
                    if slope > f64::EPSILON {
                        // Positive `cooling` -> flow downslope (-dh/dx, -dh/dy).
                        let cooling = ambient_land_temp_k - t_here;
                        let ku = -config.katabatic_gain_m_s_per_k * cooling * dh_dx;
                        let kv = -config.katabatic_gain_m_s_per_k * cooling * dh_dy;
                        let kspeed = ku.hypot(kv);
                        if kspeed > config.max_katabatic_m_s && kspeed > f64::EPSILON {
                            let scale = config.max_katabatic_m_s / kspeed;
                            delta_u[idx] += ku * scale;
                            delta_v[idx] += kv * scale;
                        } else {
                            delta_u[idx] += ku;
                            delta_v[idx] += kv;
                        }
                    }
                }
            }
        }
    }

    for (idx, w) in weather.wind.data_mut().iter_mut().enumerate() {
        w.u_east += delta_u[idx];
        w.v_north += delta_v[idx];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::WeatherState;
    use mk_island::IslandProfile;

    fn test_domain() -> IslandDomain {
        IslandDomain::from_profile(IslandProfile::test_small()).unwrap()
    }

    fn empty_weather(domain: &IslandDomain) -> WeatherState {
        let spec = domain.storage_spec(DomainLevel::Coarse);
        WeatherState {
            wind: Grid2::from_data(
                &spec,
                vec![
                    WindVector {
                        u_east: 0.0,
                        v_north: 0.0
                    };
                    spec.nlat * spec.nlon
                ],
            ),
            moisture: Grid2::from_data(&spec, vec![0.0; spec.nlat * spec.nlon]),
            precipitation: Grid2::from_data(&spec, vec![0.0; spec.nlat * spec.nlon]),
        }
    }

    #[test]
    fn diurnal_sea_and_land_breezes_reverse_with_thermal_contrast() {
        let domain = test_domain();
        let spec = domain.storage_spec(DomainLevel::Coarse);
        let (rows, cols) = (spec.nlat, spec.nlon);
        let mid_c = cols / 2;
        let mid_r = rows / 2;
        // West half sea (0 m), east half flat land (10 m).
        let mut elev = vec![0.0; rows * cols];
        for r in 0..rows {
            for c in mid_c..cols {
                elev[r * cols + c] = 10.0;
            }
        }
        let elev_grid = Grid2::from_data(&spec, elev);

        // Daytime: land warmer than sea -> onshore (+east) breeze at coast.
        let mut temp_day = vec![288.0; rows * cols];
        for r in 0..rows {
            for c in mid_c..cols {
                temp_day[r * cols + c] = 294.0;
            }
        }
        let mut weather_day = empty_weather(&domain);
        apply_diurnal_breeze_and_katabatic_winds(
            &mut weather_day,
            &Grid2::from_data(&spec, temp_day),
            &elev_grid,
            &domain,
            294.0,
            &DiurnalWindConfig::default(),
        );
        assert!(weather_day.wind.get(mid_r, mid_c).u_east > 0.0);

        // Nighttime: land cooler than sea -> offshore (-east) breeze at coast.
        let mut temp_night = vec![288.0; rows * cols];
        for r in 0..rows {
            for c in mid_c..cols {
                temp_night[r * cols + c] = 282.0;
            }
        }
        let mut weather_night = empty_weather(&domain);
        apply_diurnal_breeze_and_katabatic_winds(
            &mut weather_night,
            &Grid2::from_data(&spec, temp_night),
            &elev_grid,
            &domain,
            282.0,
            &DiurnalWindConfig::default(),
        );
        assert!(weather_night.wind.get(mid_r, mid_c).u_east < 0.0);
    }

    #[test]
    fn nocturnal_cooling_drives_downslope_katabatic_wind_and_flat_isothermal_is_zero() {
        let domain = test_domain();
        let spec = domain.storage_spec(DomainLevel::Coarse);
        let (rows, cols) = (spec.nlat, spec.nlon);
        let (mid_r, mid_c) = (rows / 2, cols / 2);
        // Elevation rises monotonically toward east.
        let mut elev = vec![0.0; rows * cols];
        for r in 0..rows {
            for c in 0..cols {
                elev[r * cols + c] = 100.0 * (c as f64 + 1.0);
            }
        }
        let elev_grid = Grid2::from_data(&spec, elev);
        let cool_temp = Grid2::from_data(&spec, vec![278.0; rows * cols]);
        let mut weather = empty_weather(&domain);
        apply_diurnal_breeze_and_katabatic_winds(
            &mut weather,
            &cool_temp,
            &elev_grid,
            &domain,
            285.0,
            &DiurnalWindConfig::default(),
        );
        // Downslope is westward (negative u_east).
        assert!(weather.wind.get(mid_r, mid_c).u_east < 0.0);
        assert_eq!(weather.wind.get(mid_r, mid_c).v_north, 0.0);

        // Flat isothermal land -> zero perturbation; non-finite input -> safe no-op.
        let flat = Grid2::from_data(&spec, vec![50.0; rows * cols]);
        let mut flat_weather = empty_weather(&domain);
        apply_diurnal_breeze_and_katabatic_winds(
            &mut flat_weather,
            &cool_temp,
            &flat,
            &domain,
            278.0,
            &DiurnalWindConfig::default(),
        );
        assert!(flat_weather
            .wind
            .data()
            .iter()
            .all(|w| w.u_east == 0.0 && w.v_north == 0.0));

        apply_diurnal_breeze_and_katabatic_winds(
            &mut flat_weather,
            &cool_temp,
            &flat,
            &domain,
            f64::NAN,
            &DiurnalWindConfig::default(),
        );
        assert!(flat_weather
            .wind
            .data()
            .iter()
            .all(|w| w.u_east.is_finite() && w.v_north.is_finite()));
    }
}
