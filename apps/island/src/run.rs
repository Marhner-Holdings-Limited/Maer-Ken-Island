//! Phase 4 Task 5: running the island without a browser.
//!
//! `island run` advances the island a fixed number of steps and prints the
//! canonical state digest. Two runs of the same scenario and seed print the
//! same digest, which is what Gate 4 asks for, and the digest is the handle
//! on everything else: a run that stops and resumes through `--save` reaches
//! the same digest as one that never stopped.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use mk_core::canon::CanonLocked;
use mk_engine::io::{load_island_snapshot, save_island_snapshot};
use mk_engine::regional::command_journal::CommandJournal;
use mk_engine::regional::life::IslandLife;
use mk_engine::regional::replay::{replay_island_with_budget, IslandReplayLog};
use mk_island::IslandScenario;

/// Hex for a digest, the form every other tool in the project prints.
fn hex(digest: [u8; 32]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Find the canon a scenario names.
///
/// The path in the scenario is usually repo-relative (`fixtures/island/…`),
/// which works when the runner is started from the repository root and not
/// otherwise. Rather than demand a working directory, this also looks from
/// the scenario's folder and each folder above it, so an installed copy of
/// the repository's `fixtures/` (`/usr/local/share/island/fixtures/…`)
/// finds its canon wherever the process was started.
fn canon_for(scenario_path: &Path, scenario: &IslandScenario) -> Result<CanonLocked, String> {
    let named = &scenario.canon_path;
    let from_above = scenario_path
        .parent()
        .into_iter()
        .flat_map(Path::ancestors)
        .map(|dir| dir.join(named));
    for candidate in std::iter::once(named.clone()).chain(from_above) {
        if candidate.is_file() {
            return CanonLocked::load(&candidate)
                .map_err(|e| format!("cannot read the canon at {}: {e}", candidate.display()));
        }
    }
    Err(format!(
        "the scenario names a canon at {}, which is not there — looked from the working \
         directory and from every folder above {}",
        named.display(),
        scenario_path.display()
    ))
}

/// Everything `island run` was asked for.
pub struct RunArgs {
    pub scenario: Option<PathBuf>,
    pub snapshot: Option<PathBuf>,
    pub steps: u64,
    pub dt_seconds: u64,
    pub save: Option<PathBuf>,
    pub save_root: Option<PathBuf>,
    /// Where to write the commands this run applied, so it can be run
    /// again.
    pub log: Option<PathBuf>,
}

/// Advance an island and print what it came to.
///
/// Nothing here is timed against the real clock: `--steps` and `--dt` decide
/// how much simulated time passes, and the run goes as fast as the machine
/// allows. Pacing against wall-clock time belongs to the server, where
/// somebody is watching.
pub fn run(args: RunArgs) -> Result<(), String> {
    let mut life = open_world(
        args.scenario.as_deref(),
        args.snapshot.as_deref(),
        args.save_root.as_deref(),
    )?;

    if let Some(root) = &args.save_root {
        let id = life
            .enable_human_store(root)
            .map_err(|e| format!("cannot keep human folders under {}: {e}", root.display()))?;
        println!("run {id}");
        println!("  folders   {}", root.join(id.as_str()).display());
    }

    println!(
        "  start     {} ({})",
        hex(life.state_digest()),
        elapsed(&life)
    );
    let seconds = args
        .steps
        .checked_mul(args.dt_seconds)
        .ok_or("--steps times --dt is more time than the island can count")?;
    life.advance(seconds)
        .map_err(|e| format!("the island stopped: {e}"))?;

    println!("  digest    {}", hex(life.state_digest()));
    println!("  elapsed   {}", elapsed(&life));
    println!(
        "  audits    {} closed, shortfalls: food {}, water {}",
        life.audits_closed, life.shortfalls.food, life.shortfalls.water
    );
    println!(
        "  alive     {}",
        life.humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .count()
    );
    if let Some(store) = life.human_store() {
        match store.failures() {
            (0, _) => println!("  folders   written, no failures"),
            (n, why) => println!(
                "  folders   {n} write(s) failed, most recently: {}",
                why.unwrap_or("unknown")
            ),
        }
    }

    if let Some(path) = &args.save {
        save_island_snapshot(&mut life, path)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        println!("  saved     {} ({} MB)", path.display(), size / 1_048_576);
    }
    if let Some(path) = &args.log {
        life.replay_log()
            .save(path)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        println!(
            "  log       {} ({} command(s))",
            path.display(),
            life.replay_log().entries().len()
        );
    }
    Ok(())
}

/// Turn a Phase-0b data directory's creation log into island commands.
///
/// The dashboard stored people before there was a world to put them in.
/// This reads that log and asks the island to create each of them, in the
/// order they were first created, so a population built before Phase 4 can
/// be carried into the world rather than abandoned.
///
/// They are placed in the estate space given, because a stored person has
/// no island location — there was no island. It must be outside the house
/// (`EstateLayout::spaces_outside_house`), or every creation is refused. Their birthplace is the one
/// they were created with, not the estate's, since that is a fact about
/// them rather than about where they now stand.
pub fn commands_from_phase_0b(
    data_dir: &Path,
    space: mk_engine::regional::estate_layout::SpaceId,
) -> Result<Vec<mk_engine::regional::commands::IslandCommand>, String> {
    use mk_engine::regional::commands::IslandCommand;
    use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};

    let mut creations = crate::population::read_creations(data_dir)
        .map_err(|e| format!("cannot read {}: {e}", data_dir.display()))?;
    creations.sort_by_key(|record| record.counter);

    Ok(creations
        .into_iter()
        .map(|record| {
            let r = record.request;
            IslandCommand::CreateHuman(Box::new(IslandCreateHuman {
                name: r.name,
                biological_sex: match r.biological_sex.trim().to_ascii_lowercase().as_str() {
                    "male" => mk_core::human::BiologicalSex::Male,
                    _ => mk_core::human::BiologicalSex::Female,
                },
                birth_timestamp: r.birth_timestamp,
                age_years: r.age_years,
                height_cm: r.height_cm,
                build: r.build,
                hair_color: r.hair_color,
                eye_color: r.eye_color,
                skin_tone: r.skin_tone,
                location: CreateLocation::EstateSpace(space),
                // The birthplace they were created with is theirs; it is
                // not where they now stand.
                birthplace_here: false,
                birth_latitude: r.birth_latitude,
                birth_longitude: r.birth_longitude,
            }))
        })
        .collect())
}

