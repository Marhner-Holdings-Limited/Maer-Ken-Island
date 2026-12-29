//! Boats and swimmers on the open water (D83).
//!
//! A boat that is neither tied up nor anchored goes where the water and the
//! wind take it, with or without anyone in it: the ocean current, the tidal
//! stream (`tides::tidal_stream_east_m_s`) and the push of the wind on its
//! hull. Rowing adds to that, so a rower can be set off their course or held
//! back. Whoever leaves a boat away from the shore is in the water. They
//! swim at a cited pace, drift, lose heat to the sea and tire, and go under
//! when their arms fail or they are spent; nobody floats without swimming.
//!
//! The wind raises waves over the open water upwind of a boat, and one high
//! enough turns it over. A swamped boat still floats: whoever was in it
//! holds on to it until they are too cold to, or makes for a shore they can
//! reach. Those who cannot swim go under in about a minute with nothing to
//! hold.

use mk_core::human::HumanStatus;
use mk_island::DomainLevel;
use serde::{Deserialize, Serialize};

use super::actions::{
    ActionProviderTag, ActiveTimedActionKind, TimedActionRequest, Vessel, VESSEL_BASE_SPEED_M_S,
};
use super::labour::LabourBody;
use super::levels::sample_coarse_at_medium;
use super::life::{mother_of, IslandLife, IslandLifeError, AWAKE_AT_HOME_ACTIVITY};
use crate::agents::GridPosition;
use crate::humans::body::CORE_SET_POINT_C;
use crate::humans::lifecycle::FED_BY_HAND_YEARS;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// Anchor rope a rowing boat carries (m). A choice: about the length sold
/// for boats of this size.
pub const ANCHOR_ROPE_M: f64 = 50.0;
/// Time to let an anchor down or haul it in (s). A choice.
pub const ANCHOR_S: f64 = 180.0;
/// Hunger or thirst at which someone out in a boat makes for the shore, the
/// level at which any task is put down for food or water.
const HEAD_HOME: f64 = 0.65;
/// How close to a boat a swimmer has to be to take hold of it (m).
const ARMS_REACH_M: f64 = 2.0;
/// Longest stretch (m) moved before looking again for the shore.
const STRIDE_M: f64 = 250.0;
/// How far inside a cell its shore point lies (m).
const SHORE_M: f64 = 0.5;
/// Length of the rowing boat (m): the open skiff whose drift was measured
/// (Allen et al. 2010).
pub const BOAT_LENGTH_M: f64 = 4.15;
/// How long the wind is taken to have blown as it does now when it raises
/// waves (s). A choice: the weather here keeps no history of it.
pub const WIND_BLOWN_S: f64 = 6.0 * 3_600.0;
/// Highest wave met in a sea, as a multiple of its significant height, when
/// that sea is said to be able to capsize a boat: one wave in about 3,000.
const HIGHEST_WAVE: f64 = 2.0;
/// The founders, who can all swim. A choice.
const FOUNDERS: [&str; 2] = ["Gem-D", "Gem-K"];
/// Key of the draw for a wave that turns a boat over.
const CAPSIZE_EPOCH: u32 = 0x5741_5645;
/// Key of the draw for whether somebody ever learned to swim.
const SWIMMER_EPOCH: u32 = 0x5357_494D;
/// Activity of an open-water swimmer in the reference pack.
const SWIMMING: &str = "swimming_open_water";

/// What holds a boat where it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mooring {
    /// Made fast to the shore.
    #[default]
    Tied,
    /// Held by its anchor.
    Anchored,
    /// Washed up on the shore.
    Aground,
    /// Nothing holds it.
    Adrift,
}

impl Mooring {
    pub fn is_tied(&self) -> bool {
        matches!(self, Self::Tied)
    }

    /// Whether it lies against the land, where people can step in and out.
    pub fn alongside(&self) -> bool {
        matches!(self, Self::Tied | Self::Aground)
    }
}

/// Somebody in the sea.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Swimmer {
    pub x_m: f64,
    pub y_m: f64,
    /// Time in the water (s).
    pub in_water_s: f64,
    /// How far their core has cooled below its set point (°C).
    pub cooled_c: f64,
    /// The swamped boat they are holding on to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holds: Option<u64>,
}

/// The waves in one place.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Waves {
    /// Significant wave height (m).
    pub height_m: f64,
    /// Period of the peak (s).
    pub period_s: f64,
}

/// The cited figures of `fixtures/reference/humans/water.json`.
#[derive(Debug, Clone, Copy)]
pub struct WaterModel {
    pub boat_leeway: f64,
    swimmer_leeway: f64,
    cooling_base_c_min: f64,
    cooling_per_c_min: f64,
    cooling_lag_s: f64,
    swimming_factor: f64,
    pub swim_m_s: f64,
    /// Core cooling (°C) at which a swimmer's arms fail.
    pub fails_at_c: f64,
    anchor_scope: f64,
    bed_drag: f64,
    wave_drag: (f64, f64),
    wave_height: (f64, f64),
    wave_period: (f64, f64),
    wave_duration: f64,
    /// Lowest significant wave height (m) that could turn the boat over.
    pub capsizing_sea_m: f64,
    can_swim: f64,
    struggles_s: f64,
    /// How far somebody swims before the cold stops them (m).
    swim_reach_m: f64,
}

