//! Felled timber: the log on the ground, and getting it to the store.
//!
//! A felled stem does not go anywhere by itself. Its usable wood comes
//! down as a log lying from the stump in the direction it fell, green:
//! wood at felling holds 0.82 kg of water per kg of oven-dry wood in
//! hardwoods and 1.06 in softwoods (Wood Handbook 2010 Table 4-1, as
//! averaged by Penn State Extension; `fixtures/reference/labour/timber.json`).
//! Its size follows from its mass and the wood's basic density: a cylinder
//! of the stem's diameter, no longer than the tree was tall.
//!
//! Someone then has to move it. A founder who works the log chooses the
//! way that costs them the least time of those the estate allows:
//!
//! - **the excavator** (the estate's CAT 330): walk to the garage, track
//!   out to the log at its 5.3 km/h, pick it up in one loader cycle,
//!   track to the store carrying it, set it down, track back. Only a log
//!   within its rated lift (5,800 kg over the side at 6 m) and with fuel
//!   in the tank.
//! - **the ute** (the Ford Raptor): cross-cut the log with the axe into
//!   pieces a person can carry (no heavier than the sustainable load for
//!   their body, no longer than the ute's bed), walk to the garage, drive
//!   to the log, carry the pieces to the ute one by one, drive to the
//!   store, carry them in one by one, as many trips as the ute's payload
//!   needs, and drive the ute home.
//! - **on foot**: cross-cut it the same way and carry every piece to the
//!   store.
//!
//! Every leg is timed from the packs (walking and loaded walking, the
//! felling pack's cut time for a cross-cut through the same section,
//! vehicle speeds, the CAT's travel speed, loader-crane cycle times) and
//! costs its Compendium MET. Fuel burns as the vehicles move. A log in the
//! store keeps its water: nothing here dries it (deviation D40).

use std::collections::{HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::labour::{LabourBody, LabourError, LabourTable, LabourTool};
use crate::humans::lifecycle::WALKING_MET;

/// Where a log is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogPlace {
    /// Lying where it fell or was put down.
    Ground,
    /// On, or held by, the vehicle with this item id.
    Vehicle(u64),
    /// In the estate's timber store.
    Stored,
}

/// A log or a cross-cut piece of one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Log {
    pub id: u64,
    /// Centre (domain metres).
    pub position_m: (f64, f64),
    /// Direction from the butt end to the top end (rad, from +x).
    pub heading_rad: f64,
    pub length_m: f64,
    pub diameter_m: f64,
    /// Oven-dry wood (kg).
    pub dry_kg: f64,
    pub carbon_kgc: f64,
    /// Water held in the wood (kg).
    pub water_kg: f64,
    pub place: LogPlace,
}

/// Maximum pieces materialised by one cross-cut operation. This generous
/// bound prevents malformed persisted tasks or direct API callers from
/// turning a small snapshot into an unbounded allocation.
pub const MAX_CROSS_CUT_PIECES: u32 = 10_000;

impl Log {
    /// Mass as it is (kg): wood and water.
    pub fn green_kg(&self) -> f64 {
        self.dry_kg + self.water_kg
    }

    /// Water per kg of oven-dry wood.
    pub fn moisture_content(&self) -> f64 {
        if self.dry_kg > 0.0 {
            self.water_kg / self.dry_kg
        } else {
            0.0
        }
    }

    /// Whether this log can safely participate in geometry and material arithmetic.
    ///
    /// Logs are public data and can also arrive from persisted snapshots. Keep
    /// invalid floating-point state out of the cross-cut path before it can
    /// contaminate positions, carbon totals or water totals.
    pub(crate) fn has_valid_physical_state(&self) -> bool {
        // Registered and persisted logs must have a real ledger identifier.
        self.id > 0 && self.has_valid_unallocated_physical_state()
    }

    /// Before a new felled log enters the ledger its ID is deliberately zero;
    /// the ledger assigns the real ID only after all receipt checks succeed.
    pub(crate) fn has_valid_unallocated_physical_state(&self) -> bool {
        self.position_m.0.is_finite()
            && self.position_m.1.is_finite()
            && self.heading_rad.is_finite()
            && self.length_m.is_finite()
            && self.length_m > 0.0
            && self.diameter_m.is_finite()
            && self.diameter_m > 0.0
            // A positive-volume log must contain positive oven-dry wood and carbon;
            // zero-mass logs would otherwise bypass every carrying/load calculation.
            && self.dry_kg.is_finite()
            && self.dry_kg > 0.0
            && self.carbon_kgc.is_finite()
            && self.carbon_kgc > 0.0
            // Carbon is a component of dry matter, never a greater mass than the dry wood.
            && self.carbon_kgc <= self.dry_kg
            && self.water_kg.is_finite()
            && self.water_kg >= 0.0
            && (self.dry_kg + self.water_kg).is_finite()
            // Finite inputs may still overflow when the centre is projected
            // to either endpoint. Reject such logs at the validation boundary.
            && self.butt_m().0.is_finite()
            && self.butt_m().1.is_finite()
            && self.tip_m().0.is_finite()
            && self.tip_m().1.is_finite()
    }

    /// The butt end (domain metres).
    pub fn butt_m(&self) -> (f64, f64) {
        let half = 0.5 * self.length_m;
        (
            self.position_m.0 - half * self.heading_rad.cos(),
            self.position_m.1 - half * self.heading_rad.sin(),
        )
    }

    /// The tip end (domain metres).
    pub fn tip_m(&self) -> (f64, f64) {
        let half = 0.5 * self.length_m;
        (
            self.position_m.0 + half * self.heading_rad.cos(),
            self.position_m.1 + half * self.heading_rad.sin(),
        )
    }

    /// Cross-cut into `n` as-equal-as-binary64-allows pieces along the log,
    /// numbered from the butt with ids `first_id..first_id + n`. The final
    /// piece receives each floating-point remainder so totals are conserved.
    /// The caller must supply a reserved, one-based range whose exclusive end
    /// fits in `u64`; the material ledger enforces the reservation itself.
    pub fn cross_cut(&self, n: u32, first_id: u64) -> Vec<Log> {
        assert!(n > 0, "cross-cut piece count must be positive");
        assert!(
            n <= MAX_CROSS_CUT_PIECES,
            "cross-cut piece count exceeds safety bound"
        );
        assert!(
            self.has_valid_physical_state(),
            "cross-cut source log has invalid physical state"
        );
        assert!(first_id > 0, "log ids are one-based");
        let _end_exclusive = first_id
            .checked_add(u64::from(n))
            .expect("log id range exhausted");
        let k = f64::from(n);
        let equal_piece_len = self.length_m / k;
        let equal_dry_kg = self.dry_kg / k;
        let equal_carbon_kgc = self.carbon_kgc / k;
        let equal_water_kg = self.water_kg / k;
        let butt = self.butt_m();
        // Finite source fields can still overflow when projected into endpoints.
        // Reject impossible geometry before allocating any pieces or IDs.
        let tip = self.tip_m();
        assert!(
            butt.0.is_finite() && butt.1.is_finite() && tip.0.is_finite() && tip.1.is_finite(),
            "cross-cut endpoints must be finite"
        );
        let mut allocated_length = 0.0;
        let mut allocated_dry_kg = 0.0;
        let mut allocated_carbon_kgc = 0.0;
        let mut allocated_water_kg = 0.0;
        (0..n)
            .map(|i| {
                // Equal division can make n rounded shares sum to one ULP
                // above or below the source. Give the final piece the exact
                // remainder so timber, carbon, water and length stay closed.
                let last_piece = i == n - 1;
                let length_m = if last_piece {
                    self.length_m - allocated_length
                } else {
                    equal_piece_len
                };
                let dry_kg = if last_piece {
                    self.dry_kg - allocated_dry_kg
                } else {
                    equal_dry_kg
                };
                let carbon_kgc = if last_piece {
                    self.carbon_kgc - allocated_carbon_kgc
                } else {
                    equal_carbon_kgc
                };
                let water_kg = if last_piece {
                    self.water_kg - allocated_water_kg
                } else {
                    equal_water_kg
                };
                let along = allocated_length + 0.5 * length_m;
                allocated_length += length_m;
                allocated_dry_kg += dry_kg;
                allocated_carbon_kgc += carbon_kgc;
                allocated_water_kg += water_kg;
                Log {
                    id: first_id + u64::from(i),
                    position_m: (
                        butt.0 + along * self.heading_rad.cos(),
                        butt.1 + along * self.heading_rad.sin(),
                    ),
                    heading_rad: self.heading_rad,
                    length_m,
                    diameter_m: self.diameter_m,
                    dry_kg,
                    carbon_kgc,
                    water_kg,
                    place: self.place,
                }
            })
            .collect()
    }
}

