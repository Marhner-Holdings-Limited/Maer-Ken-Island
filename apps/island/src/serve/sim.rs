//! Phase 4 Task 6: the island running behind the dashboard.
//!
//! The simulation owns its state on one thread and nobody else touches it.
//! After each step it publishes an [`IslandProjection`] behind an
//! `RwLock`; the HTTP handlers only ever read that. So a slow request can
//! never hold up a step, a burst of requests cannot slow the world down,
//! and no page can catch the island half-stepped.
//!
//! Pacing is the other half. The simulated clock is not the real clock:
//! speed decides only how *often* a fixed step runs, never how large it is,
//! so an island run fast and an island run slowly pass through exactly the
//! same states. Wall-clock time never reaches simulation state — if it did,
//! a busy machine would quietly produce a different world, and the digest
//! the whole project is built on would stop meaning anything.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use mk_engine::regional::command_journal::CommandJournal;
use mk_engine::regional::commands::{Applied, CommandError, ControlCommand};
use mk_engine::regional::create_human::{CreateHumanError, CreatedIslander};
use mk_engine::regional::interventions::{IslandApplied, IslandDirective};
use mk_engine::regional::life::IslandLife;

use super::projection::{Digest, IslandProjection, Views};

/// Something the world is asked to do.
///
/// The engine's own command vocabulary, not a second one: a command the
/// dashboard applies is recorded in the island's replay log exactly as one
/// applied anywhere else, so a dashboard session can be replayed.
///
/// Writes never touch the island directly. They are queued here and applied
/// by the thread that owns it, between steps, so the world is only ever
/// changed from one place and a request can never land in the middle of a
/// step.
pub use mk_engine::regional::commands::IslandCommand;

/// What became of a command.
///
/// Defined in `mk_island_api` and re-exported, so the desktop client polling
/// `/api/world/commands/<id>` across a network matches on exactly the
/// variants this loop writes.
pub use mk_island_api::Outcome;

/// A queued command and the id it will be answered under.
struct Queued {
    id: u64,
    command: IslandCommand,
}

/// How fast simulated time should pass against real time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimSpeed {
    /// One simulated second per real second. A 36-hour local day takes 36
    /// real hours, which is the honest setting for watching people live.
    RealTime,
    /// `k` simulated seconds per real second.
    Times(u32),
    /// Flat out, for a machine that is catching up or a test that is not
    /// watching.
    AsFastAsPossible,
}

/// Simulated seconds per real second at which one of the island's own days,
/// 36 hours from sunrise to sunrise, passes in two real minutes.
pub const ISLAND_DAY_IN_TWO_MINUTES: u32 = 1_080;

impl Default for SimSpeed {
    /// One island day every two minutes (owner, 2026-12-29).
    fn default() -> Self {
        Self::Times(ISLAND_DAY_IN_TWO_MINUTES)
    }
}

impl SimSpeed {
    /// How long a step of `step_seconds` should take in real time, or
    /// `None` when it should not be waited for at all.
    fn budget(self, step_seconds: u64) -> Option<Duration> {
        match self {
            Self::AsFastAsPossible => None,
            Self::RealTime => Some(Duration::from_secs(step_seconds)),
            Self::Times(0) => Some(Duration::from_secs(step_seconds)),
            Self::Times(k) => Some(Duration::from_secs_f64(step_seconds as f64 / f64::from(k))),
        }
    }

    /// How it reads on the page.
    pub fn describe(self) -> String {
        match self {
            Self::RealTime => "real time".into(),
            Self::Times(ISLAND_DAY_IN_TWO_MINUTES) => {
                "one island day every two minutes (1080x real time)".into()
            }
            Self::Times(k) => format!("{k}x real time"),
            Self::AsFastAsPossible => "as fast as possible".into(),
        }
    }
}

impl std::str::FromStr for SimSpeed {
    type Err = String;

    /// `real`, `max`, or a multiplier like `60` or `1440x`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        match text {
            "real" | "realtime" | "real-time" | "1" | "1x" => Ok(Self::RealTime),
            "max" | "fast" | "unpaced" => Ok(Self::AsFastAsPossible),
            other => other
                .trim_end_matches('x')
                .parse::<u32>()
                .map(Self::Times)
                .map_err(|_| {
                    format!("{other:?} is not a speed: use `real`, `max`, or a multiplier like 60")
                }),
        }
    }
}

/// How the island is being run, as against what it is.
///
/// Nothing here reaches simulation state: pausing leaves exactly the state
/// it was paused in, and a speed decides only how often a fixed step runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pacing {
    pub speed: SimSpeed,
    pub paused: bool,
    /// Steps a `Step` request still owes. While it is non-zero the island
    /// advances even though it is paused, and holds again when it reaches
    /// zero — which is what "advance exactly n and stop" means on a loop
    /// that is otherwise standing still.
    pub steps_owed: u64,
}

/// How many command outcomes are remembered.
///
/// Long enough that a page polling every couple of seconds will always find
/// its own, short enough that a dashboard left running for a week does not
/// grow without bound.
const OUTCOMES_KEPT: usize = 256;

/// The dashboard's end of the simulation.
#[derive(Clone)]
pub struct SimHandle {
    projection: Arc<RwLock<IslandProjection>>,
    stop: Arc<AtomicBool>,
    /// How fast to run, and whether to run at all. Read by the loop each
    /// iteration rather than captured at startup, so an operator can change
    /// speed or pause without restarting the island — and neither changes
    /// the world, only how often a fixed step happens.
    pacing: Arc<Mutex<Pacing>>,
    commands: Sender<Queued>,
    outcomes: Arc<Mutex<BTreeMap<u64, Outcome>>>,
    // Scope transient HTTP receipts to this queue. Never part of replay state.
    pub(super) queue_id: u128,
    pub(super) scenario_digest: String,
    next_id: Arc<AtomicU64>,
    /// The island's terrain, copied once at startup.
    ///
    /// Terrain cannot change: the island refuses `SculptTerrain` and
    /// `SmoothTerrain`. So the grids are copied here once and a click on
    /// the map is answered from them, without the sim thread ever being
    /// asked.
    terrain: Arc<crate::serve::projection::Terrain>,
    /// The island's elevation map, rendered once as a PNG.
    ///
    /// Terrain does not move: the island refuses `SculptTerrain` and
    /// `SmoothTerrain`, so the picture taken at startup stays true for the
    /// life of the process. Rendering it once and handing out an `Arc`
    /// keeps it off the sim thread's path entirely.
    map_png: Arc<Vec<u8>>,
    /// The island's standing vegetation, and the estate patch's, as PNGs.
    ///
    /// Unlike the elevation render these go stale: biomass grows. They are
    /// redrawn on the stems' cadence, behind an `RwLock` the HTTP handlers
    /// only ever read, for the same reason everything else here is --
    /// nobody but the sim thread may touch the island.
    vegetation_png: Arc<RwLock<Arc<Vec<u8>>>>,
    patch_png: Arc<RwLock<Arc<Vec<u8>>>>,
    /// The standing biomass as numbers (`/api/cover.bin`), raw and
    /// gzipped, redrawn with the vegetation picture.
    cover_bin: Arc<RwLock<CoverBytes>>,
    /// The island's terrain as numbers, raw and gzipped.
    ///
    /// Built once beside `map_png`, and for the same reason: terrain
    /// cannot change, so this stays true for the life of the process. The
    /// picture is for a page; these are for a client that has to put the
    /// ground at a height and cannot read metres back out of a colour.
    elevation_bin: Arc<Vec<u8>>,
    elevation_gz: Arc<Vec<u8>>,
    /// The estate as geometry, copied once at startup.
    ///
    /// Beside the terrain and for the same reason: the buildings are
    /// placed at bootstrap and nothing in Phase 4 moves one, so a copy
    /// taken here stays true and the sim thread is never asked for it.
    estate_layout: Arc<mk_island_api::EstateLayout>,
    /// Whether a real bridge to the outside is attached, so a frontend
    /// can say that this island's humans may reach the internet.
    ///
    /// Read from the island itself at startup rather than from the
    /// environment, so it says what is true rather than what was asked
    /// for: `HttpComputerBridge::from_env` can decline, and a capability
    /// that reported the request would be wrong exactly when it mattered.
    has_computer_bridge: bool,
    /// Whether a snapshot directory was configured, so a frontend can
    /// offer the button or say why it is not there, rather than offering
    /// it and having the island refuse.
    can_snapshot: bool,
    /// Why the replay log last failed to write, if it did.
    ///
    /// The log is what makes a run reproducible, and the timeline the
    /// dashboard serves is read from the copy in memory — so when writing
    /// stops working the page goes on showing commands that are not on
    /// disk, and says nothing. This used to go to stderr alone, which in a
    /// server process is nowhere. A full disk is not hypothetical: it
    /// happened twice while this branch was being written.
    log_error: Arc<Mutex<Option<String>>>,
    /// The same for the last save of the running island.
    save_error: Arc<Mutex<Option<String>>>,
    /// The simulation thread, taken by [`SimHandle::stop_and_wait`] so a
    /// shutdown can wait for the step in hand and the last save.
    thread: Arc<Mutex<Option<std::thread::JoinHandle<()>>>>,
}