impl WaterModel {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let item = |key: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .ok_or_else(|| format!("humans/{key} is missing"))
        };
        let value = |key: &str, row: &str| {
            item(key)?
                .table()
                .and_then(|t| t.get(row, "value"))
                .ok_or_else(|| format!("humans/{key}/{row} is missing"))
        };
        let point = |key: &str| {
            item(key)?
                .point()
                .ok_or_else(|| format!("humans/{key} is not a single value"))
        };
        let mut model = Self {
            boat_leeway: value("leeway_fraction", "open_skiff")?,
            swimmer_leeway: value("leeway_fraction", "person_in_water")?,
            cooling_base_c_min: value("cold_water_cooling", "base_c_per_min")?,
            cooling_per_c_min: value("cold_water_cooling", "per_c_of_water_c_per_min")?,
            cooling_lag_s: value("cold_water_cooling", "lag_min")? * 60.0,
            swimming_factor: value("cold_water_cooling", "swimming_factor")?,
            swim_m_s: value("cold_water_swim_failure", "distance_m")?
                / (value("cold_water_swim_failure", "minutes_to_failure")? * 60.0),
            fails_at_c: 0.0,
            anchor_scope: point("anchor_scope")?,
            bed_drag: point("tidal_bed_drag")?,
            wave_drag: (
                value("wind_wave_growth", "drag_base")?,
                value("wind_wave_growth", "drag_per_m_s")?,
            ),
            wave_height: (
                value("wind_wave_growth", "height")?,
                value("wind_wave_growth", "height_full")?,
            ),
            wave_period: (
                value("wind_wave_growth", "period")?,
                value("wind_wave_growth", "period_full")?,
            ),
            wave_duration: value("wind_wave_growth", "duration")?,
            capsizing_sea_m: (value("capsizing_sea", "root_base")?
                + value("capsizing_sea", "root_per_m")? * BOAT_LENGTH_M)
                .sqrt()
                - 1.0,
            can_swim: point("can_swim")?,
            struggles_s: point("drowning_struggle")?,
            swim_reach_m: value("cold_water_swim_failure", "distance_m")?,
        };
        // Swimmers fail at the cooling they had reached when the people
        // who were timed failed.
        model.fails_at_c = model.cooled_c(
            0.0,
            value("cold_water_swim_failure", "minutes_to_failure")? * 60.0,
            value("cold_water_swim_failure", "water_c")?,
        );
        Ok(model)
    }

    /// How far (°C) `dt_s` of swimming in water at `water_c` cools someone
    /// who has already been in it for `in_water_s`.
    pub fn cooled_c(&self, in_water_s: f64, dt_s: f64, water_c: f64) -> f64 {
        let cooling_s = (in_water_s + dt_s - self.cooling_lag_s).clamp(0.0, dt_s);
        let per_min = (self.cooling_base_c_min - self.cooling_per_c_min * water_c).max(0.0);
        per_min * self.swimming_factor * cooling_s / 60.0
    }

    /// The same for somebody who holds still.
    fn cooled_still_c(&self, in_water_s: f64, dt_s: f64, water_c: f64) -> f64 {
        self.cooled_c(in_water_s, dt_s, water_c) / self.swimming_factor
    }

    /// The waves that wind of `wind_m_s` raises over `fetch_m` of open
    /// water, under gravity of `gravity_m_s2`.
    pub fn waves(&self, wind_m_s: f64, fetch_m: f64, gravity_m_s2: f64) -> Waves {
        if wind_m_s <= 0.0 || fetch_m <= 0.0 || gravity_m_s2 <= 0.0 {
            return Waves::default();
        }
        let g = gravity_m_s2;
        let drag = self.wave_drag.0 + self.wave_drag.1 * wind_m_s;
        let u = drag.sqrt() * wind_m_s;
        let blown = self.wave_duration * (g * WIND_BLOWN_S / u).powf(1.5);
        let fetch = (g * fetch_m / (u * u)).min(blown);
        Waves {
            height_m: (self.wave_height.0 * fetch.sqrt()).min(self.wave_height.1) * u * u / g,
            period_s: (self.wave_period.0 * fetch.cbrt()).min(self.wave_period.1) * u / g,
        }
    }

    /// Chance that `dt_s` in these waves brings one that turns the boat
    /// over. Single waves are as high as Rayleigh's distribution has them.
    pub fn capsizes(&self, waves: Waves, dt_s: f64) -> f64 {
        if waves.height_m <= 0.0 || waves.period_s <= 0.0 {
            return 0.0;
        }
        let ratio = HIGHEST_WAVE * self.capsizing_sea_m / waves.height_m;
        let each = (-2.0 * ratio * ratio).exp();
        1.0 - (-each * dt_s / waves.period_s).exp()
    }

    /// The deepest water (m) a boat's anchor rope holds in.
    pub fn deepest_anchorage_m(&self) -> f64 {
        ANCHOR_ROPE_M / self.anchor_scope
    }
}

type Point = (f64, f64);
type Cell = (usize, usize);

fn between(a: Point, b: Point) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

/// The speed made good (m/s) towards `to` by someone who drives themselves
/// at `own_m_s` through water that carries them along at `set`, steering so
/// as to hold the line. `None` when they cannot hold it.
fn made_good_m_s(from: Point, to: Point, own_m_s: f64, set: Point) -> Option<f64> {
    let away_m = between(from, to);
    if away_m <= 0.0 {
        return Some(own_m_s);
    }
    let (ux, uy) = ((to.0 - from.0) / away_m, (to.1 - from.1) / away_m);
    let along = set.0 * ux + set.1 * uy;
    let across = set.1 * ux - set.0 * uy;
    let spare = own_m_s * own_m_s - across * across;
    let speed = (spare >= 0.0).then(|| spare.sqrt() + along)?;
    (speed > 0.0).then_some(speed)
}