/// The log a felled stem leaves: `dry_kg` of usable wood holding
/// `carbon_kgc`, at `moisture_content` (water per kg dry) and
/// `basic_specific_gravity` (oven-dry mass per green volume, against
/// water), lying from the stump at `stump_m` toward `heading_rad`. A
/// cylinder of the stem's diameter, shortened to the tree's height with
/// the diameter widened to keep its volume if it would be longer.
#[allow(clippy::too_many_arguments)]
pub fn felled_log(
    id: u64,
    stump_m: (f64, f64),
    heading_rad: f64,
    stem_diameter_m: f64,
    tree_height_m: f64,
    dry_kg: f64,
    carbon_kgc: f64,
    moisture_content: f64,
    basic_specific_gravity: f64,
) -> Log {
    let volume_m3 = dry_kg.max(0.0) / (basic_specific_gravity.max(1e-6) * 1_000.0);
    let mut diameter = stem_diameter_m.max(1e-3);
    let mut length = volume_m3 / (std::f64::consts::PI * diameter * diameter / 4.0);
    if length > tree_height_m && tree_height_m > 0.0 {
        length = tree_height_m;
        diameter = (4.0 * volume_m3 / (std::f64::consts::PI * length)).sqrt();
    }
    Log {
        id,
        position_m: (
            stump_m.0 + 0.5 * length * heading_rad.cos(),
            stump_m.1 + 0.5 * length * heading_rad.sin(),
        ),
        heading_rad,
        length_m: length,
        diameter_m: diameter,
        dry_kg: dry_kg.max(0.0),
        carbon_kgc: carbon_kgc.max(0.0),
        water_kg: dry_kg.max(0.0) * moisture_content.max(0.0),
        place: LogPlace::Ground,
    }
}

/// The direction a felled tree falls (rad): drawn from the tree's own id,
/// so the same tree always falls the same way.
pub fn fall_heading_rad(tree_id: u64, seed: &[u8; 32]) -> f64 {
    let mut h = blake3::Hasher::new();
    h.update(b"fall-heading");
    h.update(seed);
    h.update(&tree_id.to_le_bytes());
    let bytes = h.finalize();
    let u = u64::from_le_bytes(bytes.as_bytes()[..8].try_into().expect("8 bytes")) as f64
        / u64::MAX as f64;
    u * std::f64::consts::TAU
}

/// How a founder moves a log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HaulMethod {
    Excavator,
    Ute,
    OnFoot,
}

/// One timed piece of a haul and what it does when it is done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HaulAction {
    /// The founder walks somewhere.
    Walk,
    /// Cross-cut log `log_id` into `pieces`, with ids from `first_id`.
    CrossCut {
        log_id: u64,
        pieces: u32,
        first_id: u64,
    },
    /// One founder owns the material cut; a second founder supplies the
    /// other end of the saw and is charged separately by the life work loop.
    CrossCutCrew {
        log_id: u64,
        pieces: u32,
        first_id: u64,
        partner_id: String,
        partner_met: f64,
    },
    /// Drive a road vehicle `km`, carrying `logs`.
    Drive {
        vehicle_id: u64,
        km: f64,
        logs: Vec<u64>,
    },
    /// Carry `logs` one by one onto the vehicle.
    Load { vehicle_id: u64, logs: Vec<u64> },
    /// Carry `logs` one by one off the vehicle into the store.
    Unload { logs: Vec<u64> },
    /// Carry one piece on foot from where it lies into the store.
    CarryToStore { log_id: u64 },
    /// Run a tracked machine for `hours`, carrying `log`.
    Track {
        vehicle_id: u64,
        hours: f64,
        log: Option<u64>,
    },
    /// The machine picks the log up.
    Lift { vehicle_id: u64, log_id: u64 },
    /// The machine sets the log down in the store.
    SetDown { log_id: u64 },
}

/// A timed task of a haul.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HaulTask {
    pub action: HaulAction,
    pub duration_s: f64,
    pub met: f64,
    /// Where the founder is when it is done (domain metres).
    pub ends_at_m: (f64, f64),
}

/// A founder's haul of one log: the tasks still to do, the first under
/// way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HaulJob {
    pub log_id: u64,
    pub method: HaulMethod,
    pub tasks: VecDeque<HaulTask>,
    /// Seconds into the first task.
    pub worked_s: f64,
}

impl HaulJob {
    /// Seconds of work the whole haul takes.
    pub fn total_s(&self) -> f64 {
        self.tasks.iter().map(|t| t.duration_s).sum()
    }

    /// Whether this active job can be safely resumed from a persisted snapshot.
    ///
    /// The progress cursor is measured into the front task only. Validate all
    /// task inputs at the restore boundary before they can affect timing,
    /// energy or material state.
    pub(crate) fn has_valid_persisted_state(&self) -> bool {
        if self.log_id == 0
            || self.tasks.is_empty()
            || !self.worked_s.is_finite()
            || self.worked_s < -1e-9
        {
            return false;
        }

        let first = self.tasks.front().expect("non-empty haul task queue");
        if self.worked_s > first.duration_s + 1e-9 {
            return false;
        }

        let mut total_s = 0.0;
        for task in &self.tasks {
            if !task.duration_s.is_finite()
                || task.duration_s < 0.0
                || !task.met.is_finite()
                || task.met < 0.0
                || !task.ends_at_m.0.is_finite()
                || !task.ends_at_m.1.is_finite()
            {
                return false;
            }
            total_s += task.duration_s;
            if !total_s.is_finite() {
                return false;
            }

            let action_is_valid = match &task.action {
                HaulAction::Walk => true,
                HaulAction::CrossCut {
                    log_id,
                    pieces,
                    first_id,
                } => {
                    *log_id == self.log_id
                        && *pieces > 0
                        && *pieces <= MAX_CROSS_CUT_PIECES
                        && *first_id > 0
                        && first_id.checked_add(u64::from(*pieces)).is_some()
                }
                HaulAction::CrossCutCrew {
                    log_id,
                    pieces,
                    first_id,
                    partner_id,
                    partner_met,
                } => {
                    *log_id == self.log_id
                        && *pieces > 0
                        && *pieces <= MAX_CROSS_CUT_PIECES
                        && *first_id > 0
                        && first_id.checked_add(u64::from(*pieces)).is_some()
                        && !partner_id.trim().is_empty()
                        && partner_met.is_finite()
                        && *partner_met > 0.0
                }
                HaulAction::Drive {
                    vehicle_id,
                    km,
                    logs,
                } => *vehicle_id > 0 && km.is_finite() && *km >= 0.0 && valid_manifest(logs),
                HaulAction::Load { vehicle_id, logs } => {
                    *vehicle_id > 0 && !logs.is_empty() && valid_manifest(logs)
                }
                HaulAction::Unload { logs } => !logs.is_empty() && valid_manifest(logs),
                HaulAction::CarryToStore { log_id } => *log_id > 0,
                HaulAction::Track {
                    vehicle_id,
                    hours,
                    log,
                } => {
                    *vehicle_id > 0
                        && hours.is_finite()
                        && *hours >= 0.0
                        && log.as_ref().is_none_or(|id| *id > 0)
                }
                HaulAction::Lift { vehicle_id, log_id } => *vehicle_id > 0 && *log_id > 0,
                HaulAction::SetDown { log_id } => *log_id > 0,
            };
            if !action_is_valid {
                return false;
            }
        }

        true
    }
}

/// Reject duplicate or zero log IDs in persisted vehicle manifests.
/// Duplicate entries could otherwise debit or move the same timber twice.
fn valid_manifest(logs: &[u64]) -> bool {
    // A persisted manifest must not exceed the maximum pieces from one cross-cut.
    // Reject before allocating a potentially unbounded duplicate-detection set.
    if logs.len() > MAX_CROSS_CUT_PIECES as usize {
        return false;
    }
    let mut seen = HashSet::with_capacity(logs.len());
    logs.iter().all(|id| *id > 0 && seen.insert(*id))
}

/// The estate's places a haul runs between.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HaulSite {
    /// The garage's door (domain metres): where the vehicles are put away.
    pub garage_m: (f64, f64),
    /// Where the ute stands now.
    pub ute_m: (f64, f64),
    /// Where the excavator stands now.
    pub excavator_m: (f64, f64),
    /// The store's door: where a vehicle stops to unload.
    pub store_m: (f64, f64),
    /// How far a piece is carried from the door to the stack (m).
    pub store_carry_m: f64,
}