/// Run a scenario again from its log, and print where it got to.
///
/// The point of the digest it prints is that it should equal the one the
/// original run printed. A replay that reached somewhere else would mean
/// the island depends on something the log does not record, and the digest
/// would stop being a statement about the world.
pub fn replay(
    scenario_path: &Path,
    log_path: &Path,
    until: Option<u64>,
    tick_budget: u64,
    provenance_json: bool,
) -> Result<(), String> {
    let scenario = IslandScenario::load(scenario_path).map_err(|e| e.to_string())?;
    let canon = canon_for(scenario_path, &scenario)?;
    let log = IslandReplayLog::load(log_path).map_err(|e| e.to_string())?;

    let until = until.unwrap_or_else(|| log.entries().iter().map(|e| e.tick).max().unwrap_or(0));
    if provenance_json {
        use mk_engine::regional::provenance::{
            replay_with_provenance_budget, serialize_provenance_bounded,
        };
        use std::io::Write;
        let secrets: Vec<_> = [
            "ISLAND_CONTROL_TOKEN",
            "ISLAND_READ_TOKEN",
            "MK_STORAGE_KEY",
            "MAER_OPERATOR_TOKEN",
            "MAER_TOKEN",
            "COMPUTER_SERVICE_TOKEN",
        ]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .filter(|value| !value.is_empty())
        .collect();
        let refs: Vec<_> = secrets.iter().map(String::as_str).collect();
        let (_, records) = replay_with_provenance_budget(
            Arc::new(canon),
            scenario,
            &log,
            until,
            tick_budget,
            &refs,
        )
        .map_err(|e| format!("the replay stopped: {e}"))?;
        let bytes = serialize_provenance_bounded(&records).map_err(|e| e.to_string())?;
        return std::io::stdout()
            .lock()
            .write_all(&bytes)
            .map_err(|e| e.to_string());
    }
    println!("{}", log_path.display());
    println!("  commands  {}", log.entries().len());
    println!("  to tick   {until}");

    let life = replay_island_with_budget(Arc::new(canon), scenario, &log, until, tick_budget)
        .map_err(|e| format!("the replay stopped: {e}"))?;

    println!("  digest    {}", hex(life.state_digest()));
    println!("  elapsed   {}", elapsed(&life));
    println!("  people    {}", life.humans.registry.iter().count());
    Ok(())
}