/// The velocity over the ground of the same, whether or not they can hold
/// their line.
fn velocity(from: Point, to: Point, own_m_s: f64, set: Point) -> Point {
    let away_m = between(from, to);
    if away_m <= 0.0 {
        return set;
    }
    let (ux, uy) = ((to.0 - from.0) / away_m, (to.1 - from.1) / away_m);
    match made_good_m_s(from, to, own_m_s, set) {
        Some(speed) => (ux * speed, uy * speed),
        None => (ux * own_m_s + set.0, uy * own_m_s + set.1),
    }
}

impl IslandLife {
    fn sea_cell_of(&self, p: Point) -> Cell {
        let medium = DomainLevel::Medium;
        let size = self.domain.cell_size_m(medium);
        (
            ((p.1 / size).max(0.0) as usize).min(self.domain.rows(medium) - 1),
            ((p.0 / size).max(0.0) as usize).min(self.domain.cols(medium) - 1),
        )
    }

    fn is_land(&self, cell: Cell) -> bool {
        *self.physical.geophysics.land_mask.get(cell.0, cell.1)
    }

    /// The point of `cell` nearest to `p`, just inside its edge.
    pub(super) fn nearest_in_cell(&self, cell: Cell, p: Point) -> Point {
        let size = self.domain.cell_size_m(DomainLevel::Medium);
        let (x0, y0) = (cell.1 as f64 * size, cell.0 as f64 * size);
        (
            p.0.clamp(x0 + SHORE_M, x0 + size - SHORE_M),
            p.1.clamp(y0 + SHORE_M, y0 + size - SHORE_M),
        )
    }

    fn cell_centre(&self, cell: Cell) -> Point {
        self.domain
            .cell_center_m(DomainLevel::Medium, cell.0, cell.1)
    }

    /// Where a boat lies (m).
    pub fn boat_at_m(&self, vessel: &Vessel) -> Point {
        vessel
            .at_m
            .unwrap_or_else(|| self.cell_centre(vessel.position))
    }

    /// Depth of the sea (m) in `cell`.
    pub fn sea_depth_m(&self, cell: Cell) -> f64 {
        (-*self.physical.geophysics.elevation_m.get(cell.0, cell.1)).max(0.0)
    }

    /// Temperature of the sea's surface (°C) in `cell`.
    pub fn sea_temperature_c(&self, cell: Cell) -> f64 {
        let surface = &self.physical.climate.surface_temperature;
        let kelvin =
            sample_coarse_at_medium(|r, c| *surface.get(r, c), &self.domain, cell.0, cell.1);
        kelvin - 273.15
    }

    /// The velocity (m/s, east and north) at which something with this
    /// leeway is carried along at `p`: ocean current, tidal stream and wind.
    pub fn set_at_m_s(&self, p: Point, leeway: f64) -> Point {
        let cell = self.sea_cell_of(p);
        let sample = |get: &dyn Fn(usize, usize) -> f64| {
            sample_coarse_at_medium(get, &self.domain, cell.0, cell.1)
        };
        let currents = &self.physical.ocean.currents;
        let wind = &self.physical.weather.wind;
        let (lat, lon) = self.domain.lat_lon_at_m(p.0, p.1);
        let tide = crate::tides::tidal_stream_east_m_s(
            &self.canon,
            self.sim_time_s as f64,
            lat,
            lon,
            self.sea_depth_m(cell),
            self.water.bed_drag,
        );
        (
            sample(&|r, c| currents.get(r, c).u_east) / 100.0
                + tide
                + leeway * sample(&|r, c| wind.get(r, c).u_east),
            sample(&|r, c| currents.get(r, c).v_north) / 100.0
                + leeway * sample(&|r, c| wind.get(r, c).v_north),
        )
    }

    /// The waves at `p`: what the wind there raises over the open water
    /// upwind. The sea goes on beyond the edge of the map.
    pub fn waves_at(&self, p: Point) -> Waves {
        let medium = DomainLevel::Medium;
        let cell = self.sea_cell_of(p);
        let wind = &self.physical.weather.wind;
        let sample = |get: &dyn Fn(usize, usize) -> f64| {
            sample_coarse_at_medium(get, &self.domain, cell.0, cell.1)
        };
        let (east, north) = (
            sample(&|r, c| wind.get(r, c).u_east),
            sample(&|r, c| wind.get(r, c).v_north),
        );
        let speed = east.hypot(north);
        if speed <= 0.0 {
            return Waves::default();
        }
        let size = self.domain.cell_size_m(medium);
        let (width, height) = (
            self.domain.cols(medium) as f64 * size,
            self.domain.rows(medium) as f64 * size,
        );
        let step_m = size / 4.0;
        let (dx, dy) = (-east / speed * step_m, -north / speed * step_m);
        let mut at = p;
        let mut fetch_m = 0.0;
        loop {
            at = (at.0 + dx, at.1 + dy);
            if !(0.0..width).contains(&at.0) || !(0.0..height).contains(&at.1) {
                fetch_m = f64::INFINITY;
                break;
            }
            if self.is_land(self.sea_cell_of(at)) {
                break;
            }
            fetch_m += step_m;
        }
        self.water
            .waves(speed, fetch_m, self.canon.surface_gravity_m_s2)
    }

    /// Whether `id` ever learned to swim. The founders did; others as often
    /// as people say they have.
    pub fn can_swim(&self, id: &str) -> bool {
        self.humans.registry.get_human(id).is_some_and(|h| {
            FOUNDERS.contains(&id)
                || self.rng.gen_f64_01(mk_core::rng::RngKey::new(
                    mk_core::rng::SubsystemId::Humans,
                    h.profile.human_id.0 as u32,
                    SWIMMER_EPOCH,
                    0,
                )) < self.water.can_swim
        })
    }

