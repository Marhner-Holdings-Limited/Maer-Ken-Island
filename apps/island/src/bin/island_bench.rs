//! `island_bench`: repeatable performance baseline of the real regional paths.
//!
//! ```text
//! island_bench [--scenario <path>] [--canon <path>] [--ticks 1000] [--dt 60]
//!              [--people <extra settlers>] [--tmp <dir>] [--compare-threads] [--json]
//! ```
//!
//! Everything is measured, nothing estimated: bootstrap, stepping, the
//! per-subsystem split, a snapshot save and load (verified to give the same
//! state hash), the state hash itself, a full human-folder sync, and peak resident memory
//! (`VmHWM`, Linux only). `--tmp` must be on disk, not a RAM-backed `/tmp`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mk_core::canon::CanonLocked;
use mk_core::human::BiologicalSex;
use mk_engine::io::island_snapshot::{load_island_snapshot, save_island_snapshot};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::life::IslandLife;
use mk_island::IslandScenario;
use serde_json::{json, Value};

fn flag(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn number(args: &[String], name: &str, default: u64) -> Result<u64, String> {
    flag(args, name).map_or(Ok(default), |v| {
        v.parse()
            .map_err(|_| format!("{name} must be a whole number, got {v:?}"))
    })
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn peak_rss_bytes() -> Value {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix("VmHWM:")?
                    .trim()
                    .strip_suffix("kB")?
                    .trim()
                    .parse::<u64>()
                    .ok()
            })
        })
        .map_or(Value::Null, |kb| json!(kb * 1024))
}

fn open(args: &[String]) -> Result<(Arc<CanonLocked>, IslandScenario), String> {
    let scenario =
        flag(args, "--scenario").unwrap_or_else(|| "fixtures/island/default_scenario.json".into());
    let canon = flag(args, "--canon").unwrap_or_else(|| "fixtures/island/canon.json".into());
    Ok((
        Arc::new(
            CanonLocked::load(Path::new(&canon)).map_err(|e| format!("canon {canon}: {e:?}"))?,
        ),
        IslandScenario::load(Path::new(&scenario))
            .map_err(|e| format!("scenario {scenario}: {e}"))?,
    ))
}

fn add_settlers(world: &mut IslandLife, people: u64) -> Result<(), String> {
    // Outside the founders' house, which is theirs and their children's alone.
    let yard = world
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .ok_or("the estate has no space outside the house to put settlers in")?
        .id;
    for i in 0..people {
        world
            .create_human(IslandCreateHuman {
                name: format!("Settler {i:05}"),
                biological_sex: if i % 2 == 0 {
                    BiologicalSex::Female
                } else {
                    BiologicalSex::Male
                },
                birth_timestamp: "1990-01-01T00:00:00Z".into(),
                age_years: 18.0 + (i % 40) as f64,
                height_cm: 170.0,
                build: "average".into(),
                hair_color: "black".into(),
                eye_color: "brown".into(),
                skin_tone: "olive".into(),
                location: CreateLocation::EstateSpace(yard),
                birthplace_here: true,
                birth_latitude: 0.0,
                birth_longitude: 0.0,
            })
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn run_steps(world: &mut IslandLife, ticks: u64, dt: u64) -> Result<Duration, String> {
    let started = Instant::now();
    for _ in 0..ticks {
        world.advance(dt).map_err(|e| e.to_string())?;
    }
    Ok(started.elapsed())
}

/// Steps per second for `ticks` on a fresh world, inside a pool of `threads`.
fn rate_in_pool(
    args: &[String],
    threads: usize,
    ticks: u64,
    dt: u64,
    people: u64,
) -> Result<f64, String> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|e| e.to_string())?;
    pool.install(|| {
        let (canon, scenario) = open(args)?;
        let mut world =
            IslandLife::bootstrap_cached(scenario, canon, None).map_err(|e| e.to_string())?;
        add_settlers(&mut world, people)?;
        let elapsed = run_steps(&mut world, ticks, dt)?;
        Ok(ticks as f64 / elapsed.as_secs_f64())
    })
}