/// Describe a saved island without running it.
pub fn inspect(path: &Path, scenario_path: Option<&Path>) -> Result<(), String> {
    // A snapshot is only readable against the canon it was written under, so
    // one has to be found before anything can be said about the file.
    let canon = match scenario_path {
        Some(path) => {
            let scenario = IslandScenario::load(path).map_err(|e| e.to_string())?;
            canon_for(path, &scenario)?
        }
        None => CanonLocked::load(Path::new("fixtures/island/canon.json")).map_err(|e| {
            format!("cannot read fixtures/island/canon.json: {e} — pass --scenario to say which canon this snapshot was written under")
        })?,
    };
    let life = load_island_snapshot(Arc::new(canon), path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;

    println!("{}", path.display());
    println!("  digest    {}", hex(life.state_digest()));
    println!("  elapsed   {}", elapsed(&life));
    println!("  tick      {}", life.tick);
    println!(
        "  audits    {} closed, shortfalls: food {}, water {}",
        life.audits_closed, life.shortfalls.food, life.shortfalls.water
    );
    println!("  people    {}", life.humans.registry.iter().count());
    println!("  trees     {}", life.vegetation.trees.len());
    Ok(())
}

/// Simulated time, in the units a person reading a run report thinks in.
fn elapsed(life: &IslandLife) -> String {
    let days = life.sim_time_s as f64 / 86_400.0;
    if days < 1.0 {
        format!("{:.1} h", life.sim_time_s as f64 / 3_600.0)
    } else {
        format!("{days:.2} days")
    }
}

/// Start from a scenario or carry on from a snapshot, but not both.
///
/// Shared with `island serve --scenario`, so the dashboard's island and the
/// headless one are opened by exactly the same rules. A new island's
/// deep-time spin-up is kept under `spin_up_cache/spinup/` when a directory
/// is given, so the next start of the same scenario loads it.
pub fn open_world(
    scenario: Option<&Path>,
    snapshot: Option<&Path>,
    spin_up_cache: Option<&Path>,
) -> Result<IslandLife, String> {
    match (scenario, snapshot) {
        (Some(_), Some(_)) => {
            Err("--scenario starts a new island and --snapshot carries one on; pick one".into())
        }
        (None, None) => Err("--scenario or --snapshot is needed".into()),
        (Some(path), None) => {
            let scenario = IslandScenario::load(path).map_err(|e| e.to_string())?;
            let canon = canon_for(path, &scenario)?;
            let life = IslandLife::bootstrap_cached(scenario, Arc::new(canon), spin_up_cache)
                .map_err(|e| format!("the island will not start: {e}"))?;
            if let Some(report) = &life.spin_up {
                let e = report.equilibrium;
                println!(
                    "deep time: {} years {} (soil {:+.3}%, plants {:+.3}% per century at the end)",
                    report.settings.years,
                    if report.from_cache {
                        "loaded from the cache".to_string()
                    } else {
                        format!("spun up in {:.1} s", report.wall_seconds)
                    },
                    100.0 * e.soil_carbon_trend_per_century,
                    100.0 * e.biomass_trend_per_century,
                );
            }
            Ok(life)
        }
        (None, Some(path)) => {
            // The canon is not in the file, so it comes from where a fresh
            // run would have found it; the load refuses if it disagrees.
            let canon = CanonLocked::load(Path::new("fixtures/island/canon.json"))
                .map_err(|e| format!("cannot read fixtures/island/canon.json: {e}"))?;
            load_island_snapshot(Arc::new(canon), path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))
        }
    }
}