    /// The boat `vid` meets the waves for `dt_s`, and may be turned over:
    /// everyone in it is then in the water, holding on to it.
    fn meet_the_waves(&mut self, vid: u64, dt_s: f64) {
        let Some(vessel) = self.actions.vessels.get(&vid) else {
            return;
        };
        if vessel.swamped || vessel.mooring.alongside() {
            return;
        }
        let at = self.boat_at_m(vessel);
        let aboard: Vec<String> = vessel.aboard.iter().cloned().collect();
        let draw = self.rng.gen_f64_01(mk_core::rng::RngKey::new(
            mk_core::rng::SubsystemId::Weather,
            vid as u32,
            CAPSIZE_EPOCH,
            self.sim_time_s,
        ));
        if draw >= self.water.capsizes(self.waves_at(at), dt_s) {
            return;
        }
        if let Some(v) = self.actions.vessels.get_mut(&vid) {
            v.swamped = true;
            v.at_m = Some(at);
            // An anchor does not hold a hull full of water.
            v.mooring = Mooring::Adrift;
            v.operator = None;
        }
        for id in aboard {
            self.actions.cancel_for(&id);
            self.puts_in_the_water(&id, at);
            if let Some(s) = self.actions.in_the_sea.get_mut(&id) {
                s.holds = Some(vid);
            }
        }
    }

    /// Speed made good (m/s) rowing the boat at `from` towards `to`, or
    /// `None` when wind and water are too strong for the rower.
    pub(super) fn rowing_m_s(&self, from: Point, to: Point) -> Option<f64> {
        let set = self.set_at_m_s(from, self.water.boat_leeway);
        made_good_m_s(from, to, VESSEL_BASE_SPEED_M_S, set)
    }

    /// Move from `from` at `v` for `dt_s`, stopping at the shore. Returns
    /// where that ends, and the land met, if any. The edge of the map is as
    /// far as anything goes.
    fn carried(&self, from: Point, v: Point, dt_s: f64) -> (Point, Option<Cell>) {
        let medium = DomainLevel::Medium;
        let size = self.domain.cell_size_m(medium);
        let (width, height) = (
            self.domain.cols(medium) as f64 * size - SHORE_M,
            self.domain.rows(medium) as f64 * size - SHORE_M,
        );
        let strides = (v.0.hypot(v.1) * dt_s / STRIDE_M).ceil().max(1.0);
        let step = dt_s / strides;
        let mut at = from;
        for _ in 0..strides as usize {
            let next = (
                (at.0 + v.0 * step).clamp(SHORE_M, width),
                (at.1 + v.1 * step).clamp(SHORE_M, height),
            );
            let cell = self.sea_cell_of(next);
            if self.is_land(cell) {
                let here = self.sea_cell_of(at);
                return (self.nearest_in_cell(here, next), Some(cell));
            }
            at = next;
        }
        (at, None)
    }

    /// The nearest point of land to `p`, and its cell.
    fn nearest_land(&self, p: Point) -> Option<(Point, Cell)> {
        let medium = DomainLevel::Medium;
        let (rows, cols) = (self.domain.rows(medium), self.domain.cols(medium));
        let size = self.domain.cell_size_m(medium);
        let (row, col) = self.sea_cell_of(p);
        let mut best: Option<(f64, Point, Cell)> = None;
        for ring in 0..rows.max(cols) {
            // Nothing in a farther ring can be nearer than this.
            if best.is_some_and(|(d, _, _)| d <= (ring as f64 - 1.0) * size) {
                break;
            }
            let (r0, r1) = (row.saturating_sub(ring), (row + ring).min(rows - 1));
            let (c0, c1) = (col.saturating_sub(ring), (col + ring).min(cols - 1));
            for r in r0..=r1 {
                let edge_row = r.abs_diff(row) == ring;
                let mut look = |c: usize| {
                    if self.is_land((r, c)) {
                        let q = self.nearest_in_cell((r, c), p);
                        let d = between(p, q);
                        if best.is_none_or(|(b, _, _)| d < b) {
                            best = Some((d, q, (r, c)));
                        }
                    }
                };
                if edge_row {
                    (c0..=c1).for_each(&mut look);
                } else {
                    for c in [c0, c1] {
                        if c.abs_diff(col) == ring {
                            look(c);
                        }
                    }
                }
            }
        }
        best.map(|(_, q, cell)| (q, cell))
    }

    fn mass_kg(&self, id: &str) -> f64 {
        let body = self
            .humans
            .registry
            .get_human(id)
            .map_or(0.0, |h| LabourBody::from_human(h).weight_kg);
        body + self.inventories.get(id).map_or(0.0, |i| i.total_mass_kg())
    }

    /// Whether the boat can carry `id` as well as everyone already in it.
    pub(super) fn room_aboard(&self, vessel: &Vessel, id: &str) -> bool {
        let others: f64 = vessel
            .aboard
            .iter()
            .filter(|other| *other != id)
            .map(|other| self.mass_kg(other))
            .sum();
        !vessel.swamped && others + self.mass_kg(id) <= vessel.capacity_kg
    }