/// A road vehicle: item id, fuel in its tank (L), and burn (L/km).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadVehicle {
    pub item_id: u64,
    pub litres: f64,
    pub litres_per_km: f64,
}

/// A tracked machine: item id, fuel (L), and burn (L/h).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackedMachine {
    pub item_id: u64,
    pub litres: f64,
    pub litres_per_hour: f64,
}

/// What the estate has to move logs with.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fleet {
    pub ute: Option<RoadVehicle>,
    pub excavator: Option<TrackedMachine>,
}

fn distance_m(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The climb (m) along the straight line from `from` to `to` over ground
/// whose height `ground` gives: the rises summed, sampled every `step_m`.
/// Going down costs nothing extra, as in Naismith's rule.
pub fn ascent_m(
    ground: impl Fn((f64, f64)) -> f64,
    from: (f64, f64),
    to: (f64, f64),
    step_m: f64,
) -> f64 {
    let n = (distance_m(from, to) / step_m.max(1e-6))
        .ceil()
        .clamp(1.0, 10_000.0) as usize;
    let at = |i: usize| {
        let t = i as f64 / n as f64;
        ground((from.0 + t * (to.0 - from.0), from.1 + t * (to.1 - from.1)))
    };
    let mut climb = 0.0;
    let mut last = at(0);
    for i in 1..=n {
        let h = at(i);
        climb += (h - last).max(0.0);
        last = h;
    }
    climb
}

/// Whether the straight line from `from` to `to` stays on passable ground
/// (`ground` gives `Some`), sampled every `step_m`, its ends apart.
pub fn line_is_open(
    ground: &dyn Fn((f64, f64)) -> Option<f64>,
    from: (f64, f64),
    to: (f64, f64),
    step_m: f64,
) -> bool {
    let n = (distance_m(from, to) / step_m.max(1e-6))
        .ceil()
        .clamp(1.0, 10_000.0) as usize;
    (1..n).all(|i| {
        let t = i as f64 / n as f64;
        ground((from.0 + t * (to.0 - from.0), from.1 + t * (to.1 - from.1))).is_some()
    })
}

/// Shortest passable route summary between two estate points (D40).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainRoute {
    pub distance_m: f64,
    pub ascent_m: f64,
}

/// Find a passable 8-connected route from `from` to `to` over terrain where
/// `ground(pt)` returns `Some(elevation_m)` on passable cells and `None` on
/// water/buildings/cliffs. Rejects segments steeper than `max_grade` (`|dz|/ds`).
pub fn terrain_route(
    ground: impl Fn((f64, f64)) -> Option<f64>,
    from: (f64, f64),
    to: (f64, f64),
    cell_m: f64,
    max_grade: f64,
) -> Option<TerrainRoute> {
    if !from.0.is_finite()
        || !from.1.is_finite()
        || !to.0.is_finite()
        || !to.1.is_finite()
        || !(cell_m.is_finite() && cell_m > 0.0)
        || !(max_grade.is_finite() && max_grade >= 0.0)
    {
        return None;
    }
    let h_start = ground(from).filter(|h| h.is_finite())?;
    let h_goal = ground(to).filter(|h| h.is_finite())?;
    if distance_m(from, to) <= cell_m * 0.5 {
        return Some(TerrainRoute {
            distance_m: distance_m(from, to),
            ascent_m: (h_goal - h_start).max(0.0),
        });
    }

    let margin = 10;
    let min_x = from.0.min(to.0) - (margin as f64) * cell_m;
    let max_x = from.0.max(to.0) + (margin as f64) * cell_m;
    let min_y = from.1.min(to.1) - (margin as f64) * cell_m;
    let max_y = from.1.max(to.1) + (margin as f64) * cell_m;
    let cols = (((max_x - min_x) / cell_m).ceil() as usize + 1).clamp(2, 160);
    let rows = (((max_y - min_y) / cell_m).ceil() as usize + 1).clamp(2, 160);
    let step_x = (max_x - min_x) / (cols - 1) as f64;
    let step_y = (max_y - min_y) / (rows - 1) as f64;

    let to_cell = |pt: (f64, f64)| -> (usize, usize) {
        let c = ((pt.0 - min_x) / step_x)
            .round()
            .clamp(0.0, (cols - 1) as f64) as usize;
        let r = ((pt.1 - min_y) / step_y)
            .round()
            .clamp(0.0, (rows - 1) as f64) as usize;
        (r, c)
    };
    let start = to_cell(from);
    let goal = to_cell(to);

    let mut elev = vec![None; rows * cols];
    for r in 0..rows {
        for c in 0..cols {
            let pt = (min_x + c as f64 * step_x, min_y + r as f64 * step_y);
            elev[r * cols + c] = ground(pt).filter(|h| h.is_finite());
        }
    }
    elev[start.0 * cols + start.1] = Some(h_start);
    elev[goal.0 * cols + goal.1] = Some(h_goal);

    #[derive(Clone, Copy)]
    struct Node {
        cost: f64,
        dist: f64,
        climb: f64,
        idx: usize,
    }
    impl PartialEq for Node {
        fn eq(&self, other: &Self) -> bool {
            self.cost.to_bits() == other.cost.to_bits() && self.idx == other.idx
        }
    }
    impl Eq for Node {}
    impl Ord for Node {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            other
                .cost
                .total_cmp(&self.cost)
                .then_with(|| self.idx.cmp(&other.idx))
        }
    }
    impl PartialOrd for Node {
        fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(other))
        }
    }

    let n = rows * cols;
    let mut best_cost = vec![f64::INFINITY; n];
    let mut heap = std::collections::BinaryHeap::new();
    let start_idx = start.0 * cols + start.1;
    let goal_idx = goal.0 * cols + goal.1;
    best_cost[start_idx] = 0.0;
    heap.push(Node {
        cost: 0.0,
        dist: 0.0,
        climb: 0.0,
        idx: start_idx,
    });

    while let Some(cur) = heap.pop() {
        if cur.idx == goal_idx {
            return Some(TerrainRoute {
                distance_m: cur.dist,
                ascent_m: cur.climb,
            });
        }
        if cur.cost > best_cost[cur.idx] {
            continue;
        }
        let r = cur.idx / cols;
        let c = cur.idx % cols;
        let h0 = match elev[cur.idx] {
            Some(h) => h,
            None => continue,
        };
        for dr in -1_isize..=1 {
            for dc in -1_isize..=1 {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                if nr < 0 || nr >= rows as isize || nc < 0 || nc >= cols as isize {
                    continue;
                }
                let n_idx = nr as usize * cols + nc as usize;
                let Some(h1) = elev[n_idx] else {
                    continue;
                };
                let ds = ((dc as f64 * step_x).hypot(dr as f64 * step_y)).max(1e-9);
                let dz = h1 - h0;
                if (dz.abs() / ds) > max_grade {
                    continue;
                }
                let climb = dz.max(0.0);
                let next_cost = cur.cost + ds + 6.0 * climb;
                if next_cost < best_cost[n_idx] {
                    best_cost[n_idx] = next_cost;
                    heap.push(Node {
                        cost: next_cost,
                        dist: cur.dist + ds,
                        climb: cur.climb + climb,
                        idx: n_idx,
                    });
                }
            }
        }
    }
    None
}

/// Every way of moving `log` the estate allows, on flat ground; see
/// [`haul_plans_over`].
pub fn haul_plans(
    log: &Log,
    founder_m: (f64, f64),
    body: &LabourBody,
    labour: &LabourTable,
    site: &HaulSite,
    fleet: &Fleet,
    first_piece_id: u64,
) -> Result<Vec<HaulJob>, LabourError> {
    haul_plans_over(
        log,
        founder_m,
        body,
        labour,
        site,
        fleet,
        first_piece_id,
        &|_, _| 0.0,
    )
}

/// Every way of moving `log` the estate allows, with its tasks, for a
/// founder with `body` standing at `founder_m`, over ground whose climb
/// from one point to another `climb` gives (m). Cross-cut pieces take ids
/// from `first_piece_id`. Walking legs outdoors climb that ground at
/// Naismith's hour per 600 m; the carry inside the store is level; the
/// vehicles' times ignore slope.
#[allow(clippy::too_many_arguments)]
pub fn haul_plans_over(
    log: &Log,
    founder_m: (f64, f64),
    body: &LabourBody,
    labour: &LabourTable,
    site: &HaulSite,
    fleet: &Fleet,
    first_piece_id: u64,
    climb: &dyn Fn((f64, f64), (f64, f64)) -> f64,
) -> Result<Vec<HaulJob>, LabourError> {
    haul_plans_routed(
        log,
        founder_m,
        body,
        labour,
        site,
        fleet,
        first_piece_id,
        &|from, to| (distance_m(from, to), climb(from, to)),
    )
}