/// Carry on from `snapshot` under the canon `scenario` names: what
/// `island serve --resume` opens when a saved island is there. The canon is
/// not in the file, so it is found the way a fresh start from the same
/// scenario would find it, and the load refuses one that disagrees.
pub fn resume_world(scenario: &Path, snapshot: &Path) -> Result<IslandLife, String> {
    let named = IslandScenario::load(scenario).map_err(|e| e.to_string())?;
    let canon = canon_for(scenario, &named)?;
    load_island_snapshot(Arc::new(canon), snapshot)
        .map_err(|e| format!("cannot read {}: {e}", snapshot.display()))
}

/// Apply the commands in `log` that `life` does not hold yet: the ones
/// accepted after its save and before a crash. Returns how many there were,
/// or `None` when there is no log to read.
///
/// The computer bridge must not be attached yet, or recovering would send
/// somebody's email a second time.
pub fn recover_log(
    life: &mut IslandLife,
    log: &Path,
    max_ticks: u64,
) -> Result<Option<usize>, String> {
    if matches!(log.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return Ok(None);
    }
    IslandReplayLog::load(log)
        .and_then(|recorded| {
            if recorded.ended_mid_write() {
                println!(
                    "{} ends part way through a command: the last write was interrupted before \
                     anybody was told it had been accepted, so it is left out.",
                    log.display()
                );
            }
            life.recover_commands(&recorded, max_ticks)
        })
        .map(Some)
        .map_err(|e| {
            format!(
                "the commands in {0} could not be recovered: {e}. Nothing was changed. To carry on \
                 from the last save without the later ones, run `island rollback` with --to naming \
                 that save and --log {0}. If the log itself cannot be read, move it somewhere \
                 safe and start again; the history before the save can then not be replayed.",
                log.display()
            )
        })
}

/// The first `<file>.before-rollback-N` that is free next to every file.
fn set_aside_names(files: &[&Path]) -> Result<Vec<PathBuf>, String> {
    for n in 1..=1_000 {
        let names: Vec<PathBuf> = files
            .iter()
            .map(|file| {
                let mut name = file.as_os_str().to_owned();
                name.push(format!(".before-rollback-{n}"));
                PathBuf::from(name)
            })
            .collect();
        if names.iter().all(|name| name.symlink_metadata().is_err()) {
            return Ok(names);
        }
    }
    Err("there are already 1000 earlier rollbacks set aside; move some elsewhere first".into())
}

fn sync_folder_of(file: &Path) {
    // As for a snapshot, not every filesystem allows this.
    if let Some(dir) = file.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        if let Ok(dir) = std::fs::File::open(dir) {
            dir.sync_all().ok();
        }
    }
}

/// Copy `from` to a new file and put it on the disk.
fn copy_new(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = std::fs::File::open(from)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut copy = options.open(to)?;
    std::io::copy(&mut source, &mut copy)
        .and_then(|_| copy.sync_all())
        .inspect_err(|_| {
            std::fs::remove_file(to).ok();
        })
}