    /// Put `id` in the water at `p`.
    pub(super) fn puts_in_the_water(&mut self, id: &str, p: Point) {
        for vessel in self.actions.vessels.values_mut() {
            vessel.aboard.remove(id);
        }
        let cell = self.sea_cell_of(p);
        // They go in as warm as they are.
        let cooled_c = self.humans.registry.get_human(id).map_or(0.0, |h| {
            (CORE_SET_POINT_C - h.body.body_temperature_c).max(0.0)
        });
        self.actions.in_the_sea.insert(
            id.to_string(),
            Swimmer {
                x_m: p.0,
                y_m: p.1,
                in_water_s: 0.0,
                cooled_c,
                holds: None,
            },
        );
        self.water_trips.remove(id);
        self.foraging.remove(id);
        self.stand_at(id, cell);
    }

    fn stand_at(&mut self, id: &str, cell: Cell) {
        if let Some(h) = self.humans.registry.get_human_mut(id) {
            h.set_runtime_position(GridPosition::new(cell.0 as i32, cell.1 as i32));
        }
        self.positions.0.remove(id);
    }

    fn step_ashore(&mut self, id: &str, cell: Cell) {
        for vessel in self.actions.vessels.values_mut() {
            vessel.aboard.remove(id);
        }
        if self.actions.in_the_sea.remove(id).is_some() {
            if let Some(h) = self.humans.registry.get_human_mut(id) {
                h.labour_met = None;
            }
        }
        self.stand_at(id, cell);
    }

    /// Settle who is in which boat and who is in the water. Anyone found
    /// standing on the sea is in the boat that is there, or swimming.
    pub(super) fn settle_who_is_at_sea(&mut self) {
        let medium = DomainLevel::Medium;
        let (rows, cols) = (self.domain.rows(medium), self.domain.cols(medium));
        // Children too young to swim are wherever their mother is.
        let mut found: Vec<(String, Cell, bool, Option<String>)> = self
            .humans
            .registry
            .iter()
            .map(|h| {
                let mother = (h.development.age_years < FED_BY_HAND_YEARS)
                    .then(|| mother_of(h))
                    .flatten();
                (
                    h.agent_id().to_string(),
                    (
                        h.position.row.clamp(0, rows as i32 - 1) as usize,
                        h.position.col.clamp(0, cols as i32 - 1) as usize,
                    ),
                    matches!(h.profile.status, HumanStatus::Alive),
                    mother,
                )
            })
            .filter(|(id, cell, _, _)| !self.is_land(*cell) || self.actions.afloat(id))
            .collect();
        found.sort_by_key(|(_, _, _, mother)| mother.is_some());
        for (id, cell, alive, mother) in found {
            if !alive || self.is_land(cell) {
                for vessel in self.actions.vessels.values_mut() {
                    vessel.aboard.remove(&id);
                }
                self.actions.in_the_sea.remove(&id);
                continue;
            }
            if let Some(mother) = mother {
                if let Some(boat) = self.actions.boat_of(&mother) {
                    if self.actions.boat_of(&id) != Some(boat) {
                        self.actions.in_the_sea.remove(&id);
                        if let Some(v) = self.actions.vessels.get_mut(&boat) {
                            v.aboard.insert(id);
                        }
                    }
                    continue;
                }
                if let Some(carrier) = self.actions.in_the_sea.get(&mother).copied() {
                    if !self.actions.in_the_sea.contains_key(&id) {
                        self.puts_in_the_water(&id, (carrier.x_m, carrier.y_m));
                    }
                    if let Some(child) = self.actions.in_the_sea.get_mut(&id) {
                        (child.x_m, child.y_m) = (carrier.x_m, carrier.y_m);
                        child.holds = carrier.holds;
                    }
                    continue;
                }
            }
            if self.actions.afloat(&id) {
                continue;
            }
            match self
                .actions
                .vessels
                .values_mut()
                .find(|v| v.position == cell && !v.swamped)
            {
                Some(vessel) => {
                    vessel.aboard.insert(id);
                }
                None => {
                    let centre = self.cell_centre(cell);
                    self.puts_in_the_water(&id, centre);
                }
            }
        }
    }

    /// Nobody strolls on the sea: whoever is in a boat is where the boat is,
    /// and whoever is in the water is where they have swum to.
    pub(super) fn hold_to_the_water(&mut self) {
        let mut held: Vec<(String, Cell)> = Vec::new();
        for vessel in self.actions.vessels.values() {
            held.extend(vessel.aboard.iter().map(|id| (id.clone(), vessel.position)));
        }
        for (id, s) in &self.actions.in_the_sea {
            held.push((id.clone(), self.sea_cell_of((s.x_m, s.y_m))));
        }
        for (id, cell) in held {
            self.stand_at(&id, cell);
        }
    }