/// Every way of moving `log` the estate allows using a terrain-aware route
/// function returning `(distance_m, ascent_m)` between two points (D40).
#[allow(clippy::too_many_arguments)]
pub fn haul_plans_routed(
    log: &Log,
    founder_m: (f64, f64),
    body: &LabourBody,
    labour: &LabourTable,
    site: &HaulSite,
    fleet: &Fleet,
    first_piece_id: u64,
    route: &dyn Fn((f64, f64), (f64, f64)) -> (f64, f64),
) -> Result<Vec<HaulJob>, LabourError> {
    if !log.has_valid_physical_state() {
        return Err(LabourError::InvalidTimberLogState);
    }
    let valid_ute = fleet.ute.is_none_or(|ute| {
        ute.item_id > 0
            && ute.litres.is_finite()
            && ute.litres >= 0.0
            && ute.litres_per_km.is_finite()
            && ute.litres_per_km > 0.0
    });
    let valid_excavator = fleet.excavator.is_none_or(|excavator| {
        excavator.item_id > 0
            && excavator.litres.is_finite()
            && excavator.litres >= 0.0
            && excavator.litres_per_hour.is_finite()
            && excavator.litres_per_hour > 0.0
    });
    if !valid_ute || !valid_excavator {
        return Err(LabourError::InvalidVehicleState);
    }
    let walk = |d: f64| labour.walking_time_s(body, d, 0.0, 0.0);
    let leg = |from: (f64, f64), to: (f64, f64), load_kg: f64| {
        let (dist, climb) = route(from, to);
        labour.walking_time_s(body, dist, climb, load_kg)
    };
    let carry_met = labour.met("carrying_stacking_logs")?;
    let mut plans = Vec::new();
    let butt = log.butt_m();
    let to_butt = leg(founder_m, butt, 0.0)?;

    // Cross-cut pieces: none heavier than the body's sustainable load.
    let sustainable = labour.sustainable_load_kg(body)?;
    let by_mass = (log.green_kg() / sustainable.max(1e-6)).ceil().max(1.0) as u32;

    // Cross-cutting assigns the final piece the conserved binary64 remainder.
    // Check the actual pieces, not the average: a remainder can exceed a load
    // limit after many individually rounded shares have been accumulated.
    let split_within_limits = |minimum_pieces: u32,
                               max_piece_kg: f64,
                               max_piece_length_m: Option<f64>|
     -> Result<(u32, Vec<Log>), LabourError> {
        let tolerance = |limit: f64| limit.abs().max(1.0) * f64::EPSILON * 4.0;
        let mut pieces = minimum_pieces.max(1);
        loop {
            if pieces > MAX_CROSS_CUT_PIECES {
                return Err(LabourError::CrossCutLimitExceeded {
                    requested_pieces: pieces,
                    maximum_pieces: MAX_CROSS_CUT_PIECES,
                });
            }
            // Reject an exhausted one-based ID range before cross_cut can panic
            // or a later task can wrap its reserved piece identifiers.
            if first_piece_id == 0 || first_piece_id.checked_add(u64::from(pieces)).is_none() {
                return Err(LabourError::InvalidHaulJobState);
            }
            let split = log.cross_cut(pieces, first_piece_id);
            let largest_mass = split.iter().map(Log::green_kg).fold(0.0, f64::max);
            let largest_length = split.iter().map(|piece| piece.length_m).fold(0.0, f64::max);
            let mass_fits = largest_mass <= max_piece_kg + tolerance(max_piece_kg);
            let length_fits =
                max_piece_length_m.is_none_or(|limit| largest_length <= limit + tolerance(limit));
            if mass_fits && length_fits {
                return Ok((pieces, split));
            }
            let Some(next_pieces) = pieces.checked_add(1) else {
                return Err(LabourError::OverLoad {
                    carried_kg: largest_mass,
                    max_kg: max_piece_kg,
                });
            };
            pieces = next_pieces;
        }
    };
    let cut = labour.fell_tree(LabourTool::SteelAxe, log.diameter_m * 100.0)?;
    let cross_cut = |pieces: u32| HaulTask {
        action: HaulAction::CrossCut {
            log_id: log.id,
            pieces,
            first_id: first_piece_id,
        },
        // Each cut through the log is a cut through the same section the
        // felling cut went through.
        duration_s: to_butt + f64::from(pieces - 1) * cut.duration_s,
        met: if pieces > 1 { cut.met } else { WALKING_MET },
        ends_at_m: butt,
    };

    // The ute.
    if let Some(ute) = fleet.ute {
        let bed = labour.ute_bed_length_m()?;
        let payload = labour.ute_payload_kg()?;
        let (pieces, ute_pieces) = split_within_limits(
            by_mass.max((log.length_m / bed).ceil() as u32),
            sustainable.min(payload),
            Some(bed),
        )?;
        let largest_piece_kg = ute_pieces.iter().map(Log::green_kg).fold(0.0, f64::max);
        let per_trip = ((payload / largest_piece_kg.max(f64::MIN_POSITIVE)).floor() as u32).max(1);
        let speed = labour.vehicle_speed_m_s("farm_track")?;
        let drive_met = labour.met("driving_light_truck")?;
        let mut tasks = VecDeque::new();
        tasks.push_back(cross_cut(pieces));
        tasks.push_back(HaulTask {
            action: HaulAction::Walk,
            duration_s: leg(butt, site.ute_m, 0.0)?,
            met: WALKING_MET,
            ends_at_m: site.ute_m,
        });
        let drive = |from: (f64, f64), to: (f64, f64), logs: Vec<u64>| {
            let dist = route(from, to).0;
            HaulTask {
                action: HaulAction::Drive {
                    vehicle_id: ute.item_id,
                    km: dist / 1_000.0,
                    logs,
                },
                duration_s: dist / speed,
                met: drive_met,
                ends_at_m: to,
            }
        };
        tasks.push_back(drive(site.ute_m, butt, Vec::new()));
        let ids: Vec<u64> = (0..pieces).map(|i| first_piece_id + u64::from(i)).collect();
        let mut km = route(site.ute_m, butt).0 / 1_000.0;
        for (t, trip) in ids.chunks(per_trip as usize).enumerate() {
            let (mut carry_s, mut back_s) = (0.0, 0.0);
            for &id in trip {
                let piece = &ute_pieces[(id - first_piece_id) as usize];
                carry_s += leg(piece.position_m, butt, piece.green_kg())?;
                back_s += leg(butt, piece.position_m, 0.0)?;
            }
            tasks.push_back(HaulTask {
                action: HaulAction::Load {
                    vehicle_id: ute.item_id,
                    logs: trip.to_vec(),
                },
                duration_s: carry_s + back_s,
                met: (carry_s * carry_met + back_s * WALKING_MET) / (carry_s + back_s).max(1e-9),
                ends_at_m: butt,
            });
            tasks.push_back(drive(butt, site.store_m, trip.to_vec()));
            let n = trip.len() as f64;
            let mut carry_s = 0.0;
            for &id in trip {
                let piece_kg = ute_pieces[(id - first_piece_id) as usize].green_kg();
                carry_s += labour.walking_time_s(body, site.store_carry_m, 0.0, piece_kg)?;
            }
            let back_s = n * walk(site.store_carry_m)?;
            tasks.push_back(HaulTask {
                action: HaulAction::Unload {
                    logs: trip.to_vec(),
                },
                duration_s: carry_s + back_s,
                met: (carry_s * carry_met + back_s * WALKING_MET) / (carry_s + back_s).max(1e-9),
                ends_at_m: site.store_m,
            });
            km += route(butt, site.store_m).0 / 1_000.0;
            if (t + 1) * (per_trip as usize) < ids.len() {
                tasks.push_back(drive(site.store_m, butt, Vec::new()));
                km += route(site.store_m, butt).0 / 1_000.0;
            }
        }
        tasks.push_back(drive(site.store_m, site.garage_m, Vec::new()));
        km += route(site.store_m, site.garage_m).0 / 1_000.0;
        if ute.litres >= km * ute.litres_per_km {
            plans.push(HaulJob {
                log_id: log.id,
                method: HaulMethod::Ute,
                tasks,
                worked_s: 0.0,
            });
        }
    }

    // On foot: every piece carried to the store.
    {
        let (pieces, foot_pieces) = split_within_limits(by_mass, sustainable, None)?;
        let mut tasks = VecDeque::new();
        tasks.push_back(cross_cut(pieces));
        let mut at = butt;
        for i in 0..pieces {
            let id = first_piece_id + u64::from(i);
            let piece = &foot_pieces[i as usize];
            let p = piece.position_m;
            let piece_kg = piece.green_kg();
            let to_piece = leg(at, p, 0.0)?;
            let carry_s = leg(p, site.store_m, piece_kg)?
                + labour.walking_time_s(body, site.store_carry_m, 0.0, piece_kg)?;
            let back_s = walk(site.store_carry_m)?;
            let walk_s = to_piece + back_s;
            tasks.push_back(HaulTask {
                action: HaulAction::CarryToStore { log_id: id },
                duration_s: walk_s + carry_s,
                met: (carry_s * carry_met + walk_s * WALKING_MET) / (carry_s + walk_s).max(1e-9),
                ends_at_m: site.store_m,
            });
            at = site.store_m;
        }
        plans.push(HaulJob {
            log_id: log.id,
            method: HaulMethod::OnFoot,
            tasks,
            worked_s: 0.0,
        });
    }

    // The excavator, for a log within its rated lift.
    if let Some(ex) = fleet.excavator {
        if log.green_kg() <= labour.excavator_lift_kg()? {
            let speed = labour.excavator_travel_m_s()?;
            let op_met = labour.met("operating_heavy_equipment")?;
            let track = |from: (f64, f64), to: (f64, f64), log_id: Option<u64>| {
                let s = route(from, to).0 / speed;
                HaulTask {
                    action: HaulAction::Track {
                        vehicle_id: ex.item_id,
                        hours: s / 3_600.0,
                        log: log_id,
                    },
                    duration_s: s,
                    met: op_met,
                    ends_at_m: to,
                }
            };
            // The CAT has no grapple: the log is slung with the shed's
            // rope before the lift and freed after it, by the operator, who
            // walks from the cab to the log and back each time: the machine
            // stands at the radius its lift is rated at.
            let to_log_and_back = 2.0 * walk(labour.excavator_lift_radius_m()?)?;
            let lift_s = to_log_and_back
                + labour.log_rigging_s("hook")?
                + labour.crane_cycle_s("loading")?;
            let set_s = labour.crane_cycle_s("unloading")?
                + labour.log_rigging_s("unhook")?
                + to_log_and_back;
            let tasks: VecDeque<HaulTask> = [
                HaulTask {
                    action: HaulAction::Walk,
                    duration_s: leg(founder_m, site.excavator_m, 0.0)?,
                    met: WALKING_MET,
                    ends_at_m: site.excavator_m,
                },
                track(site.excavator_m, log.position_m, None),
                HaulTask {
                    action: HaulAction::Lift {
                        vehicle_id: ex.item_id,
                        log_id: log.id,
                    },
                    duration_s: lift_s,
                    met: op_met,
                    ends_at_m: log.position_m,
                },
                track(log.position_m, site.store_m, Some(log.id)),
                HaulTask {
                    action: HaulAction::SetDown { log_id: log.id },
                    duration_s: set_s,
                    met: op_met,
                    ends_at_m: site.store_m,
                },
                track(site.store_m, site.garage_m, None),
            ]
            .into_iter()
            .collect();
            let hours: f64 = tasks
                .iter()
                .map(|t| match t.action {
                    HaulAction::Track { hours, .. } => hours,
                    HaulAction::Lift { .. } | HaulAction::SetDown { .. } => t.duration_s / 3_600.0,
                    _ => 0.0,
                })
                .sum();
            if ex.litres >= hours * ex.litres_per_hour {
                plans.push(HaulJob {
                    log_id: log.id,
                    method: HaulMethod::Excavator,
                    tasks,
                    worked_s: 0.0,
                });
            }
        }
    }
    Ok(plans)
}