/// Make `island serve --resume` carry on from the earlier save `to`.
///
/// The server must be stopped. Nothing is deleted: the save and command log
/// being replaced are kept next to where they were. The log is cut back to
/// the save rather than removed, since the save does not hold the commands
/// before it. That comes last, because until then the next start replays
/// the whole log and is back in the present, so stopping part way through
/// never loses anything.
pub fn rollback(
    scenario: &Path,
    snapshot_dir: &Path,
    to: &Path,
    log: Option<&Path>,
) -> Result<(), String> {
    let life = resume_world(scenario, to)?;
    let named = IslandScenario::load(scenario).map_err(|e| e.to_string())?;
    if life.scenario != named {
        return Err(format!(
            "{} was saved from a different scenario than {}. Nothing was changed.",
            to.display(),
            scenario.display()
        ));
    }
    let history = log
        .map(|log| {
            IslandReplayLog::load(log)
                .and_then(|recorded| life.history_until_save(&recorded))
                .map_err(|e| format!("cannot use {}: {e}. Nothing was changed.", log.display()))
        })
        .transpose()?;

    let latest = snapshot_dir.join("latest.mks");
    let had_latest = latest.is_file();
    let same = had_latest
        && std::fs::canonicalize(&latest).ok().as_deref()
            == std::fs::canonicalize(to).ok().as_deref();
    let mut files = vec![latest.as_path()];
    files.extend(log);
    let kept = set_aside_names(&files)?;
    let failed = |path: &Path, e: std::io::Error| {
        format!(
            "cannot write {}: {e}. The island will still start where it left off.",
            path.display()
        )
    };
    if !same {
        if had_latest {
            copy_new(&latest, &kept[0]).map_err(|e| failed(&kept[0], e))?;
            sync_folder_of(&latest);
        }
        let staged = snapshot_dir.join(format!("latest.mks.rollback-{}", std::process::id()));
        copy_new(to, &staged)
            .and_then(|()| std::fs::rename(&staged, &latest))
            .map_err(|e| {
                std::fs::remove_file(&staged).ok();
                failed(&latest, e)
            })?;
        sync_folder_of(&latest);
    }
    if let (Some(log), Some((held, _))) = (log, &history) {
        copy_new(log, &kept[1]).map_err(|e| failed(&kept[1], e))?;
        sync_folder_of(log);
        CommandJournal::new(log.to_path_buf())
            .write(held)
            .map_err(|e| format!("{e}. The island will still start where it left off."))?;
    }

    println!(
        "The next `island serve --resume` carries on from tick {}.",
        life.tick
    );
    if !same && had_latest {
        println!("  the save before this   {}", kept[0].display());
    }
    match &history {
        Some((_, count)) => println!(
            "  the log before this    {} ({count} command(s) undone)",
            kept[1].display()
        ),
        None => println!(
            "  No --log was given. If the server is started with one that goes past this save, \
             it will replay it and return to where it was."
        ),
    }
    println!(
        "Before participants are let back in, run `maer-gateway ... rollback-status` against \
         the running island."
    );
    Ok(())
}