/// Where the island keeps itself between runs: `path` is rewritten every
/// `every` of real time and once more when the thread stops, so a restart
/// can carry on from it (`island serve --resume`).
#[derive(Debug, Clone)]
pub struct Persist {
    pub path: PathBuf,
    pub every: Duration,
}

impl SimHandle {
    /// The most recently published island.
    ///
    /// A poisoned lock is recovered from rather than propagated: the only
    /// writer is the sim thread, which publishes a freshly built projection
    /// and holds the lock across nothing that can fail, so the worst a
    /// panic elsewhere leaves behind is a projection one step old.
    pub fn projection(&self) -> IslandProjection {
        match self.projection.read() {
            Ok(current) => current.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Whether the island is still stepping (or paused): `false` once a
    /// step has failed and the thread has stopped.
    pub fn is_running(&self) -> bool {
        match self.projection.read() {
            Ok(current) => current.running,
            Err(poisoned) => poisoned.into_inner().running,
        }
    }

    /// Ask the thread to finish its current step and stop.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Stop, and wait for the thread to finish its step and, when the
    /// island persists, to write it. A process that exited without waiting
    /// would kill the thread mid-write.
    pub fn stop_and_wait(&self) {
        self.stop();
        let thread = match self.thread.lock() {
            Ok(mut slot) => slot.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        };
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }

    /// What is at one medium-grid cell, or `None` off the island.
    ///
    /// Answered from the terrain snapshot taken at startup, never from the
    /// island: the sim thread owns that and nothing else may touch it. A
    /// first attempt at this reached for a `life` field on the handle,
    /// which does not exist and should not -- that separation is the whole
    /// point of the projection.
    pub fn cell(&self, row: usize, col: usize) -> Option<crate::serve::projection::Cell> {
        crate::serve::projection::cell_of(&self.terrain, row, col)
    }

    /// The island's elevation map as a PNG, rendered once at startup.
    pub fn map_png(&self) -> Arc<Vec<u8>> {
        Arc::clone(&self.map_png)
    }

    /// The island's terrain as numbers: see
    /// [`crate::serve::projection::elevation_bin`] for the layout.
    /// `gzip` picks the gzipped copy, for a caller that said it would
    /// take one.
    pub fn elevation_bin(&self, gzip: bool) -> Arc<Vec<u8>> {
        if gzip {
            Arc::clone(&self.elevation_gz)
        } else {
            Arc::clone(&self.elevation_bin)
        }
    }

    /// The standing biomass as numbers, as of the last redraw: see
    /// [`crate::serve::projection::cover_bin`]. `gzip` as for
    /// [`Self::elevation_bin`].
    pub fn cover_bin(&self, gzip: bool) -> Arc<Vec<u8>> {
        let current = match self.cover_bin.read() {
            Ok(current) => current.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        if gzip {
            current.gz
        } else {
            current.raw
        }
    }

    /// Whether `ControlCommand::Snapshot` will write a file rather than
    /// being refused for want of somewhere to put it.
    pub fn can_snapshot(&self) -> bool {
        self.can_snapshot
    }

    /// Whether this island's humans have a way out to the internet.
    pub fn has_computer_bridge(&self) -> bool {
        self.has_computer_bridge
    }

    /// The estate as geometry: what stands where, in metres.
    pub fn estate_layout(&self) -> Arc<mk_island_api::EstateLayout> {
        Arc::clone(&self.estate_layout)
    }

    /// The island's terrain, for anything that has to ask the grids a
    /// question the projection does not answer.
    pub fn terrain(&self) -> &crate::serve::projection::Terrain {
        &self.terrain
    }

    /// The island's standing vegetation as a PNG, at one pixel per medium
    /// cell, as of the last redraw.
    pub fn vegetation_png(&self) -> Arc<Vec<u8>> {
        match self.vegetation_png.read() {
            Ok(it) => Arc::clone(&it),
            Err(poisoned) => Arc::clone(&poisoned.into_inner()),
        }
    }

    /// The estate's 4 km patch as a PNG, at one pixel per 5 m stand cell.
    pub fn patch_png(&self) -> Arc<Vec<u8>> {
        match self.patch_png.read() {
            Ok(it) => Arc::clone(&it),
            Err(poisoned) => Arc::clone(&poisoned.into_inner()),
        }
    }

    /// The individual stems standing inside a box of domain metres.
    ///
    /// Read off the published projection and the startup terrain, never
    /// off the island: the same rule as `cell`. The stems are behind an
    /// `Arc`, so this clones a pointer and then walks it, and the sim
    /// thread is free to publish a newer set underneath in the meantime --
    /// the caller just answers from the one it took.
    pub fn trees_in(
        &self,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        cap: usize,
    ) -> crate::serve::projection::Trees {
        let stems = match self.projection.read() {
            Ok(current) => Arc::clone(&current.trees),
            Err(poisoned) => Arc::clone(&poisoned.into_inner().trees),
        };
        crate::serve::projection::trees_in(&self.terrain, &stems, x0, y0, x1, y1, cap)
    }

    /// Why the replay log last failed to write, if it did. `None` means the
    /// last attempt succeeded, or that no log was asked for.
    pub fn replay_log_error(&self) -> Option<String> {
        match self.log_error.lock() {
            Ok(it) => it.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Why the last save of the running island failed, if it did.
    pub fn save_error(&self) -> Option<String> {
        match self.save_error.lock() {
            Ok(it) => it.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// How the island is being run right now.
    pub fn pacing(&self) -> Pacing {
        *self.locked_pacing()
    }

    /// Run at a different speed from the next step on.
    pub fn set_speed(&self, speed: SimSpeed) {
        self.locked_pacing().speed = speed;
    }

    /// Stop stepping, or start again. The world does not move while paused
    /// and is exactly as it was when it resumes.
    pub fn set_paused(&self, paused: bool) {
        let mut pacing = self.locked_pacing();
        pacing.paused = paused;
        // Resuming cancels a half-finished `Step`: somebody who asks the
        // island to run has asked for more than the three steps they had
        // left owing, and pausing cancels it because a pause is a stop.
        pacing.steps_owed = 0;
    }

    /// Advance exactly `ticks` more steps, then hold.
    pub fn step_for(&self, ticks: u64) {
        let mut pacing = self.locked_pacing();
        pacing.paused = true;
        pacing.steps_owed = ticks;
    }

    fn locked_pacing(&self) -> std::sync::MutexGuard<'_, Pacing> {
        match self.pacing.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Queue a command and give back the id it will be answered under.
    ///
    /// Returns as soon as it is queued — the island applies it before its
    /// next step. `None` means the simulation has stopped and nothing more
    /// will be applied, which the caller should say rather than leave
    /// somebody polling an id that will never resolve.
    pub fn send(&self, command: IslandCommand) -> Option<u64> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.remember(id, Outcome::Queued);
        self.commands.send(Queued { id, command }).ok()?;
        Some(id)
    }

    /// What became of a command, if it is still remembered.
    pub fn outcome(&self, id: u64) -> Option<Outcome> {
        self.locked_outcomes().get(&id).cloned()
    }

    fn remember(&self, id: u64, outcome: Outcome) {
        let mut outcomes = self.locked_outcomes();
        outcomes.insert(id, outcome);
        while outcomes.len() > OUTCOMES_KEPT {
            let Some(&oldest) = outcomes.keys().next() else {
                break;
            };
            outcomes.remove(&oldest);
        }
    }

    /// The only writers are this handle and the sim thread, and neither
    /// holds the lock across anything that can panic, so a poisoned lock is
    /// recovered from rather than propagated.
    fn locked_outcomes(&self) -> std::sync::MutexGuard<'_, BTreeMap<u64, Outcome>> {
        match self.outcomes.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// How far back the achieved-speed readout looks.
///
/// Measured over wall-clock time rather than a count of steps, and that is
/// not a detail. The steps are not all alike: one in every `DIGEST_EVERY`
/// also hashes the island, which costs two orders of magnitude more than
/// the others. A window of the last N *steps* usually falls between two of
/// those and reports a speed the island is not actually sustaining — the
/// first version of this reported 8,930x while the island was advancing at
/// 2,160x. A window of the last few seconds cannot miss them.
const SPEED_WINDOW: Duration = Duration::from_secs(5);

/// How often the canonical digest is recomputed, in steps, while there is
/// time to spare for it ([`DIGEST_REST`]).
///
/// Sixty steps is one simulated hour at the default cadence. A digest hashes
/// a dozen 1,152,000-cell grids and every human's canonical JSON, which takes
/// as long as dozens of steps, so hashing every step would mostly be hashing.
/// It is a read of existing state: how often it is taken cannot change the
/// island.
const DIGEST_EVERY: u64 = 60;

/// After a digest, this many times as long as it took is left to the
/// simulation before the next one.
///
/// Flat out, a simulated hour passes in less than a second and hashing every
/// one took nearly half of the island's time, for a number nobody can read
/// that fast. This keeps it under a tenth at any speed. The page always says
/// which tick its digest is from.
const DIGEST_REST: u32 = 10;

/// Steps between refreshes of the published views -- the people, the
/// economy and the conversation feed.
///
/// One simulated hour, the same as the digest's default, but for a quite
/// different reason: these are cheap, and the number is about how stale a
/// dashboard may be rather than about what the loop can afford. They used
/// to be refreshed inside the digest's cadence check, which coupled "how
/// fresh is the page" to "how expensive is a hash" and meant that turning
/// the digest down turned the page stale.
const VIEWS_EVERY: u64 = 60;

/// Steps between refreshes of the published stems.
///
/// Its own cadence, and a far slower one, because this copy is nothing
/// like the others: the patch holds about 200,000 `TreeInstance`s at 56
/// bytes apiece, so republishing them is an eleven-megabyte memcpy, where
/// the whole conversation feed is forty short strings. `tests/tree_cost.rs`
/// measures what it actually costs against a step.
///
/// A simulated day is the right staleness for what it shows. Trees are the
/// slowest thing on the island -- a stem puts on millimetres in a year --
/// so a map of them an hour or a day old is the same map. Nothing a person
/// does through the dashboard plants or fells one: the commands that exist
/// place structures and people, and those ride the fast views.
const TREES_EVERY: u64 = 1_440;

/// Start an island running on its own thread.
///
/// Returns as soon as the thread is spawned, with a projection already
/// published for the island's starting state, so a page loaded immediately
/// shows the world at tick 0 rather than an empty one.
pub fn spawn(life: IslandLife, speed: SimSpeed) -> SimHandle {
    spawn_logging(life, speed, None)
}

/// Start an island running, writing its replay log to `log` as commands
/// land.
///
/// Added to on each command rather than written at the end: a log that only existed
/// in memory would be lost by the thing a log is for, which is a run that
/// stopped unexpectedly.
pub fn spawn_logging(life: IslandLife, speed: SimSpeed, log: Option<PathBuf>) -> SimHandle {
    spawn_with(life, speed, log, None)
}

/// As [`spawn_logging`], and `snapshots` is the directory
/// `ControlCommand::Snapshot` writes into.
pub fn spawn_with(
    life: IslandLife,
    speed: SimSpeed,
    log: Option<PathBuf>,
    snapshots: Option<PathBuf>,
) -> SimHandle {
    spawn_persisting(life, speed, log, snapshots, None)
}

/// As [`spawn_with`], and the island saves itself as `persist` says.
pub fn spawn_persisting(
    life: IslandLife,
    speed: SimSpeed,
    log: Option<PathBuf>,
    snapshots: Option<PathBuf>,
    persist: Option<Persist>,
) -> SimHandle {
    let step_seconds = life.scenario.cadences.human_seconds;
    // The starting island is hashed once — and only once: hashing costs
    // about 800 ms against a 4.3 ms step on the real island
    // (`benchmarks/phase4_cost.md`), so the thread is handed this one
    // rather than computing its own. This comment said "930 ms against a
    // 1.4 ms step" until a reviewer caught it: both figures were ones I had
    // already corrected elsewhere in this branch and missed here.
    // Drawn once, here, while this thread still owns the island and before
    // the sim thread takes it. `island_preview` already paints this exact
    // picture for the headless galleries.
    let map_png =
        Arc::new(island_preview::elevation_image(&life.domain, &life.physical.geophysics).png());
    let terrain = Arc::new(crate::serve::projection::Terrain::of(&life));
    // The same grids as numbers, for a client that builds a mesh. Both
    // forms are kept so a caller asking for `identity` is not handed gzip
    // it did not ask for.
    let estate_layout = Arc::new(IslandProjection::estate_layout(&life));
    let elevation_bin = Arc::new(crate::serve::projection::elevation_bin(&terrain));
    let elevation_gz = Arc::new(crate::serve::projection::gzipped(&elevation_bin));
    // The vegetation layers, likewise drawn here and then redrawn by the
    // thread on the stems' cadence. Unlike the elevation they move:
    // biomass grows, and a page that drew the island's vegetation once at
    // bootstrap would be showing last year's forest for ever.
    let vegetation_png = Arc::new(RwLock::new(Arc::new(
        island_preview::biomass_image(&life.domain, &life.ecology, &life.physical.geophysics).png(),
    )));
    let patch_png = Arc::new(RwLock::new(Arc::new(
        island_preview::stand_image(&life.vegetation).png(),
    )));
    let cover_bin = Arc::new(RwLock::new(CoverBytes::of(&life)));
    let first = IslandProjection::digest_now(&life);
    let views = Views::of(&life);
    let projection = Arc::new(RwLock::new(IslandProjection::of(
        &life,
        &speed.describe(),
        None,
        first.clone(),
        views.clone(),
    )));
    let (commands, inbox) = channel();
    let handle = SimHandle {
        projection: Arc::clone(&projection),
        stop: Arc::new(AtomicBool::new(false)),
        pacing: Arc::new(Mutex::new(Pacing {
            speed,
            paused: false,
            steps_owed: 0,
        })),
        commands,
        outcomes: Arc::new(Mutex::new(BTreeMap::new())),
        queue_id: rand::random(),
        scenario_digest: life.scenario_digest_hex(),
        next_id: Arc::new(AtomicU64::new(1)),
        log_error: Arc::new(Mutex::new(None)),
        save_error: Arc::new(Mutex::new(None)),
        thread: Arc::new(Mutex::new(None)),
        map_png,
        terrain,
        elevation_bin,
        elevation_gz,
        estate_layout,
        can_snapshot: snapshots.is_some(),
        has_computer_bridge: life.has_computer_bridge(),
        vegetation_png,
        patch_png,
        cover_bin,
    };
    let stop = Arc::clone(&handle.stop);
    let outcomes = Arc::clone(&handle.outcomes);
    let pacing = Arc::clone(&handle.pacing);
    let log_error = Arc::clone(&handle.log_error);
    let save_error = Arc::clone(&handle.save_error);
    let vegetation_png = Arc::clone(&handle.vegetation_png);
    let patch_png = Arc::clone(&handle.patch_png);
    let cover_bin = Arc::clone(&handle.cover_bin);

    let thread = std::thread::Builder::new()
        .name("island-sim".into())
        .spawn(move || {
            run(Loop {
                life,
                pacing,
                step_seconds,
                projection,
                stop,
                digest: first,
                last_digest: None,
                views,
                inbox,
                outcomes,
                log: log.map(CommandJournal::new),
                log_error,
                save_error,
                snapshots,
                vegetation_png,
                patch_png,
                cover_bin,
                persist,
                last_saved: Instant::now(),
            })
        })
        .expect("the simulation thread starts");
    if let Ok(mut slot) = handle.thread.lock() {
        *slot = Some(thread);
    }

    handle
}

/// `/api/cover.bin`'s two forms, swapped together so a reader never gets
/// the raw bytes of one redraw and the gzip of another.
#[derive(Clone)]
struct CoverBytes {
    raw: Arc<Vec<u8>>,
    gz: Arc<Vec<u8>>,
}

impl CoverBytes {
    fn of(life: &IslandLife) -> Self {
        let raw = crate::serve::projection::cover_bin(life);
        let gz = crate::serve::projection::gzipped(&raw);
        Self {
            raw: Arc::new(raw),
            gz: Arc::new(gz),
        }
    }
}

/// Everything the thread owns.
struct Loop {
    life: IslandLife,
    pacing: Arc<Mutex<Pacing>>,
    step_seconds: u64,
    projection: Arc<RwLock<IslandProjection>>,
    stop: Arc<AtomicBool>,
    digest: Digest,
    /// When the loop last hashed the island, and how long that took.
    last_digest: Option<(Instant, Duration)>,
    views: Views,
    inbox: Receiver<Queued>,
    outcomes: Arc<Mutex<BTreeMap<u64, Outcome>>>,
    log: Option<CommandJournal>,
    /// Shared with the handle, so a failed write reaches the dashboard
    /// rather than only stderr.
    log_error: Arc<Mutex<Option<String>>>,
    save_error: Arc<Mutex<Option<String>>>,
    /// Shared with the handle, and redrawn on the stems' cadence.
    vegetation_png: Arc<RwLock<Arc<Vec<u8>>>>,
    patch_png: Arc<RwLock<Arc<Vec<u8>>>>,
    cover_bin: Arc<RwLock<CoverBytes>>,
    /// Where `ControlCommand::Snapshot` writes. Without one the command is
    /// *refused*, because the alternative is what this used to do: record
    /// "wrote a snapshot" in the timeline and write nothing.
    snapshots: Option<PathBuf>,
    persist: Option<Persist>,
    last_saved: Instant,
}

/// Save for [`Persist`], saying on the console and in `/api/health` what
/// happened: an island that silently stopped saving is one that loses years
/// on its next restart. The save replaces the previous one whole or not at
/// all.
fn persist_now(life: &mut IslandLife, persist: &Persist, save_error: &Mutex<Option<String>>) {
    let started = Instant::now();
    let failure = match mk_engine::io::island_snapshot::save_island_snapshot(life, &persist.path) {
        Ok(()) => {
            println!(
                "Saved the island at tick {} to {} ({:.1} s).",
                life.tick,
                persist.path.display(),
                started.elapsed().as_secs_f64()
            );
            None
        }
        Err(e) => {
            let said = format!(
                "the island could not be saved to {}: {e}",
                persist.path.display()
            );
            eprintln!("{said}");
            Some(said)
        }
    };
    match save_error.lock() {
        Ok(mut slot) => *slot = failure,
        Err(poisoned) => *poisoned.into_inner() = failure,
    }
}

/// The loop itself: apply what was asked, step, publish, wait if there is
/// time to spare.
fn run(mut it: Loop) {
    // (when, simulated time then), oldest first. Speed is the simulated
    // time between the ends of the window over the real time between them.
    let mut recent: std::collections::VecDeque<(Instant, u64)> = std::collections::VecDeque::new();
    // Set when a step fails. The island is then not saved on the way out:
    // the last good save is worth more than a copy of a broken one.
    let mut failed = false;

    while !it.stop.load(Ordering::Relaxed) {
        if let Some(persist) = &it.persist {
            if it.last_saved.elapsed() >= persist.every {
                persist_now(&mut it.life, persist, &it.save_error);
                it.last_saved = Instant::now();
            }
        }

        // Timed around the whole iteration, not just the step. Publishing
        // and applying commands are real work the island has to do before
        // it can step again, and a readout that left them out would have
        // claimed the island was keeping up while it ran much slower.
        let started = Instant::now();

        // Commands first, and *before* the pause gate. A creation applies
        // at the tick it was queued for, before the step that then moves
        // that person along with everybody else — and applying a command
        // does not advance the clock, so a paused island can still be
        // asked things.
        //
        // The gate used to come first. That meant a paused island drained
        // nothing: a `Resume` queued as an intervention sat in the inbox
        // behind the pause it was meant to lift, and so did any creation
        // made while paused. Running it is what showed it — the island
        // paused on request and then would not come back.
        let mut created_somebody = false;
        let mut applied_anything = false;
        // Held back until the projection shows what they did: see where
        // they are recorded, below.
        let mut resolved = Vec::new();
        while let Ok(Queued { id, command }) = it.inbox.try_recv() {
            let outcome = apply(&mut it.life, &it.pacing, it.snapshots.as_ref(), command);
            created_somebody |= matches!(outcome, Outcome::Created { .. });
            applied_anything |= !matches!(outcome, Outcome::Refused { .. });
            resolved.push((id, outcome));
        }
        // Read after the drain, not before: an operator may have changed
        // the speed or paused since the last iteration, and one of the
        // commands just applied may itself have been a pause, a resume or
        // a step. This iteration should honour that rather than a reading
        // taken before it landed.
        let pacing = *match it.pacing.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let stepping = !pacing.paused || pacing.steps_owed > 0;
        if applied_anything {
            if let Some(journal) = &mut it.log {
                // A failure here loses the record, not the world: carry on,
                // as the folders do — but say so somewhere a person will
                // look. The island keeps running and the timeline keeps
                // serving from memory, so without this the page shows
                // commands that are not on disk and gives no sign.
                let outcome = match journal.write(it.life.replay_log()) {
                    Ok(()) => None,
                    Err(e) => {
                        let said = format!(
                            "the replay log could not be written to {}: {e}",
                            journal.path().display()
                        );
                        eprintln!("{said}");
                        Some(said)
                    }
                };
                match it.log_error.lock() {
                    Ok(mut slot) => *slot = outcome,
                    Err(poisoned) => *poisoned.into_inner() = outcome,
                }
            }
        }
        if created_somebody {
            // Somebody who has just been created should be readable now,
            // not at the next hourly refresh. Waiting would mean creating a
            // person and then being told they do not exist.
            it.views.records = IslandProjection::records_now(&it.life);
            it.views.records_at_tick = it.life.tick;
        }
        if applied_anything {
            // The same argument for the other two: a structure somebody
            // just built, and the record of what they just did, are the
            // things they are about to go and look at.
            it.views.economy = IslandProjection::economy_now(&it.life);
            it.views.economy_at_tick = it.life.tick;
            it.views.land = IslandProjection::land_now(&it.life);
            it.views.timeline = IslandProjection::timeline_now(&it.life);
            it.views.timeline_total = it.life.replay_log().entries().len();
            // The cached digest describes the island before these
            // commands, at the same tick, so it is no longer the island's
            // now. Said rather than recomputed: a full state digest is
            // too slow to take on every command, and the next refresh
            // (every `DIGEST_EVERY` ticks) makes it current again.
            it.digest.current = false;

            // Published now, whether or not the island steps this
            // iteration, and before any command is marked resolved. A
            // client that waits for its command to say `created` and then
            // asks for the person must find them: recording the outcome
            // first left a window -- the whole of the next step on the
            // full island -- in which the command said the person existed
            // and the projection said nobody had that id. CI caught it
            // (`a_new_person_can_be_read_the_moment_they_exist`, 404 on
            // "ata"). A paused island needs this for the same reason: the
            // clock did not move, but the world did.
            publish(
                &it.projection,
                &it.life,
                &pacing.speed,
                None,
                it.digest.clone(),
                it.views.clone(),
            );
        }
        for (id, outcome) in resolved {
            record(&it.outcomes, id, outcome);
        }

        if !stepping {
            // Nothing moves, and the clock is left exactly where it was,
            // which is the truth: the island is where it was paused. The
            // speed window is cleared so that resuming does not report a
            // speed measured across the pause.
            recent.clear();
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }

        if let Err(e) = it.life.advance(it.step_seconds) {
            // The island cannot continue — an audit that did not close, a
            // step that failed. Publishing a stale projection forever would
            // be a lie, so the thread stops, says why on the console the
            // operator is already watching, and marks the projection as no
            // longer running so the page says so too.
            eprintln!("the island stopped at t={} s: {e}", it.life.sim_time_s);
            if let Ok(mut slot) = it.projection.write() {
                slot.running = false;
            }
            failed = true;
            break;
        }

        if pacing.steps_owed > 0 {
            // One of the steps this iteration owed has been taken. When
            // the last is paid the island is simply paused, which is what
            // `Step` asks for: advance exactly n, then hold.
            let mut owed = match it.pacing.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            owed.steps_owed = owed.steps_owed.saturating_sub(1);
        }

        // The views and the digest are on separate cadences, and that is
        // not tidiness: they were one block until turning the digest off
        // in the tests silently turned the conversation feed off with it,
        // because the feed had been refreshed inside the digest's `if`.
        // They share no cost and no purpose. Reading a handful of totals
        // and copying at most forty short conversations is cheap; hashing
        // two 1,152,000-cell grids is 186 steps' worth of work.
        if it.life.tick.is_multiple_of(VIEWS_EVERY) {
            it.views.records = IslandProjection::records_now(&it.life);
            it.views.records_at_tick = it.life.tick;
            it.views.economy = IslandProjection::economy_now(&it.life);
            it.views.economy_at_tick = it.life.tick;
            it.views.land = IslandProjection::land_now(&it.life);
            // Conversations ride the same cadence as the records of the
            // people having them, which is a coherent rule and, more to
            // the point, the only one that works.
            //
            // Refreshing them every step was tried first, on the argument
            // that they are the liveliest thing the page shows and no
            // command causes them. That argument was right and the change
            // was still wrong. A step is not a fixed amount of work: the
            // island runs at `AsFastAsPossible` here and in every test,
            // where a step on a small island is microseconds, while this
            // copy costs about the same 17 us whatever the island holds,
            // because it is sized by the conversations and not by the
            // world. Per step, across the test suite's concurrent sim
            // threads, that was enough allocator churn to starve the HTTP
            // runtime: `a_new_person_can_be_read_the_moment_they_exist`
            // missed its sixty-second deadline, reproducibly, and passed
            // again the moment this came off the per-step path.
            //
            // The 0.98% of a step measured by `tests/conversation_cost.rs`
            // is real and was the wrong thing to reason from: it is a
            // share of a *full* island's 1.7 ms step, not of the fast ones
            // that actually set the loop's pace.
            it.views.conversations = IslandProjection::conversations_now(&it.life);
        }

        if it.life.tick.is_multiple_of(TREES_EVERY) {
            it.views.trees = IslandProjection::trees_now(&it.life);
            // The vegetation layers, on the same cadence and for the same
            // reason: they are the only things on the map that change and
            // are expensive to draw. The lock is held for the swap alone,
            // never across the render, so a request can never wait on a
            // million-cell repaint.
            let island = Arc::new(
                island_preview::biomass_image(
                    &it.life.domain,
                    &it.life.ecology,
                    &it.life.physical.geophysics,
                )
                .png(),
            );
            let patch = Arc::new(island_preview::stand_image(&it.life.vegetation).png());
            match it.vegetation_png.write() {
                Ok(mut slot) => *slot = island,
                Err(poisoned) => *poisoned.into_inner() = island,
            }
            match it.patch_png.write() {
                Ok(mut slot) => *slot = patch,
                Err(poisoned) => *poisoned.into_inner() = patch,
            }
            let cover = CoverBytes::of(&it.life);
            match it.cover_bin.write() {
                Ok(mut slot) => *slot = cover,
                Err(poisoned) => *poisoned.into_inner() = cover,
            }
        }

        if it.life.tick.is_multiple_of(DIGEST_EVERY)
            && it
                .last_digest
                .is_none_or(|(at, took)| at.elapsed() >= took * DIGEST_REST)
        {
            let started = Instant::now();
            it.digest = IslandProjection::digest_now(&it.life);
            it.last_digest = Some((Instant::now(), started.elapsed()));
        }

        let now = Instant::now();
        recent.push_back((now, it.life.sim_time_s));
        while recent
            .front()
            .is_some_and(|(at, _)| now.duration_since(*at) > SPEED_WINDOW)
            && recent.len() > 2
        {
            recent.pop_front();
        }
        publish(
            &it.projection,
            &it.life,
            &pacing.speed,
            achieved_speed(&recent),
            it.digest.clone(),
            it.views.clone(),
        );

        let took = started.elapsed();

        // Only ever sleep off time that is left over. A step that overran
        // its budget is not slept on at all, so the island catches up where
        // it can rather than falling further behind.
        if let Some(budget) = pacing.speed.budget(it.step_seconds) {
            if let Some(spare) = budget.checked_sub(took) {
                // Woken often enough that a stop is acted on promptly even
                // at real time, where a budget is a whole minute.
                let deadline = Instant::now() + spare;
                while Instant::now() < deadline && !it.stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(50).min(deadline - Instant::now()));
                }
            }
        }
    }

    if let (Some(persist), false) = (&it.persist, failed) {
        persist_now(&mut it.life, persist, &it.save_error);
    }
}

/// Do what was asked of the world, on the thread that owns it.
///
/// Through `apply_command`, so the island records it: a person created from
/// the dashboard is in the replay log beside one created from the command
/// line, and a dashboard session replays like any other run.
/// `pacing` is here because an intervention can be a run-loop control.
/// Upstream's executor hands `Pause` back as a directive for the host to
/// carry out, and this is the host: a directive that were only reported
/// and not acted on would be a dashboard that accepted a pause and kept
/// running.
fn apply(
    life: &mut IslandLife,
    pacing: &Mutex<Pacing>,
    snapshots: Option<&PathBuf>,
    command: IslandCommand,
) -> Outcome {
    // `Snapshot` is the one control that does touch the world's surroundings,
    // so it is carried out here rather than left to `apply_command`, which
    // records every control as having moved nothing. Before this it *was*
    // left there: the timeline said "wrote a snapshot" and no snapshot was
    // written, which is worse than the command not existing.
    if let IslandCommand::Control(ControlCommand::Snapshot) = &command {
        let Some(dir) = snapshots else {
            return Outcome::Refused {
                problems: vec![
                    "This dashboard has nowhere to write a snapshot. Start the server with \
                     --snapshot-dir <dir>."
                        .to_string(),
                ],
            };
        };
        let path = dir.join(format!("island-{:08}.mks", life.tick));
        if let Err(e) = std::fs::create_dir_all(dir) {
            return Outcome::Refused {
                problems: vec![format!("{} could not be made: {e}", dir.display())],
            };
        }
        // Timed, because it is slow enough to matter: measured at 27 s for
        // the full island (`benchmarks/phase4_cost.md`), during which this
        // thread is not stepping. The duration goes back to whoever asked,
        // so a stopped clock has an explanation.
        let started = Instant::now();
        let saved = mk_engine::io::island_snapshot::save_island_snapshot(life, &path);
        let took = started.elapsed();
        return match saved {
            Err(e) => Outcome::Refused {
                problems: vec![format!("the snapshot was not written: {e}")],
            },
            Ok(()) => {
                let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                // Recorded only now that it happened. The result is not
                // checked because a `Control` command cannot fail —
                // `apply_command`'s arm for it records and returns
                // `Ok(Applied::Noted)` with no fallible step in between —
                // and `.expect()` here would put a panic on the thread that
                // owns the island for something that cannot occur. If that
                // ever stops being true, this match stops compiling.
                match life.apply_command(command) {
                    Ok(Applied::Noted) => {}
                    // Named rather than swallowed, on a reviewer's
                    // suggestion: `Ok(_)` would have made a future
                    // `apply_command` that started answering something
                    // else here look exactly like the one that works.
                    Ok(other) => {
                        eprintln!("the snapshot was recorded, unexpectedly, as {other:?}")
                    }
                    Err(e) => eprintln!("the snapshot was written but not recorded: {e}"),
                }
                Outcome::Saved {
                    path: path.display().to_string(),
                    bytes,
                    took_ms: took.as_millis() as u64,
                    tick: life.tick,
                }
            }
        };
    }
    match life.apply_command(command) {
        Ok(Applied::Created(CreatedIslander {
            agent_id,
            space,
            cell,
            storage_error,
            ..
        })) => Outcome::Created {
            agent_id,
            space,
            cell,
            tick: life.tick,
            storage_error,
        },
        Ok(Applied::Intervened(IslandApplied::Mutated { summary, touched })) => {
            Outcome::Intervened {
                summary,
                touched,
                tick: life.tick,
            }
        }
        Ok(Applied::Intervened(IslandApplied::Control { directive })) => {
            let summary = match directive {
                IslandDirective::Pause => {
                    let mut pacing = pacing.lock().unwrap_or_else(|e| e.into_inner());
                    pacing.paused = true;
                    pacing.steps_owed = 0;
                    "paused".to_string()
                }
                IslandDirective::Resume => {
                    let mut pacing = pacing.lock().unwrap_or_else(|e| e.into_inner());
                    pacing.paused = false;
                    pacing.steps_owed = 0;
                    "resumed".to_string()
                }
                // Upstream's `Step` advances exactly `ticks` and then
                // pauses, and so does this: the loop pays the budget down
                // one step per iteration and holds when it reaches zero.
                IslandDirective::Step { ticks } => {
                    let mut pacing = pacing.lock().unwrap_or_else(|e| e.into_inner());
                    pacing.paused = true;
                    pacing.steps_owed = ticks;
                    format!("stepping {ticks} and then holding")
                }
            };
            Outcome::Intervened {
                summary,
                touched: 0,
                tick: life.tick,
            }
        }
        Ok(Applied::Noted) => Outcome::Noted,
        Ok(Applied::ExternalAdmitted(admitted)) => Outcome::Created {
            agent_id: admitted.created.agent_id,
            space: admitted.created.space,
            cell: admitted.created.cell,
            tick: life.tick,
            storage_error: admitted.created.storage_error,
        },
        Ok(Applied::ParentingConsentUpdated(outcome)) => Outcome::Intervened {
            summary: format!(
                "parenting consent={} for '{}'",
                outcome.consenting, outcome.inhabitant_id
            ),
            touched: 1,
            tick: life.tick,
        },
        Ok(Applied::ExternalLifecycleUpdated(outcome)) => Outcome::Intervened {
            summary: format!(
                "external account '{}' -> {:?}",
                outcome.account_id, outcome.state
            ),
            touched: 1,
            tick: life.tick,
        },
        Ok(Applied::ExternalIntentionQueued(outcome)) => Outcome::Intervened {
            summary: format!(
                "queued {:?} for '{}' ({})",
                outcome.intent, outcome.account_id, outcome.inhabitant_id
            ),
            touched: 1,
            tick: life.tick,
        },
        Ok(Applied::CoastalFisheryEnabled) => Outcome::Intervened {
            summary: "enabled coastal fishery".to_string(),
            touched: 1,
            tick: life.tick,
        },
        Ok(Applied::TimedActionStarted(started)) => Outcome::Intervened {
            summary: format!(
                "started {} ({:?}) for '{}' ({:.0}s)",
                started.kind_label, started.provider, started.inhabitant_id, started.duration_s
            ),
            touched: 1,
            tick: life.tick,
        },
        Ok(Applied::SocietyApplied(outcome)) => Outcome::Intervened {
            summary: format!(
                "{} for '{}': {}",
                outcome.action_label, outcome.inhabitant_id, outcome.detail
            ),
            touched: 1,
            tick: life.tick,
        },
        Ok(Applied::GatewayReconciled(report)) => Outcome::Intervened {
            summary: format!(
                "reconciled '{}' ({} citizens, {} jobs, {} parcels, {}c)",
                report.reconciliation_id,
                report.citizens_imported,
                report.jobs_imported,
                report.parcels_imported,
                report.total_cents_imported
            ),
            touched: report.citizens_imported,
            tick: life.tick,
        },
        Ok(Applied::PaydayCalled { businesses }) => Outcome::Intervened {
            summary: format!("payday: pay is waiting to be processed at {businesses} businesses"),
            touched: businesses,
            tick: life.tick,
        },
        Ok(Applied::AdministratorHired { enterprise, person }) => Outcome::Intervened {
            summary: format!("{enterprise} hired {person} as an administrator"),
            touched: 1,
            tick: life.tick,
        },
        Ok(Applied::EnterpriseFunded { enterprise, cents }) => Outcome::Intervened {
            summary: format!("founders put {cents} cents into {enterprise}"),
            touched: 1,
            tick: life.tick,
        },
        Ok(Applied::SocialLifecycleUpdated(outcome)) => Outcome::Intervened {
            summary: format!(
                "social lifecycle {:?} ({:?}) for '{}' and '{}'",
                outcome.consent, outcome.pairing_kind, outcome.pair.0, outcome.pair.1
            ),
            touched: 2,
            tick: life.tick,
        },
        Ok(Applied::DeceasedEstateSettled(outcome)) => Outcome::Intervened {
            summary: format!(
                "settled estate of '{}' ({} heirs, {}c, common={})",
                outcome.deceased_id,
                outcome.heirs.len(),
                outcome.transferred_cents,
                outcome.reverted_to_common_estate
            ),
            touched: 1 + outcome.heirs.len(),
            tick: life.tick,
        },
        Err(CommandError::Create(CreateHumanError::Invalid(problems))) => {
            Outcome::Refused { problems }
        }
        Err(e) => Outcome::Refused {
            problems: vec![e.to_string()],
        },
    }
}

fn record(outcomes: &Mutex<BTreeMap<u64, Outcome>>, id: u64, outcome: Outcome) {
    let mut outcomes = match outcomes.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    outcomes.insert(id, outcome);
    while outcomes.len() > OUTCOMES_KEPT {
        let Some(&oldest) = outcomes.keys().next() else {
            break;
        };
        outcomes.remove(&oldest);
    }
}

/// Simulated seconds per real second across the window.
///
/// This is what somebody watching experiences: how fast the island's clock
/// moves against theirs. It counts everything the loop does — stepping,
/// publishing, hashing, and any waiting the pacing imposed — because all of
/// it is time in which the island did not advance further.
fn achieved_speed(recent: &std::collections::VecDeque<(Instant, u64)>) -> Option<f64> {
    let (first_at, first_sim) = *recent.front()?;
    let (last_at, last_sim) = *recent.back()?;
    let real = last_at.duration_since(first_at).as_secs_f64();
    if real <= 0.0 {
        return None;
    }
    Some(last_sim.saturating_sub(first_sim) as f64 / real)
}

#[allow(clippy::too_many_arguments)]
fn publish(
    projection: &RwLock<IslandProjection>,
    life: &IslandLife,
    speed: &SimSpeed,
    achieved: Option<f64>,
    digest: Digest,
    views: Views,
) {
    let next = IslandProjection::of(life, &speed.describe(), achieved, digest, views);
    match projection.write() {
        Ok(mut slot) => *slot = next,
        Err(poisoned) => *poisoned.into_inner() = next,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo(path: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    }

    /// The default island with a small patch: nothing here depends on the
    /// stems, and 200,000 of them make every bootstrap slow.
    pub(super) fn island() -> IslandLife {
        let mut scenario =
            mk_island::IslandScenario::load(&repo("fixtures/island/default_scenario.json"))
                .unwrap();
        scenario.estate_patch.tree_cap = 50;
        let canon = std::sync::Arc::new(
            mk_core::canon::CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap(),
        );
        IslandLife::bootstrap(scenario, canon).expect("the island bootstraps")
    }

    /// Wait for the thread to publish a projection at or past `tick`.
    ///
    /// Bounded, because a test that hangs tells nobody anything.
    fn wait_for_tick(handle: &SimHandle, tick: u64) -> IslandProjection {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let current = handle.projection();
            if current.clock.tick >= tick || !current.running {
                return current;
            }
            assert!(
                Instant::now() < deadline,
                "the island never reached tick {tick} (stopped at {})",
                current.clock.tick
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The digest a plain `advance` reaches after `ticks` steps.
    fn direct_digest(ticks: u64) -> String {
        let mut life = island();
        let step = life.scenario.cadences.human_seconds;
        life.advance(ticks * step).unwrap();
        life.state_digest()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// A monitor is told when the island has stopped: health answers 503
    /// once a step has failed, while the server itself still answers.
    #[test]
    fn health_says_when_the_island_has_stopped() {
        use crate::serve::server::health_reply;
        let dir = tempfile::tempdir().unwrap();
        let (population, _) =
            crate::population::IslandHumanPopulation::open(dir.path(), [3u8; 32]).unwrap();
        let handle = spawn(island(), SimSpeed::Times(1));
        let (status, body) = health_reply(&population, Some(&handle));
        assert_eq!(status, warp::http::StatusCode::OK);
        assert_eq!(body["island"], "running");
        // What the loop does when `advance` fails.
        handle.projection.write().unwrap().running = false;
        let (status, body) = health_reply(&population, Some(&handle));
        assert_eq!(status, warp::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["status"], "island stopped");
        handle.stop_and_wait();
        let (status, _) = health_reply(&population, None);
        assert_eq!(
            status,
            warp::http::StatusCode::OK,
            "no island, nothing to fail"
        );
    }

    /// Stopping a persisting island saves it, completely, and what was
    /// saved is the island a plain run reaches at that tick: a restart
    /// with `--resume` carries on from exactly where it stopped.
    #[test]
    fn a_stopped_island_is_saved_and_carries_on_from_where_it_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("latest.mks");
        let handle = spawn_persisting(
            island(),
            SimSpeed::AsFastAsPossible,
            None,
            None,
            Some(Persist {
                path: path.clone(),
                // Never due while the test runs: the save checked here is
                // the one made on stopping.
                every: Duration::from_secs(3_600),
            }),
        );
        wait_for_tick(&handle, 3);
        handle.stop_and_wait();
        assert!(path.is_file(), "stopping did not save the island");
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "a partial save was left behind"
        );
        let resumed =
            crate::run::resume_world(&repo("fixtures/island/default_scenario.json"), &path)
                .expect("the saved island loads");
        assert!(resumed.tick >= 3, "saved at tick {}", resumed.tick);
        let digest: String = resumed
            .state_digest()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            digest,
            direct_digest(resumed.tick),
            "the saved island is not the one a plain run reaches at tick {}",
            resumed.tick
        );
    }

    fn payment() -> IslandCommand {
        use mk_engine::regional::society::{NativeSocietyCommand, SocietyAction};
        IslandCommand::NativeSocietyAction(NativeSocietyCommand {
            inhabitant_id: "Gem-D".to_string(),
            action: SocietyAction::TransferMoney {
                to_inhabitant_id: "Gem-K".to_string(),
                cents: 100,
                memo: "wages".to_string(),
            },
        })
    }

    /// What a killed server leaves behind is an old save and a newer log.
    /// Starting again must bring back the commands between them, and the
    /// next command must add to that log rather than replace it.
    #[test]
    fn a_killed_island_comes_back_with_the_commands_it_had_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let save = dir.path().join("latest.mks");
        let log = dir.path().join("commands.jsonl");
        let scenario = repo("fixtures/island/default_scenario.json");
        let done = |handle: &SimHandle| {
            let id = handle.send(payment()).unwrap();
            let deadline = Instant::now() + Duration::from_secs(120);
            while matches!(handle.outcome(id), Some(Outcome::Queued)) {
                assert!(Instant::now() < deadline, "the command was never applied");
                std::thread::sleep(Duration::from_millis(20));
            }
            let outcome = handle.outcome(id);
            assert!(
                matches!(outcome, Some(Outcome::Intervened { .. })),
                "{outcome:?}"
            );
        };

        let mut life = island();
        mk_engine::io::island_snapshot::save_island_snapshot(&mut life, &save).unwrap();
        // No `Persist`, so stopping saves nothing: as good as a kill.
        let handle = spawn_with(life, SimSpeed::AsFastAsPossible, Some(log.clone()), None);
        wait_for_tick(&handle, 2);
        done(&handle);
        handle.stop_and_wait();

        let mut resumed = crate::run::resume_world(&scenario, &save).unwrap();
        assert!(resumed.replay_log().entries().is_empty());
        assert_eq!(
            crate::run::recover_log(&mut resumed, &log, 100_000),
            Ok(Some(1))
        );
        assert!(resumed.tick >= 2);
        let handle = spawn_with(resumed, SimSpeed::Times(1), Some(log.clone()), None);
        done(&handle);
        handle.stop_and_wait();
        let kept = mk_engine::regional::replay::IslandReplayLog::load(&log).unwrap();
        assert_eq!(kept.entries().len(), 2, "the earlier command was dropped");

        let mut fresh = crate::run::resume_world(&scenario, &save).unwrap();
        assert_eq!(
            crate::run::recover_log(&mut fresh, &dir.path().join("absent"), 1),
            Ok(None)
        );
        std::fs::write(&log, "not a log").unwrap();
        let refused = crate::run::recover_log(&mut fresh, &log, 1).unwrap_err();
        assert!(refused.contains("island rollback"), "{refused}");
    }

    /// The record keeps everything; the page is sent the newest of it.
    #[test]
    fn a_long_history_is_kept_whole_and_shown_in_part() {
        use crate::serve::projection::{TIMELINE_SHOWN, TIMELINE_SHOWN_BYTES};
        let mut life = island();
        let more = 5;
        for _ in 0..TIMELINE_SHOWN + more {
            life.apply_command(payment()).unwrap();
        }
        let shown = IslandProjection::timeline_now(&life);
        assert_eq!(shown.len(), TIMELINE_SHOWN);
        assert_eq!(shown[0].sequence, more as u64, "the oldest are left out");
        assert_eq!(
            shown.last().unwrap().sequence,
            (TIMELINE_SHOWN + more - 1) as u64
        );
        assert_eq!(Views::of(&life).timeline_total, TIMELINE_SHOWN + more);
        assert!(shown.iter().map(|e| e.what.len()).sum::<usize>() <= TIMELINE_SHOWN_BYTES);
    }

    /// A save that fails must not look like a healthy server.
    #[test]
    fn health_says_when_the_island_cannot_be_saved_or_logged() {
        use crate::serve::server::health_reply;
        let dir = tempfile::tempdir().unwrap();
        let (population, _) =
            crate::population::IslandHumanPopulation::open(dir.path(), [3u8; 32]).unwrap();
        // A file where a directory has to be: nothing can be written there.
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "").unwrap();
        let handle = spawn_persisting(
            island(),
            SimSpeed::Times(1),
            Some(blocked.join("log")),
            None,
            Some(Persist {
                path: blocked.join("latest.mks"),
                every: Duration::from_secs(3_600),
            }),
        );
        let (_, body) = health_reply(&population, Some(&handle));
        assert_eq!(body["status"], "ok");
        handle.send(payment()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(120);
        while handle.replay_log_error().is_none() {
            assert!(
                Instant::now() < deadline,
                "the failed log was never noticed"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let (status, body) = health_reply(&population, Some(&handle));
        assert_eq!(status, warp::http::StatusCode::OK, "restarting cannot help");
        assert_eq!(body["status"], "degraded");
        assert_eq!(body["command_log"], "failing");
        assert_eq!(body["save"], "ok");
        handle.stop_and_wait();
        let (_, body) = health_reply(&population, Some(&handle));
        assert_eq!(body["save"], "failing");
        // Anyone may ask for health, so it names no paths.
        assert!(!body.to_string().contains("blocked"));
    }

    #[test]
    fn how_fast_it_runs_does_not_change_what_happens() {
        // The whole promise of pacing: speed decides how often a fixed step
        // runs, never how big it is. If a thread's island ever differs from
        // the one a plain run reaches, wall-clock time has got into
        // simulation state and no digest means anything.
        //
        // Each thread is checked against a direct run *at its own tick*,
        // both read from one projection so the tick and the digest cannot
        // disagree. Comparing two threads to each other does not work: the
        // unpaced one races past whatever tick the paced one is on, and the
        // comparison is then between two different moments. That is what
        // the first version of this test did, and it failed for that reason
        // rather than for anything wrong in the loop.
        // Past the first digest refresh, so what is checked is a digest the
        // loop recomputed rather than the one it started with.
        for speed in [SimSpeed::AsFastAsPossible, SimSpeed::Times(100_000)] {
            let handle = spawn(island(), speed);
            let seen = wait_for_tick(&handle, DIGEST_EVERY + 1);
            handle.stop();

            assert!(seen.running, "the island stopped early at {speed:?}");
            assert!(seen.clock.tick > DIGEST_EVERY);
            assert_eq!(
                seen.digest.at_tick, DIGEST_EVERY,
                "the digest was not refreshed on its cadence at {speed:?}"
            );
            assert_eq!(
                seen.digest.value,
                direct_digest(seen.digest.at_tick),
                "at {speed:?}, tick {} is not the island a plain run reaches",
                seen.digest.at_tick
            );
            assert!(
                !seen.digest.current,
                "a digest from tick {} was shown as current at tick {}",
                seen.digest.at_tick, seen.clock.tick
            );
            assert_eq!(
                seen.clock.sim_time_s,
                seen.clock.tick * 60,
                "the clock and the tick count disagree"
            );
        }
    }

    #[test]
    fn a_projection_is_published_before_the_first_step() {
        // A page loaded in the first moments should show the island at tick
        // 0, not an empty one that fills in later.
        let handle = spawn(island(), SimSpeed::RealTime);
        let at_once = handle.projection();
        handle.stop();

        assert!(at_once.running, "nothing was published at startup");
        assert_eq!(at_once.clock.tick, 0);
        assert_eq!(at_once.digest.at_tick, 0);
        assert!(
            at_once.digest.current,
            "the starting digest describes the island on show, so it is current"
        );
        assert_eq!(at_once.digest.value.len(), 64, "the digest is not a hash");
        assert!(
            at_once.people.iter().any(|p| p.agent_id == "Gem-D")
                && at_once.people.iter().any(|p| p.agent_id == "Gem-K"),
            "the founders are missing"
        );
        assert!(
            at_once
                .people
                .iter()
                .all(|p| p.position_m.is_some() || p.cell.is_some()),
            "every resident needs a drawable location"
        );
        assert!(at_once.people.iter().all(|p| p.alive));
        assert!(at_once.land.trees > 0, "the estate has no trees");
        assert!(at_once.estate.battery_capacity_kwh > 0.0);
        assert_eq!(at_once.clock.requested_speed, "real time");
        assert!(
            (at_once.clock.day_length_hours - 36.0).abs() < 0.001,
            "the local day is {} hours, not 36",
            at_once.clock.day_length_hours
        );
    }

    #[test]
    fn left_alone_the_island_passes_one_of_its_own_days_every_two_minutes() {
        let canon = mk_core::canon::CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap();
        let SimSpeed::Times(k) = SimSpeed::default() else {
            panic!("the default is a multiplier");
        };
        assert_eq!(f64::from(k) * 120.0, canon.rotation_period_s);
        assert_eq!("1080".parse(), Ok(SimSpeed::default()));
        assert_eq!(
            SimSpeed::default().describe(),
            "one island day every two minutes (1080x real time)"
        );
    }

    #[test]
    fn speeds_read_and_write_the_way_a_person_would_type_them() {
        use std::str::FromStr;
        assert_eq!(SimSpeed::from_str("real").unwrap(), SimSpeed::RealTime);
        assert_eq!(SimSpeed::from_str("1x").unwrap(), SimSpeed::RealTime);
        assert_eq!(
            SimSpeed::from_str("max").unwrap(),
            SimSpeed::AsFastAsPossible
        );
        assert_eq!(SimSpeed::from_str("60").unwrap(), SimSpeed::Times(60));
        assert_eq!(SimSpeed::from_str("1440x").unwrap(), SimSpeed::Times(1_440));
        assert!(SimSpeed::from_str("quickly").is_err());
        assert_eq!(SimSpeed::Times(60).describe(), "60x real time");

        // A step of 60 simulated seconds: a real minute at real time, a
        // second at 60x, and no wait at all unpaced.
        assert_eq!(SimSpeed::RealTime.budget(60), Some(Duration::from_secs(60)));
        assert_eq!(SimSpeed::Times(60).budget(60), Some(Duration::from_secs(1)));
        assert_eq!(SimSpeed::AsFastAsPossible.budget(60), None);
        // A nonsense multiplier falls back to real time rather than
        // dividing by zero.
        assert_eq!(SimSpeed::Times(0).budget(60), Some(Duration::from_secs(60)));
    }

    /// A digest taken at this tick is current until something changes the
    /// island without moving the clock -- a command -- and then it is not.
    #[test]
    fn a_digest_from_before_a_command_is_not_called_current() {
        let life = island();
        let digest = IslandProjection::digest_now(&life);
        let views = Views::of(&life);
        let fresh = IslandProjection::of(&life, "x", None, digest.clone(), views.clone());
        assert!(fresh.digest.current);
        let stale = Digest {
            current: false,
            ..digest
        };
        let after = IslandProjection::of(&life, "x", None, stale, views);
        assert!(
            !after.digest.current,
            "a pre-command digest passed as current"
        );
    }
}

#[cfg(test)]
mod timing {
    use super::*;

    /// Not an assertion about speed — a measurement, printed, so the cost of
    /// a step and of a digest are visible rather than guessed at.
    #[test]
    #[ignore = "slow: prints timings rather than asserting"]
    fn slow_what_a_step_and_a_digest_cost() {
        let mut life = super::tests::island();
        let step = life.scenario.cadences.human_seconds;
        let t = Instant::now();
        life.advance(step).unwrap();
        println!("one step      : {:?}", t.elapsed());
        let t = Instant::now();
        let _ = IslandProjection::digest_now(&life);
        println!("one digest    : {:?}", t.elapsed());
        // Views built once, outside the timer: this measures publishing a
        // projection, not rebuilding every view, which the loop does on its
        // own cadence rather than per step.
        let views = Views::of(&life);
        let t = Instant::now();
        let _ = IslandProjection::of(&life, "x", None, Default::default(), views);
        println!("one projection: {:?}", t.elapsed());
        let t = Instant::now();
        let _ = IslandProjection::records_now(&life);
        println!("every record  : {:?}", t.elapsed());
        let t = Instant::now();
        for _ in 0..20 {
            life.advance(step).unwrap();
        }
        println!("twenty steps  : {:?}", t.elapsed());
    }
}