    /// Move every boat and everyone in the water on by `dt_s`.
    pub(super) fn sea_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        self.settle_who_is_at_sea();
        if dt_s <= 0.0 {
            return Ok(());
        }
        self.the_hungry_row_home()?;
        let boats: Vec<u64> = self.actions.vessels.keys().copied().collect();
        for vid in boats {
            self.meet_the_waves(vid, dt_s);
            self.move_boat(vid, dt_s);
        }
        let swimmers: Vec<String> = self.actions.in_the_sea.keys().cloned().collect();
        for id in swimmers {
            self.swim(&id, dt_s)?;
        }
        Ok(())
    }

    /// Someone out in a boat who needs food or water, or sees the sea get up
    /// enough to turn them over, rows for the nearest shore.
    fn the_hungry_row_home(&mut self) -> Result<(), IslandLifeError> {
        let mut going: Vec<(String, u64)> = Vec::new();
        for vessel in self.actions.vessels.values() {
            if vessel.aboard.is_empty() {
                continue;
            }
            let rough = !vessel.mooring.alongside()
                && self.waves_at(self.boat_at_m(vessel)).height_m >= self.water.capsizing_sea_m;
            let rower = vessel.aboard.iter().find(|id| {
                let busy = self.actions.active.get(*id).is_some_and(|a| {
                    !matches!(
                        a.kind,
                        ActiveTimedActionKind::Fish { .. }
                            | ActiveTimedActionKind::DropAnchor { .. }
                            | ActiveTimedActionKind::RaiseAnchor { .. }
                    )
                });
                let in_need = self.humans.registry.get_human(id).is_some_and(|h| {
                    matches!(h.profile.status, HumanStatus::Alive)
                        && h.development.age_years >= FED_BY_HAND_YEARS
                        && !h.circadian.asleep
                        && (rough
                            || h.dying().is_some()
                            || h.needs.thirst >= HEAD_HOME
                            || h.needs.hunger >= HEAD_HOME)
                });
                in_need && !busy
            });
            if let Some(id) = rower {
                if vessel.operator.is_none() || vessel.operator.as_ref() == Some(id) {
                    going.push((id.clone(), vessel.id));
                }
            }
        }
        for (id, vid) in going {
            let Some(vessel) = self.actions.vessels.get(&vid) else {
                continue;
            };
            let from = vessel.position;
            let Some((_, land)) = self.nearest_land(self.boat_at_m(vessel)) else {
                continue;
            };
            // What they have caught by now goes home with them.
            let caught = self.actions.active.get(&id).and_then(|a| match a.kind {
                ActiveTimedActionKind::Fish { wanted_kg, .. } if a.duration_s > 0.0 => {
                    Some(wanted_kg * (a.worked_s / a.duration_s).clamp(0.0, 1.0))
                }
                _ => None,
            });
            self.actions.cancel_for(&id);
            if let Some(kg) = caught.filter(|kg| *kg > 0.0) {
                self.land_catch(&id, kg)?;
            }
            let request = if super::actions::is_adjacent(from, land) {
                TimedActionRequest::TravelLand {
                    dest_row: land.0,
                    dest_col: land.1,
                }
            } else {
                let toward = |a: usize, b: usize| match b.cmp(&a) {
                    std::cmp::Ordering::Less => a - 1,
                    std::cmp::Ordering::Equal => a,
                    std::cmp::Ordering::Greater => a + 1,
                };
                TimedActionRequest::TravelSea {
                    vessel_id: vid,
                    dest_row: toward(from.0, land.0),
                    dest_col: toward(from.1, land.1),
                }
            };
            // When wind and water are too strong they are carried along, and
            // try again.
            let _ = self.start_timed_action(&id, request, ActionProviderTag::Native);
        }
        Ok(())
    }

    /// Whether `id` is at their timed task, and not asleep or off for food
    /// or water.
    pub(super) fn is_at_task(&self, id: &str) -> bool {
        use crate::agents::ActionKind;
        self.humans.registry.get_human(id).is_some_and(|h| {
            matches!(h.profile.status, HumanStatus::Alive)
                && !h.circadian.asleep
                && !self.foraging.contains_key(id)
                && !self.water_trips.contains_key(id)
                && match h.economy_action.kind {
                    // The ill can sit still in a surgery.
                    ActionKind::Rest => self.actions.is_seeing_doctor(id),
                    ActionKind::SeekWater | ActionKind::SeekFood => false,
                    _ => true,
                }
        })
    }

    fn move_boat(&mut self, vid: u64, dt_s: f64) {
        let Some(vessel) = self.actions.vessels.get(&vid).cloned() else {
            return;
        };
        let at = self.boat_at_m(&vessel);
        let rower = vessel
            .operator
            .clone()
            .filter(|id| self.is_at_task(id))
            .and_then(|id| {
                let action = self.actions.active.get(&id)?;
                Some((id, action.kind.clone(), action.worked_s))
            });
        // Where they are rowing to, if they are rowing.
        let mut to = None;
        match &rower {
            Some((
                id,
                ActiveTimedActionKind::TravelSea {
                    dest_row,
                    dest_col,
                    walk_s,
                    arrived,
                    ..
                },
                worked_s,
            )) if !arrived => {
                if *worked_s < *walk_s {
                    return;
                }
                if !vessel.aboard.contains(id) {
                    if let Some(v) = self.actions.vessels.get_mut(&vid) {
                        v.aboard.insert(id.clone());
                    }
                    self.stand_at(id, vessel.position);
                    if vessel.position == (*dest_row, *dest_col) {
                        // Only getting in.
                        self.arrive(id);
                        return;
                    }
                }
                to = Some(self.cell_centre((*dest_row, *dest_col)));
            }
            Some((
                _,
                ActiveTimedActionKind::TravelLand {
                    dest_row,
                    dest_col,
                    ashore: false,
                    ..
                },
                _,
            )) => to = Some(self.nearest_in_cell((*dest_row, *dest_col), at)),
            _ => {}
        }
        if to.is_none() && vessel.mooring != Mooring::Adrift {
            return;
        }
        let set = self.set_at_m_s(at, self.water.boat_leeway);
        let (mut end, mut land) = match to {
            None => self.carried(at, set, dt_s),
            Some(to) => {
                let away_m = between(at, to);
                match made_good_m_s(at, to, VESSEL_BASE_SPEED_M_S, set) {
                    Some(speed) if speed * dt_s >= away_m => {
                        let cell = self.sea_cell_of(to);
                        if self.is_land(cell) {
                            let here = self.nearest_in_cell(vessel.position, to);
                            (here, Some(cell))
                        } else {
                            (to, None)
                        }
                    }
                    _ => {
                        let v = velocity(at, to, VESSEL_BASE_SPEED_M_S, set);
                        self.carried(at, v, dt_s)
                    }
                }
            }
        };
        let sailing = matches!(
            rower,
            Some((_, ActiveTimedActionKind::TravelSea { .. }, _)) if to.is_some()
        );
        if let (true, Some(_), Some(to)) = (sailing, land, to) {
            // Rowing round a headland: along the shore instead of into it.
            let v = velocity(at, to, VESSEL_BASE_SPEED_M_S, set);
            for along in [(v.0, 0.0), (0.0, v.1)] {
                let (p, met) = self.carried(at, along, dt_s);
                if met.is_none() && between(p, to) < between(at, to) {
                    (end, land) = (p, None);
                    break;
                }
            }
        }
        let cell = self.sea_cell_of(end);
        if let Some(v) = self.actions.vessels.get_mut(&vid) {
            v.at_m = Some(end);
            v.position = cell;
            // Ashore it is tipped out.
            v.swamped &= land.is_none();
            v.mooring = match (land, to) {
                (None, _) => Mooring::Adrift,
                (Some(_), Some(_)) => Mooring::Tied,
                (Some(_), None) => Mooring::Aground,
            };
        }
        let aboard: Vec<String> = self
            .actions
            .vessels
            .get(&vid)
            .map(|v| v.aboard.iter().cloned().collect())
            .unwrap_or_default();
        if let Some(land) = land {
            self.land_everyone(&aboard, &rower.map(|(id, _, _)| id), land);
            return;
        }
        for id in &aboard {
            self.stand_at(id, cell);
        }
        if let (Some((id, _, _)), Some(to)) = (&rower, to) {
            if between(end, to) <= 0.0 {
                self.arrive(id);
            }
        }
    }

    /// A boat has come in at `land`: everyone in it gets out. A rower who was
    /// making for the shore walks on from there.
    fn land_everyone(&mut self, aboard: &[String], rower: &Option<String>, land: Cell) {
        for id in aboard {
            let mut cell = land;
            let mut walking_on = false;
            if rower.as_ref() == Some(id) {
                if let Some(action) = self.actions.active.get_mut(id) {
                    if let ActiveTimedActionKind::TravelLand {
                        dest_row,
                        dest_col,
                        walk_s,
                        ashore,
                        ..
                    } = &mut action.kind
                    {
                        *ashore = true;
                        cell = (*dest_row, *dest_col);
                        action.worked_s = action.worked_s.min(action.duration_s);
                        action.duration_s = (action.worked_s + *walk_s).max(1.0);
                        walking_on = true;
                    }
                }
            }
            if !walking_on {
                self.actions.cancel_for(id);
            }
            self.step_ashore(id, cell);
        }
        for vessel in self.actions.vessels.values_mut() {
            if vessel
                .operator
                .as_ref()
                .is_some_and(|op| aboard.contains(op))
            {
                vessel.operator = None;
            }
        }
    }

    /// `id`'s voyage or swim has got there.
    fn arrive(&mut self, id: &str) {
        if let Some(action) = self.actions.active.get_mut(id) {
            match &mut action.kind {
                ActiveTimedActionKind::TravelSea { arrived, .. }
                | ActiveTimedActionKind::Swim { arrived, .. }
                | ActiveTimedActionKind::SwimToVessel { arrived, .. } => *arrived = true,
                _ => {}
            }
        }
    }

    /// `id` clings to the swamped `hull` for `dt_s`: they go with it, cool
    /// as somebody holding still does, and lose their grip when they are as
    /// cold as a swimmer whose arms fail.
    fn hold_on(
        &mut self,
        id: &str,
        mut s: Swimmer,
        hull: &Vessel,
        dt_s: f64,
    ) -> Result<(), IslandLifeError> {
        let water_c = self.sea_temperature_c(self.sea_cell_of((s.x_m, s.y_m)));
        s.cooled_c += self.water.cooled_still_c(s.in_water_s, dt_s, water_c);
        s.in_water_s += dt_s;
        (s.x_m, s.y_m) = self.boat_at_m(hull);
        if let Some(h) = self.humans.registry.get_human_mut(id) {
            h.circadian.asleep = false;
            h.labour_met = None;
            h.body.body_temperature_c =
                h.body.body_temperature_c.min(CORE_SET_POINT_C - s.cooled_c);
        }
        if hull.mooring.alongside() {
            if let Some((_, land)) = self.nearest_land((s.x_m, s.y_m)) {
                self.step_ashore(id, land);
                return Ok(());
            }
        }
        if s.cooled_c >= self.water.fails_at_c {
            self.drown(id);
            return Ok(());
        }
        self.actions.in_the_sea.insert(id.to_string(), s);
        self.stand_at(id, hull.position);
        Ok(())
    }

    fn drown(&mut self, id: &str) {
        let tick = self.tick;
        if let Some(h) = self.humans.registry.get_human_mut(id) {
            h.profile.status = HumanStatus::Dead;
            h.death_reason = Some("drowned".to_string());
            crate::io::global_events::log_human_died(tick, id, h.age(), Some("drowned"));
        }
        self.actions.in_the_sea.remove(id);
        self.actions.cancel_for(id);
    }

    fn swim(&mut self, id: &str, dt_s: f64) -> Result<(), IslandLifeError> {
        let Some(mut s) = self.actions.in_the_sea.get(id).copied() else {
            return Ok(());
        };
        let Some(human) = self.humans.registry.get_human(id) else {
            self.actions.in_the_sea.remove(id);
            return Ok(());
        };
        let at = (s.x_m, s.y_m);
        let carried_child =
            human.development.age_years < FED_BY_HAND_YEARS && mother_of(human).is_some();
        let swims = self.can_swim(id);
        let own_m_s = if carried_child || !swims {
            0.0
        } else {
            self.water.swim_m_s * human.strength()
        };
        let body = LabourBody::from_human(human);

        // Holding on to a swamped boat goes where it goes. They let go to
        // swim where they chose, or for a shore within their reach.
        if let Some(vid) = s.holds {
            let going = matches!(
                self.actions.active.get(id).map(|a| &a.kind),
                Some(
                    ActiveTimedActionKind::Swim { .. } | ActiveTimedActionKind::SwimToVessel { .. }
                )
            );
            let near = swims
                && self
                    .nearest_land(at)
                    .is_some_and(|(p, _)| between(at, p) <= self.water.swim_reach_m / 2.0);
            let hull = self.actions.vessels.get(&vid).cloned();
            match hull {
                Some(hull) if carried_child || !(going || near) => {
                    return self.hold_on(id, s, &hull, dt_s);
                }
                _ => s.holds = None,
            }
        }

        // Where they are making for: where they chose, or the nearest thing
        // that will save them.
        let boats = |life: &Self| -> Vec<(u64, Point)> {
            life.actions
                .vessels
                .values()
                .filter(|v| life.room_aboard(v, id))
                .map(|v| (v.id, life.boat_at_m(v)))
                .collect()
        };
        let mut boat = None;
        let to = match self.actions.active.get(id).map(|a| &a.kind) {
            Some(ActiveTimedActionKind::Swim {
                dest_row, dest_col, ..
            }) => {
                let cell = (*dest_row, *dest_col);
                Some(if self.is_land(cell) {
                    self.nearest_in_cell(cell, at)
                } else {
                    self.cell_centre(cell)
                })
            }
            Some(ActiveTimedActionKind::SwimToVessel { vessel_id, .. }) => {
                boat = boats(self).into_iter().find(|(vid, _)| vid == vessel_id);
                boat.map(|(_, p)| p)
            }
            _ => None,
        }
        .or_else(|| {
            let land = self.nearest_land(at).map(|(p, _)| p);
            let near = boats(self)
                .into_iter()
                .min_by(|a, b| between(at, a.1).total_cmp(&between(at, b.1)));
            match (land, near) {
                (Some(l), Some((_, p))) if between(at, l) <= between(at, p) => Some(l),
                (l, None) => l,
                (_, Some((vid, p))) => {
                    boat = Some((vid, p));
                    Some(p)
                }
            }
        });

        let set = self.set_at_m_s(at, self.water.swimmer_leeway);
        let away_m = to.map_or(f64::INFINITY, |p| between(at, p));
        // The boats have already moved this step.
        let gains = to
            .and_then(|p| made_good_m_s(at, p, own_m_s, set))
            .unwrap_or(0.0);
        let there = gains * dt_s + ARMS_REACH_M >= away_m;
        let (end, land) = match to {
            Some(p) if there => {
                let cell = self.sea_cell_of(p);
                if self.is_land(cell) {
                    (at, Some(cell))
                } else {
                    (p, None)
                }
            }
            Some(p) => self.carried(at, velocity(at, p, own_m_s, set), dt_s),
            None => self.carried(at, set, dt_s),
        };

        // The body: work, heat and tiredness.
        let water_c = self.sea_temperature_c(self.sea_cell_of(at));
        s.cooled_c += self.water.cooled_c(s.in_water_s, dt_s, water_c);
        s.in_water_s += dt_s;
        (s.x_m, s.y_m) = end;
        let met = self.labour.met(SWIMMING).map_err(IslandLifeError::Labour)?;
        let resting = self
            .labour
            .met(AWAKE_AT_HOME_ACTIVITY)
            .map_err(IslandLifeError::Labour)?;
        let kcal = |met: f64| {
            self.labour
                .energy_kcal(&body, met, dt_s)
                .map_err(IslandLifeError::Labour)
        };
        let extra = (kcal(met)? - kcal(resting)?).max(0.0);
        if !carried_child {
            *self.labour_kcal.entry(id.to_string()).or_insert(0.0) += extra;
            self.physiques
                .record(&self.physique_models, id, met, dt_s, 0.0);
        }
        let mut spent = false;
        let fails_at_c = self.water.fails_at_c;
        let struggles_s = self.water.struggles_s;
        if let Some(h) = self.humans.registry.get_human_mut(id) {
            h.circadian.asleep = false;
            if !carried_child {
                h.labour_met = Some(met);
            }
            h.body.body_temperature_c =
                h.body.body_temperature_c.min(CORE_SET_POINT_C - s.cooled_c);
            spent = s.cooled_c >= fails_at_c
                || h.needs.fatigue >= 1.0
                || (!swims && !carried_child && s.in_water_s >= struggles_s);
        }
        if spent && land.is_none() && !(there && boat.is_some()) {
            self.drown(id);
            return Ok(());
        }
        if let Some(land) = land {
            self.arrive(id);
            self.step_ashore(id, land);
            return Ok(());
        }
        if there {
            self.arrive(id);
            if let Some((vid, _)) = boat {
                self.actions.in_the_sea.remove(id);
                if let Some(v) = self.actions.vessels.get_mut(&vid) {
                    v.aboard.insert(id.to_string());
                    let cell = v.position;
                    self.stand_at(id, cell);
                }
                if let Some(h) = self.humans.registry.get_human_mut(id) {
                    h.labour_met = None;
                }
                return Ok(());
            }
        }
        self.actions.in_the_sea.insert(id.to_string(), s);
        let cell = self.sea_cell_of(end);
        self.stand_at(id, cell);
        Ok(())
    }
}