/// Export observed stocks without stepping or changing the source simulation.
pub fn survey_resources(
    scenario: Option<&Path>,
    snapshot: Option<&Path>,
    output: &Path,
) -> Result<(), String> {
    use crate::serve::projection::{elevation_bin, Terrain};
    use std::io::Write;
    let life = open_world(scenario, snapshot, None)?;
    let resources = life
        .resources
        .as_ref()
        .ok_or("the island has no resource survey")?;
    let terrain = elevation_bin(&Terrain::of(&life));
    let survey = serde_json::json!({
        "version": 1,
        "terrain_digest": blake3::hash(&terrain).to_hex().as_str(),
        "tick": life.tick,
        "sites": resources.sites(),
    });
    let bytes = serde_json::to_vec_pretty(&survey).map_err(|err| err.to_string())?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .and_then(|mut file| file.write_all(&bytes))
        .map_err(|err| format!("cannot write {}: {err}", output.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    }

    /// An installed copy of `fixtures/` keeps the scenario's repo-relative
    /// canon path working from any working directory: the container
    /// starts in `/var/lib/island` with the fixtures under
    /// `/usr/local/share/island`.
    #[test]
    fn the_canon_is_found_from_an_installed_copy_of_the_fixtures() {
        let share = tempfile::tempdir().unwrap();
        let island = share.path().join("fixtures/island");
        std::fs::create_dir_all(&island).unwrap();
        for file in ["canon.json", "default_scenario.json"] {
            std::fs::copy(repo(&format!("fixtures/island/{file}")), island.join(file)).unwrap();
        }
        let scenario_path = island.join("default_scenario.json");
        let scenario = IslandScenario::load(&scenario_path).unwrap();
        assert!(
            !scenario.canon_path.is_file(),
            "the test must not find the canon from the working directory"
        );
        canon_for(&scenario_path, &scenario).expect("found from the folders above the scenario");
    }

    #[test]
    fn a_rollback_undoes_later_commands_and_keeps_what_it_replaced() {
        use mk_engine::regional::commands::{ControlCommand, IslandCommand};
        use mk_engine::regional::society::{NativeSocietyCommand, SocietyAction};

        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        let (latest, early, log) = (at("latest.mks"), at("island-early.mks"), at("commands"));
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 50;
        scenario.canon_path = repo("fixtures/island/canon.json");
        let scenario_path = at("scenario.json");
        std::fs::write(&scenario_path, serde_json::to_vec(&scenario).unwrap()).unwrap();
        let canon = canon_for(&scenario_path, &scenario).unwrap();
        let mut life = IslandLife::bootstrap(scenario.clone(), Arc::new(canon)).unwrap();
        let note = || IslandCommand::Control(ControlCommand::Snapshot);

        let pay = IslandCommand::NativeSocietyAction(NativeSocietyCommand {
            inhabitant_id: "Gem-D".into(),
            action: SocietyAction::TransferMoney {
                to_inhabitant_id: "Gem-K".into(),
                cents: 100,
                memo: "wages".into(),
            },
        });
        life.advance(60).unwrap();
        life.apply_command(pay).unwrap();
        save_island_snapshot(&mut life, &early).unwrap();
        let (tick, digest) = (life.tick, life.state_digest());
        life.advance(120).unwrap();
        life.apply_command(note()).unwrap();
        save_island_snapshot(&mut life, &latest).unwrap();
        life.advance(60).unwrap();
        life.apply_command(note()).unwrap();
        CommandJournal::new(log.clone())
            .write(life.replay_log())
            .unwrap();
        let (saved, logged) = (
            std::fs::read(&latest).unwrap(),
            std::fs::read(&log).unwrap(),
        );
        let start = || {
            let mut life = resume_world(&scenario_path, &latest).unwrap();
            recover_log(&mut life, &log, 1_000).unwrap();
            life
        };
        let present = life.tick;

        // Refusals leave everything as it was.
        let mut other = scenario.clone();
        other.estate_patch.tree_cap = 51;
        std::fs::write(at("other.json"), serde_json::to_vec(&other).unwrap()).unwrap();
        for (scenario, to) in [
            (at("other.json"), early.clone()),
            (scenario_path.clone(), at("absent.mks")),
            (scenario_path.clone(), log.clone()),
        ] {
            rollback(&scenario, dir.path(), &to, Some(&log)).unwrap_err();
        }
        let foreign = at("foreign");
        CommandJournal::new(foreign.clone())
            .write(&IslandReplayLog::new("a".repeat(64)))
            .unwrap();
        rollback(&scenario_path, dir.path(), &early, Some(&foreign)).unwrap_err();
        assert_eq!(std::fs::read(&latest).unwrap(), saved);
        assert_eq!(std::fs::read(&log).unwrap(), logged);

        // Stopped after the save was replaced but before the log moved.
        std::fs::copy(&early, &latest).unwrap();
        assert_eq!(start().tick, present, "half a rollback is not a rollback");
        std::fs::write(&latest, &saved).unwrap();

        rollback(&scenario_path, dir.path(), &early, Some(&log)).unwrap();
        let back = start();
        assert_eq!((back.tick, back.state_digest()), (tick, digest));
        // The log keeps the history before the save. That it replays to this
        // island is checked in `scripts/test-island-rollback.py`.
        let kept = IslandReplayLog::load(&log).unwrap();
        assert_eq!(kept.entries().len(), 1);
        assert_eq!(
            std::fs::read(at("latest.mks.before-rollback-1")).unwrap(),
            saved
        );
        assert_eq!(
            std::fs::read(at("commands.before-rollback-1")).unwrap(),
            logged
        );

        // Going back to the last save drops only what was logged after it,
        // and a second rollback does not write over what the first kept.
        std::fs::write(&latest, &saved).unwrap();
        std::fs::write(&log, &logged).unwrap();
        rollback(&scenario_path, dir.path(), &latest, Some(&log)).unwrap();
        assert_eq!(std::fs::read(&latest).unwrap(), saved);
        assert_eq!(IslandReplayLog::load(&log).unwrap().entries().len(), 2);
        assert!(at("commands.before-rollback-2").is_file());
        assert_eq!(
            std::fs::read(at("latest.mks.before-rollback-1")).unwrap(),
            saved
        );
    }
}