/// The plan that costs the founder the least time.
pub fn quickest(plans: Vec<HaulJob>) -> Option<HaulJob> {
    plans
        .into_iter()
        .min_by(|a, b| a.total_s().total_cmp(&b.total_s()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "cross-cut source log has invalid physical state")]
    fn cross_cut_rejects_finite_source_with_overflowed_endpoint() {
        let log = Log {
            id: 1,
            position_m: (f64::MAX, 0.0),
            heading_rad: std::f64::consts::PI,
            length_m: 1.0e308,
            diameter_m: 0.5,
            dry_kg: 100.0,
            carbon_kgc: 50.0,
            water_kg: 50.0,
            place: LogPlace::Ground,
        };
        assert!(!log.has_valid_physical_state());
        let _ = log.cross_cut(2, 10);
    }

    #[test]
    fn a_walk_climbs_the_rises_along_it_and_going_down_is_free() {
        let flat = ascent_m(|_| 120.0, (0.0, 0.0), (500.0, 0.0), 5.0);
        assert_eq!(flat, 0.0);
        // A steady 10% grade over 300 m: 30 m of climb, either sampling.
        let ramp = |p: (f64, f64)| 0.1 * p.0;
        for step in [1.0, 7.0, 50.0] {
            let up = ascent_m(ramp, (0.0, 0.0), (300.0, 0.0), step);
            assert!((up - 30.0).abs() < 1e-9, "step {step}: {up}");
            assert_eq!(ascent_m(ramp, (300.0, 0.0), (0.0, 0.0), step), 0.0);
        }
        // Over a 20 m hump and back down: only the way up counts.
        let hump = |p: (f64, f64)| 20.0 * (1.0 - ((p.0 - 100.0) / 100.0).abs()).max(0.0);
        let over = ascent_m(hump, (0.0, 0.0), (200.0, 0.0), 1.0);
        assert!((over - 20.0).abs() < 1e-9, "{over}");
    }

    fn log() -> Log {
        felled_log(1, (0.0, 0.0), 0.0, 0.30, 20.0, 400.0, 190.0, 0.82, 0.52)
    }

    #[test]
    fn a_felled_log_is_green_and_lies_from_the_stump() {
        let l = log();
        assert!((l.water_kg - 0.82 * 400.0).abs() < 1e-9);
        assert!((l.green_kg() - 728.0).abs() < 1e-9);
        // 400 kg dry at 520 kg/m^3: 0.769 m^3, a 0.30 m cylinder 10.9 m long.
        let v = 400.0 / 520.0;
        assert!((l.length_m - v / (std::f64::consts::PI * 0.0225)).abs() < 1e-9);
        assert!(l.butt_m().0.abs() < 1e-9 && l.butt_m().1.abs() < 1e-9);
        assert_eq!(l.place, LogPlace::Ground);
        // Too long for the tree: shortened to its height, volume kept.
        let short = felled_log(2, (0.0, 0.0), 0.0, 0.10, 5.0, 400.0, 190.0, 0.82, 0.52);
        assert_eq!(short.length_m, 5.0);
        let vol = std::f64::consts::PI * short.diameter_m * short.diameter_m / 4.0 * 5.0;
        assert!((vol - v).abs() < 1e-9);
    }

    #[test]
    fn cross_cutting_keeps_every_kilogram_and_lays_the_pieces_end_to_end() {
        let l = log();
        let pieces = l.cross_cut(4, 10);
        assert_eq!(pieces.len(), 4);
        let sum = |f: fn(&Log) -> f64| pieces.iter().map(f).sum::<f64>();
        assert!((sum(|p| p.dry_kg) - l.dry_kg).abs() < 1e-9);
        assert!((sum(|p| p.water_kg) - l.water_kg).abs() < 1e-9);
        assert!((sum(|p| p.carbon_kgc) - l.carbon_kgc).abs() < 1e-9);
        assert!((sum(|p| p.length_m) - l.length_m).abs() < 1e-9);
        assert_eq!(pieces[0].id, 10);
        assert!(pieces
            .windows(2)
            .all(|w| w[1].position_m.0 > w[0].position_m.0));
    }

    #[test]
    fn cross_cutting_assigns_floating_point_remainders_without_losing_material() {
        let l = Log {
            id: 7,
            position_m: (12.0, -4.0),
            heading_rad: 0.37,
            length_m: 7.123456789012345,
            diameter_m: 0.30,
            dry_kg: 914.6308346979964,
            carbon_kgc: 7.123456789012345,
            water_kg: 54.3210987654321,
            place: LogPlace::Stored,
        };

        // Exercise both small cuts and the public allocation ceiling. The
        // final remainder must keep every conserved quantity bit-identical
        // regardless of how many rounded equal shares precede it.
        for count in [2, 3, 4, 7, 14, 257, MAX_CROSS_CUT_PIECES] {
            let pieces = l.cross_cut(count, 100);
            let sum = |field: fn(&Log) -> f64| pieces.iter().map(field).sum::<f64>();

            assert_eq!(pieces.len(), count as usize);
            assert_eq!(pieces.first().expect("at least one piece").id, 100);
            assert_eq!(
                pieces.last().expect("at least one piece").id,
                100 + u64::from(count) - 1
            );
            assert_eq!(sum(|piece| piece.dry_kg).to_bits(), l.dry_kg.to_bits());
            assert_eq!(
                sum(|piece| piece.carbon_kgc).to_bits(),
                l.carbon_kgc.to_bits()
            );
            assert_eq!(sum(|piece| piece.water_kg).to_bits(), l.water_kg.to_bits());
            assert_eq!(sum(|piece| piece.length_m).to_bits(), l.length_m.to_bits());
            assert!(pieces.iter().all(|piece| {
                piece.length_m.is_finite()
                    && piece.length_m > 0.0
                    && piece.dry_kg.is_finite()
                    && piece.dry_kg >= 0.0
                    && piece.carbon_kgc.is_finite()
                    && piece.carbon_kgc >= 0.0
                    && piece.water_kg.is_finite()
                    && piece.water_kg >= 0.0
            }));
        }
    }

    #[test]
    #[should_panic(expected = "cross-cut piece count must be positive")]
    fn cross_cut_rejects_zero_piece_count_before_materialising() {
        let _ = log().cross_cut(0, 1);
    }

    #[test]
    #[should_panic(expected = "log ids are one-based")]
    fn cross_cut_rejects_zero_piece_id_before_materialising() {
        let _ = log().cross_cut(1, 0);
    }

    #[test]
    #[should_panic(expected = "log id range exhausted")]
    fn cross_cut_rejects_overflowing_piece_id_range_before_materialising() {
        let _ = log().cross_cut(2, u64::MAX);
    }

    #[test]
    fn cross_cut_accepts_the_last_non_overflowing_piece_id_range() {
        let pieces = log().cross_cut(1, u64::MAX - 1);
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].id, u64::MAX - 1);
    }

    #[test]
    fn a_tree_falls_the_same_way_every_time() {
        let seed = [7u8; 32];
        assert_eq!(fall_heading_rad(5, &seed), fall_heading_rad(5, &seed));
        assert_ne!(fall_heading_rad(5, &seed), fall_heading_rad(6, &seed));
        let h = fall_heading_rad(5, &seed);
        assert!((0.0..std::f64::consts::TAU).contains(&h));
    }

    fn labour() -> LabourTable {
        LabourTable::load_default().expect("reference packs load")
    }

    fn body() -> LabourBody {
        LabourBody {
            sex: crate::humans::BiologicalSex::Male,
            age_years: 30.0,
            height_cm: 178.0,
            weight_kg: 80.0,
        }
    }

    fn site() -> HaulSite {
        HaulSite {
            garage_m: (100.0, 0.0),
            ute_m: (100.0, 0.0),
            excavator_m: (100.0, 0.0),
            store_m: (120.0, 0.0),
            store_carry_m: 4.0,
        }
    }

    fn fleet(ute_litres: f64, ex_litres: f64) -> Fleet {
        Fleet {
            ute: Some(RoadVehicle {
                item_id: 1,
                litres: ute_litres,
                litres_per_km: 0.27,
            }),
            excavator: Some(TrackedMachine {
                item_id: 2,
                litres: ex_litres,
                litres_per_hour: 32.4,
            }),
        }
    }

    #[test]
    fn haul_planning_returns_a_typed_error_for_invalid_source_log_state() {
        let (labour, body) = (labour(), body());
        let mut invalid_logs = Vec::new();

        let mut zero_dry_mass = log();
        zero_dry_mass.dry_kg = 0.0;
        zero_dry_mass.carbon_kgc = 0.0;
        invalid_logs.push(zero_dry_mass);

        let mut zero_carbon = log();
        zero_carbon.carbon_kgc = 0.0;
        invalid_logs.push(zero_carbon);

        let mut carbon_exceeds_dry_mass = log();
        carbon_exceeds_dry_mass.carbon_kgc = carbon_exceeds_dry_mass.dry_kg + 1.0;
        invalid_logs.push(carbon_exceeds_dry_mass);

        let mut non_finite_position = log();
        non_finite_position.position_m.0 = f64::NAN;
        invalid_logs.push(non_finite_position);

        for invalid in invalid_logs {
            let result = haul_plans(
                &invalid,
                (0.0, 0.0),
                &body,
                &labour,
                &site(),
                &fleet(100.0, 0.0),
                100,
            );
            assert!(
                matches!(result, Err(LabourError::InvalidTimberLogState)),
                "invalid source log must be rejected before cross-cut materialisation: {result:?}"
            );
        }
    }

    #[test]
    fn haul_planning_rejects_malformed_road_and_tracked_vehicle_state() {
        let (labour, body) = (labour(), body());
        let l = log();
        let valid_ute = RoadVehicle {
            item_id: 1,
            litres: 100.0,
            litres_per_km: 0.27,
        };
        let valid_excavator = TrackedMachine {
            item_id: 2,
            litres: 100.0,
            litres_per_hour: 32.4,
        };

        let invalid_utes = [
            RoadVehicle {
                item_id: 0,
                ..valid_ute
            },
            RoadVehicle {
                litres: -1.0,
                ..valid_ute
            },
            RoadVehicle {
                litres: f64::NAN,
                ..valid_ute
            },
            RoadVehicle {
                litres: f64::INFINITY,
                ..valid_ute
            },
            RoadVehicle {
                litres_per_km: 0.0,
                ..valid_ute
            },
            RoadVehicle {
                litres_per_km: -0.1,
                ..valid_ute
            },
            RoadVehicle {
                litres_per_km: f64::NAN,
                ..valid_ute
            },
            RoadVehicle {
                litres_per_km: f64::INFINITY,
                ..valid_ute
            },
        ];
        for ute in invalid_utes {
            let result = haul_plans(
                &l,
                (0.0, 0.0),
                &body,
                &labour,
                &site(),
                &Fleet {
                    ute: Some(ute),
                    excavator: None,
                },
                100,
            );
            assert!(
                matches!(result, Err(LabourError::InvalidVehicleState)),
                "malformed road vehicle must be rejected before planning: {result:?}"
            );
        }

        let invalid_excavators = [
            TrackedMachine {
                item_id: 0,
                ..valid_excavator
            },
            TrackedMachine {
                litres: -1.0,
                ..valid_excavator
            },
            TrackedMachine {
                litres: f64::NAN,
                ..valid_excavator
            },
            TrackedMachine {
                litres: f64::INFINITY,
                ..valid_excavator
            },
            TrackedMachine {
                litres_per_hour: 0.0,
                ..valid_excavator
            },
            TrackedMachine {
                litres_per_hour: -0.1,
                ..valid_excavator
            },
            TrackedMachine {
                litres_per_hour: f64::NAN,
                ..valid_excavator
            },
            TrackedMachine {
                litres_per_hour: f64::INFINITY,
                ..valid_excavator
            },
        ];
        for excavator in invalid_excavators {
            let result = haul_plans(
                &l,
                (0.0, 0.0),
                &body,
                &labour,
                &site(),
                &Fleet {
                    ute: None,
                    excavator: Some(excavator),
                },
                100,
            );
            assert!(
                matches!(result, Err(LabourError::InvalidVehicleState)),
                "malformed tracked vehicle must be rejected before planning: {result:?}"
            );
        }
    }

    #[test]
    fn by_hand_a_log_is_cut_into_pieces_a_body_can_carry_and_the_ute_takes_its_payload() {
        let (labour, body) = (labour(), body());
        let l = log();
        let plans = haul_plans(
            &l,
            (0.0, 0.0),
            &body,
            &labour,
            &site(),
            &fleet(100.0, 0.0),
            100,
        )
        .unwrap();
        let ute = plans
            .iter()
            .find(|p| p.method == HaulMethod::Ute)
            .expect("a ute plan");
        let pieces = match &ute.tasks[0].action {
            HaulAction::CrossCut { pieces, .. } => *pieces,
            other => panic!("starts with {other:?}"),
        };
        let piece_kg = l.green_kg() / f64::from(pieces);
        assert!(piece_kg <= labour.sustainable_load_kg(&body).unwrap() + 1e-9);
        assert!(l.length_m / f64::from(pieces) <= labour.ute_bed_length_m().unwrap() + 1e-9);
        let payload = labour.ute_payload_kg().unwrap();
        let mut loaded = 0;
        for t in &ute.tasks {
            if let HaulAction::Load { logs, .. } = &t.action {
                assert!(
                    logs.len() as f64 * piece_kg <= payload + 1e-9,
                    "over the payload"
                );
                loaded += logs.len();
            }
        }
        assert_eq!(loaded, pieces as usize, "every piece goes on the ute");
        // Cutting takes the felling pack's cut time per cut.
        let cut = labour
            .fell_tree(LabourTool::SteelAxe, l.diameter_m * 100.0)
            .unwrap()
            .duration_s;
        assert!(ute.tasks[0].duration_s >= f64::from(pieces - 1) * cut);
        // With no fuel in the excavator, the quickest is a hand method.
        let best = quickest(plans).unwrap();
        assert_ne!(best.method, HaulMethod::Excavator);
    }

    #[test]
    fn haul_plans_recut_a_conserved_remainder_above_the_sustainable_load() {
        let (labour, body) = (labour(), body());
        let sustainable = labour.sustainable_load_kg(&body).unwrap();
        // At this count, repeated equal shares accumulate low enough that the
        // final conserved remainder exceeds the sustainable limit materially.
        let minimum_pieces = 9_928u32;
        let total_kg = sustainable * f64::from(minimum_pieces);
        let log = Log {
            id: 77,
            position_m: (0.0, 0.0),
            heading_rad: 0.0,
            length_m: 1.0,
            diameter_m: 0.30,
            dry_kg: total_kg,
            carbon_kgc: total_kg * 0.5,
            water_kg: 0.0,
            place: LogPlace::Ground,
        };
        assert_eq!((log.green_kg() / sustainable).ceil() as u32, minimum_pieces);

        let tolerance = sustainable.abs().max(1.0) * f64::EPSILON * 4.0;
        let initial = log.cross_cut(minimum_pieces, 100);
        let initial_largest = initial.iter().map(Log::green_kg).fold(0.0, f64::max);
        assert!(
            initial_largest > sustainable + tolerance,
            "fixture must expose the rounded residual: {initial_largest} > {sustainable}"
        );

        let site = site();
        let plans = haul_plans(
            &log,
            (0.0, 0.0),
            &body,
            &labour,
            &site,
            &fleet(1_000.0, 0.0),
            100,
        )
        .unwrap();
        let ute = plans
            .iter()
            .find(|plan| plan.method == HaulMethod::Ute)
            .expect("a ute plan");
        let planned_pieces = match &ute.tasks[0].action {
            HaulAction::CrossCut { pieces, .. } => *pieces,
            other => panic!("starts with {other:?}"),
        };
        assert_eq!(planned_pieces, minimum_pieces + 1);

        let pieces = log.cross_cut(planned_pieces, 100);
        let largest_piece_kg = pieces.iter().map(Log::green_kg).fold(0.0, f64::max);
        assert!(largest_piece_kg <= sustainable + tolerance);

        let payload = labour.ute_payload_kg().unwrap();
        let payload_tolerance = payload.abs().max(1.0) * f64::EPSILON * 4.0;
        let max_pieces_per_trip = (payload / largest_piece_kg).floor() as usize;
        let mut loaded = 0usize;
        for task in &ute.tasks {
            if let HaulAction::Load { logs, .. } = &task.action {
                let trip_kg = logs
                    .iter()
                    .map(|id| pieces[(*id - 100) as usize].green_kg())
                    .sum::<f64>();
                assert!(
                    trip_kg <= payload + payload_tolerance,
                    "ute payload exceeded: {trip_kg}"
                );
                assert!(logs.len() <= max_pieces_per_trip);
                loaded += logs.len();
            }
        }
        assert_eq!(loaded, planned_pieces as usize);

        let foot = plans
            .iter()
            .find(|plan| plan.method == HaulMethod::OnFoot)
            .expect("an on-foot plan");
        let foot_piece_count = match &foot.tasks[0].action {
            HaulAction::CrossCut { pieces, .. } => *pieces,
            other => panic!("starts with {other:?}"),
        };
        assert_eq!(foot_piece_count, planned_pieces);

        // The final CarryToStore task must price the actual residual piece,
        // not the log's average mass.
        let last_index = (planned_pieces - 1) as usize;
        let last_piece = &pieces[last_index];
        let last_id = 100 + u64::from(planned_pieces - 1);
        let last_task = foot
            .tasks
            .iter()
            .find(|task| matches!(&task.action, HaulAction::CarryToStore { log_id } if *log_id == last_id))
            .expect("last piece carry task");
        let to_piece = labour
            .walking_time_s(
                &body,
                distance_m(site.store_m, last_piece.position_m),
                0.0,
                0.0,
            )
            .unwrap();
        let back_empty = labour
            .walking_time_s(&body, site.store_carry_m, 0.0, 0.0)
            .unwrap();
        let carry_loaded = labour
            .walking_time_s(
                &body,
                distance_m(last_piece.position_m, site.store_m),
                0.0,
                last_piece.green_kg(),
            )
            .unwrap();
        let stack_loaded = labour
            .walking_time_s(&body, site.store_carry_m, 0.0, last_piece.green_kg())
            .unwrap();
        let expected_duration = (to_piece + back_empty) + (carry_loaded + stack_loaded);
        assert_eq!(last_task.duration_s, expected_duration);
    }

    #[test]
    fn ute_haul_plan_recuts_when_the_conserved_length_remainder_exceeds_the_bed() {
        let (labour, body) = (labour(), body());
        let bed = labour.ute_bed_length_m().unwrap();
        let minimum_pieces = 13u32;
        // Five representable steps below bed * 13 keeps ceil(length / bed) at
        // 13 while repeated equal shares leave the final conserved remainder
        // more than four ULPs longer than the ute bed.
        let length_m = f64::from_bits((bed * f64::from(minimum_pieces)).to_bits() - 5);
        assert_eq!((length_m / bed).ceil() as u32, minimum_pieces);
        let log = Log {
            id: 78,
            position_m: (0.0, 0.0),
            heading_rad: 0.0,
            length_m,
            diameter_m: 0.30,
            dry_kg: 10.0,
            carbon_kgc: 5.0,
            water_kg: 0.0,
            place: LogPlace::Ground,
        };
        let tolerance = bed.abs().max(1.0) * f64::EPSILON * 4.0;
        let initial = log.cross_cut(minimum_pieces, 200);
        let initial_largest = initial
            .iter()
            .map(|piece| piece.length_m)
            .fold(0.0, f64::max);
        assert!(initial_largest > bed + tolerance);

        let plans = haul_plans(
            &log,
            (0.0, 0.0),
            &body,
            &labour,
            &site(),
            &fleet(1_000.0, 0.0),
            200,
        )
        .unwrap();
        let ute = plans
            .iter()
            .find(|plan| plan.method == HaulMethod::Ute)
            .expect("a ute plan");
        let planned_pieces = match &ute.tasks[0].action {
            HaulAction::CrossCut { pieces, .. } => *pieces,
            other => panic!("starts with {other:?}"),
        };
        assert_eq!(planned_pieces, minimum_pieces + 1);

        let pieces = log.cross_cut(planned_pieces, 200);
        let largest_piece_m = pieces
            .iter()
            .map(|piece| piece.length_m)
            .fold(0.0, f64::max);
        assert!(largest_piece_m <= bed + tolerance);
    }

    #[test]
    fn physical_state_rejects_finite_coordinates_with_overflowing_endpoints() {
        let mut source = log();
        source.position_m = (f64::MAX, 0.0);
        source.length_m = f64::MAX;
        source.heading_rad = 0.0;
        assert!(!source.has_valid_physical_state());
        assert!(!source.tip_m().0.is_finite());
    }

    #[test]
    fn persisted_haul_rejects_cross_cut_for_a_different_source_log() {
        for crew in [false, true] {
            let action = if crew {
                HaulAction::CrossCutCrew {
                    log_id: 99,
                    pieces: 2,
                    first_id: 100,
                    partner_id: "partner".to_owned(),
                    partner_met: 3.0,
                }
            } else {
                HaulAction::CrossCut {
                    log_id: 99,
                    pieces: 2,
                    first_id: 100,
                }
            };
            let job = HaulJob {
                log_id: 42,
                method: HaulMethod::OnFoot,
                tasks: VecDeque::from([HaulTask {
                    action,
                    duration_s: 60.0,
                    met: 3.0,
                    ends_at_m: (0.0, 0.0),
                }]),
                worked_s: 0.0,
            };
            assert!(!job.has_valid_persisted_state());
        }
    }

    #[test]
    fn persisted_haul_rejects_empty_load_and_unload_manifests() {
        for action in [
            HaulAction::Load {
                vehicle_id: 7,
                logs: vec![],
            },
            HaulAction::Unload { logs: vec![] },
        ] {
            let job = HaulJob {
                log_id: 42,
                method: HaulMethod::Ute,
                tasks: VecDeque::from([HaulTask {
                    action,
                    duration_s: 10.0,
                    met: 2.0,
                    ends_at_m: (0.0, 0.0),
                }]),
                worked_s: 0.0,
            };
            assert!(!job.has_valid_persisted_state());
        }
        // Empty return drives remain legitimate after unloading timber.
        let return_drive = HaulJob {
            log_id: 42,
            method: HaulMethod::Ute,
            tasks: VecDeque::from([HaulTask {
                action: HaulAction::Drive {
                    vehicle_id: 7,
                    km: 1.0,
                    logs: vec![],
                },
                duration_s: 10.0,
                met: 2.0,
                ends_at_m: (0.0, 0.0),
            }]),
            worked_s: 0.0,
        };
        assert!(return_drive.has_valid_persisted_state());
    }

    #[test]
    fn persisted_haul_rejects_duplicate_vehicle_manifest_ids() {
        for action in [
            HaulAction::Drive {
                vehicle_id: 7,
                km: 1.0,
                logs: vec![42, 42],
            },
            HaulAction::Load {
                vehicle_id: 7,
                logs: vec![42, 42],
            },
            HaulAction::Unload { logs: vec![42, 42] },
        ] {
            let job = HaulJob {
                log_id: 42,
                method: HaulMethod::Ute,
                tasks: VecDeque::from([HaulTask {
                    action,
                    duration_s: 10.0,
                    met: 2.0,
                    ends_at_m: (0.0, 0.0),
                }]),
                worked_s: 0.0,
            };
            assert!(!job.has_valid_persisted_state());
        }
        assert!(valid_manifest(&[42, 43]));
        assert!(!valid_manifest(&[0]));
        assert!(valid_manifest(
            &(1..=MAX_CROSS_CUT_PIECES as u64).collect::<Vec<_>>()
        ));
        assert!(!valid_manifest(
            &(1..=MAX_CROSS_CUT_PIECES as u64 + 1).collect::<Vec<_>>()
        ));
    }

    #[test]
    fn haul_planner_rejects_exhausted_piece_ids_before_cross_cut() {
        let (labour, body) = (labour(), body());
        for first_id in [0, u64::MAX] {
            let result = haul_plans(
                &log(),
                (0.0, 0.0),
                &body,
                &labour,
                &site(),
                &fleet(100.0, 0.0),
                first_id,
            );
            assert!(matches!(result, Err(LabourError::InvalidHaulJobState)));
        }
    }

    #[test]
    fn the_excavator_lifts_only_what_it_is_rated_for_and_only_with_fuel() {
        let (labour, body) = (labour(), body());
        let l = log();
        let plans = haul_plans(
            &l,
            (0.0, 0.0),
            &body,
            &labour,
            &site(),
            &fleet(100.0, 474.0),
            100,
        )
        .unwrap();
        let ex = plans
            .iter()
            .find(|p| p.method == HaulMethod::Excavator)
            .expect("an excavator plan");
        // Track out at the CAT's 5.3 km/h.
        let track = ex
            .tasks
            .iter()
            .find(|t| matches!(t.action, HaulAction::Track { .. }))
            .unwrap();
        let d = (l.position_m.0 - 100.0).hypot(l.position_m.1);
        assert!((track.duration_s - d / (5.3 / 3.6)).abs() < 1e-9);
        // With no grapple the log is slung by hand before the crane's
        // pick-up and freed after its set-down: the measured hook and
        // unhook on top of the loader cycles, and the operator's walk to the
        // log 6 m from the machine and back.
        let walk = 2.0 * labour.walking_time_s(&body, 6.0, 0.0, 0.0).unwrap();
        assert!(walk > 0.0);
        let lift = ex
            .tasks
            .iter()
            .find(|t| matches!(t.action, HaulAction::Lift { .. }))
            .unwrap();
        assert!((lift.duration_s - (walk + 13.59 + 0.24 * 60.0)).abs() < 1e-9);
        let set = ex
            .tasks
            .iter()
            .find(|t| matches!(t.action, HaulAction::SetDown { .. }))
            .unwrap();
        assert!((set.duration_s - (0.27 * 60.0 + 9.3 + walk)).abs() < 1e-9);
        // Too heavy to lift: no excavator plan.
        let heavy = felled_log(3, (0.0, 0.0), 0.0, 1.2, 40.0, 6_000.0, 2_850.0, 0.82, 0.52);
        assert!(heavy.green_kg() > labour.excavator_lift_kg().unwrap());
        let plans = haul_plans(
            &heavy,
            (0.0, 0.0),
            &body,
            &labour,
            &site(),
            &fleet(100.0, 474.0),
            100,
        )
        .unwrap();
        assert!(plans.iter().all(|p| p.method != HaulMethod::Excavator));
        // An empty ute leaves only the walk.
        let plans = haul_plans(
            &l,
            (0.0, 0.0),
            &body,
            &labour,
            &site(),
            &fleet(0.0, 0.0),
            100,
        )
        .unwrap();
        assert_eq!(quickest(plans).unwrap().method, HaulMethod::OnFoot);
    }

    #[test]
    fn persisted_zero_log_id_is_invalid_physical_state() {
        let mut source = log();
        assert!(source.has_valid_physical_state());
        source.id = 0;
        assert!(!source.has_valid_physical_state());
    }

    #[test]
    fn shared_tip_projection_matches_cross_cut_source_geometry() {
        let source = log();
        let tip = source.tip_m();
        let butt = source.butt_m();
        let pieces = source.cross_cut(2, 100);
        assert_eq!(pieces.len(), 2);
        assert!(source.has_valid_physical_state());
        assert!((pieces[0].butt_m().0 - butt.0).abs() < 1e-9);
        assert!((pieces[1].tip_m().0 - tip.0).abs() < 1e-9);
        assert!((pieces[1].tip_m().1 - tip.1).abs() < 1e-9);
    }

    #[test]
    fn terrain_route_detours_around_obstacle_and_routed_haul_reflects_detour() {
        let straight = terrain_route(|_| Some(10.0), (0.0, 0.0), (100.0, 0.0), 10.0, 0.5).unwrap();
        assert!((straight.distance_m - 100.0).abs() < 1e-6);
        assert_eq!(straight.ascent_m, 0.0);

        // Impassable pond in the middle forces a detour longer than 100 m.
        let detour = terrain_route(
            |(x, y)| {
                if (35.0..=65.0).contains(&x) && (-20.0..=20.0).contains(&y) {
                    None
                } else {
                    Some(10.0)
                }
            },
            (0.0, 0.0),
            (100.0, 0.0),
            10.0,
            0.5,
        )
        .unwrap();
        assert!(detour.distance_m > 105.0);

        // Blocked goal or non-finite inputs return None.
        assert!(terrain_route(|_| None, (0.0, 0.0), (100.0, 0.0), 10.0, 0.5).is_none());
        assert!(terrain_route(|_| Some(0.0), (f64::NAN, 0.0), (100.0, 0.0), 10.0, 0.5).is_none());

        let l = log();
        let body = body();
        let labour = LabourTable::load_default().unwrap();
        let flat = haul_plans(
            &l,
            (0.0, 0.0),
            &body,
            &labour,
            &site(),
            &fleet(100.0, 0.0),
            100,
        )
        .unwrap();
        let routed = haul_plans_routed(
            &l,
            (0.0, 0.0),
            &body,
            &labour,
            &site(),
            &fleet(100.0, 0.0),
            100,
            &|a, b| (distance_m(a, b) * 1.5, 5.0),
        )
        .unwrap();
        let flat_ute = flat.iter().find(|p| p.method == HaulMethod::Ute).unwrap();
        let routed_ute = routed.iter().find(|p| p.method == HaulMethod::Ute).unwrap();
        assert!(routed_ute.total_s() > flat_ute.total_s());
    }
}