fn bench(args: &[String]) -> Result<Value, String> {
    let ticks = number(args, "--ticks", 1000)?;
    let dt = number(args, "--dt", 60)?;
    let people = number(args, "--people", 0)?;
    let tmp = PathBuf::from(flag(args, "--tmp").unwrap_or_else(|| "target/bench".into()));
    std::fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;

    let (canon, scenario) = open(args)?;
    let started = Instant::now();
    let mut world = IslandLife::bootstrap_cached(scenario, Arc::clone(&canon), None)
        .map_err(|e| e.to_string())?;
    let bootstrap = started.elapsed();
    let spin_up = world.spin_up.clone();
    add_settlers(&mut world, people)?;
    world
        .enable_human_store(&tmp.join("store"))
        .map_err(|e| e.to_string())?;

    let stepping = run_steps(&mut world, ticks, dt)?;
    let timings = world.timings;
    let simulated_days = ticks as f64 * dt as f64 / 86_400.0;
    let population = world.humans.registry.iter().count();

    let t = Instant::now();
    world.sync_humans();
    let store_sync = t.elapsed();

    let snapshot = tmp.join("bench.snap");
    let t = Instant::now();
    save_island_snapshot(&mut world, &snapshot).map_err(|e| e.to_string())?;
    let save = t.elapsed();
    let snapshot_bytes = std::fs::metadata(&snapshot)
        .map_err(|e| e.to_string())?
        .len();
    let t = Instant::now();
    let restored = load_island_snapshot(canon, &snapshot).map_err(|e| e.to_string())?;
    let load = t.elapsed();
    let t = Instant::now();
    let digest = world.state_digest();
    let digesting = t.elapsed();
    let same = restored.state_digest() == digest;
    let _ = std::fs::remove_file(&snapshot);
    drop(restored);

    let mut out = json!({
        "scenario": flag(args, "--scenario").unwrap_or_else(|| "fixtures/island/default_scenario.json".into()),
        "ticks": ticks, "dt_seconds": dt, "population": population,
        "bootstrap_ms": ms(bootstrap),
        "ticks_per_second": ticks as f64 / stepping.as_secs_f64(),
        "simulated_days_per_real_minute": simulated_days / (stepping.as_secs_f64() / 60.0),
        "step_ms_per_tick": ms(stepping) / ticks as f64,
        "subsystem_ms": {
            "humans": ms(timings.humans), "households": ms(timings.households),
            "physics_hourly": ms(timings.physics_hourly),
            "ecology_six_hourly": ms(timings.ecology_six_hourly),
            "human_store_cadence": ms(timings.human_store),
        },
        "serialized_state_bytes": snapshot_bytes, "snapshot_bytes": snapshot_bytes,
        "save_ms": ms(save), "load_ms": ms(load), "snapshot_round_trip_hash_equal": same,
        // The same for the same scenario, people and ticks on any build that
        // has not changed what happens.
        "state_digest": digest.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        "state_digest_ms": ms(digesting),
        "human_store_sync_ms": ms(store_sync),
        "peak_rss_bytes": peak_rss_bytes(),
        "threads": rayon::current_num_threads(),
        // Inside `bootstrap_ms`: the scenario's own spin-up, measured, and
        // scaled to 1,000 years when the scenario asks for another length
        // (it is linear in years: every year is the same twelve steps).
        "spin_up_years": spin_up.as_ref().map(|r| r.settings.years),
        "spin_up_seconds": spin_up.as_ref().map(|r| r.wall_seconds),
        "spin_up_1000y_seconds": spin_up
            .as_ref()
            .filter(|r| r.settings.years > 0)
            .map(|r| r.wall_seconds * 1_000.0 / r.settings.years as f64),
    });
    if args.iter().any(|a| a == "--compare-threads") {
        let cmp_ticks = ticks.min(200);
        let one = rate_in_pool(args, 1, cmp_ticks, dt, people)?;
        let all = rate_in_pool(args, rayon::current_num_threads(), cmp_ticks, dt, people)?;
        out["thread_comparison"] = json!({
            "ticks": cmp_ticks, "one_thread_ticks_per_second": one,
            "all_threads_ticks_per_second": all, "speedup": all / one,
        });
    }
    Ok(out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match bench(&args) {
        Ok(result) => {
            let text = serde_json::to_string_pretty(&result).expect("JSON");
            println!("{text}");
        }
        Err(message) => {
            eprintln!("island_bench: {message}");
            std::process::exit(1);
        }
    }
}
