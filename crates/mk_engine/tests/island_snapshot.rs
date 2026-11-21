//! Phase 4 Task 3: a whole island through a file and back.
//!
//! Fast tier: a small island — enough to exercise every way a snapshot can
//! be written, refused or restored. Slow tier (`--ignored slow_`): the real
//! island, a quarter of a million individual stems and a day of history,
//! because the one thing a small patch cannot tell us is whether the size
//! the owner actually runs fits through a file.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use mk_core::canon::CanonLocked;
use mk_engine::io::{load_island_snapshot, save_island_snapshot, IslandSnapshotError};
use mk_engine::regional::labour::LabourError;
use mk_engine::regional::life::{IslandLife, IslandLifeError};
use mk_engine::regional::timber::{HaulAction, HaulJob, HaulMethod, HaulTask};
use mk_island::IslandScenario;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap())
}

fn scenario() -> IslandScenario {
    IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap()
}

/// The default island with a small tree cap.
///
/// The patch is what makes a full island slow to serialize, and nothing in
/// the file's framing cares how many stems there are. The full-size round
/// trip is the slow tier's job, at the bottom of this file.
fn bootstrap_small_island() -> IslandLife {
    let mut scenario = scenario();
    scenario.estate_patch.tree_cap = 200;
    IslandLife::bootstrap(scenario, canon()).expect("the island bootstraps")
}

/// Every test here starts from the same island, and bootstrapping spins its
/// climate up for two orbits -- about half a minute in a debug build. So it
/// is bootstrapped once and each test gets its own copy restored from the
/// snapshot, which brings an island back exactly (`island_snapshot.rs`).
fn small_island() -> IslandLife {
    static BOOTSTRAPPED: std::sync::OnceLock<mk_engine::regional::life::IslandLifeSnapshot> =
        std::sync::OnceLock::new();
    let snapshot = BOOTSTRAPPED
        .get_or_init(|| bootstrap_small_island().snapshot())
        .clone();
    let canon = std::sync::Arc::new(
        mk_core::canon::CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"),
    );
    IslandLife::restore(canon, snapshot).expect("the island restores")
}

fn hex(d: [u8; 32]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn a_saved_island_comes_back_as_the_same_island() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("island.mks");

    let mut life = small_island();
    life.advance(3_600).unwrap();
    let before = hex(life.state_digest());

    save_island_snapshot(&mut life, &path).unwrap();
    let mut back = load_island_snapshot(canon(), &path).unwrap();

    assert_eq!(hex(back.state_digest()), before, "the island changed");
    assert_eq!(back.sim_time_s, life.sim_time_s);
    assert_eq!(back.audits_closed, life.audits_closed);
    assert_eq!(back.vegetation.trees, life.vegetation.trees);

    // And it carries on from where it stopped rather than merely looking
    // alike: the same hour simulated on both sides lands on the same state.
    // This is what catches state left out of the snapshot — anything the
    // next hour reads and the file did not carry shows up here.
    back.advance(3_600).unwrap();
    life.advance(3_600).unwrap();
    assert_eq!(
        hex(back.state_digest()),
        hex(life.state_digest()),
        "the restored island diverged after an hour"
    );
}

#[test]
fn saving_twice_leaves_one_whole_file_and_no_temporaries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("island.mks");
    let mut life = small_island();

    save_island_snapshot(&mut life, &path).unwrap();
    save_island_snapshot(&mut life, &path).unwrap();

    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 1, "temporary files were left behind: {left:?}");
    assert!(
        load_island_snapshot(canon(), &path).is_ok(),
        "the second save is not readable"
    );
}

#[test]
fn a_flipped_byte_anywhere_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("island.mks");
    save_island_snapshot(&mut small_island(), &path).unwrap();
    let good = std::fs::read(&path).unwrap();

    // The canon digest, the start of the state and its last byte: each is
    // inside the digested region and each must be caught.
    for at in [40, 72, good.len() - 1] {
        let mut bytes = good.clone();
        bytes[at] ^= 0xFF;
        std::fs::write(&path, &bytes).unwrap();
        match load_island_snapshot(canon(), &path) {
            Err(IslandSnapshotError::Tampered) => {}
            Err(other) => panic!("a flipped byte at {at} gave {other}"),
            Ok(_) => panic!("a flipped byte at {at} was accepted"),
        }
    }
}

#[test]
fn a_truncated_or_foreign_file_is_refused_before_it_is_parsed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("island.mks");

    std::fs::write(&path, b"MKISLND\0short").unwrap();
    assert!(matches!(
        load_island_snapshot(canon(), &path).map(|_| ()),
        Err(IslandSnapshotError::Truncated { .. })
    ));

    std::fs::write(&path, b"").unwrap();
    assert!(matches!(
        load_island_snapshot(canon(), &path).map(|_| ()),
        Err(IslandSnapshotError::Truncated { .. })
    ));

    // A JSON file, or any other file, that happens to be handed to us.
    std::fs::write(&path, b"{\"version\":1,\"scenario\":{}}").unwrap();
    assert!(matches!(
        load_island_snapshot(canon(), &path).map(|_| ()),
        Err(IslandSnapshotError::NotASnapshot)
    ));

    // A real snapshot cut short: whole header, half a payload.
    save_island_snapshot(&mut small_island(), &path).unwrap();
    let good = std::fs::read(&path).unwrap();
    std::fs::write(&path, &good[..good.len() / 2]).unwrap();
    assert!(
        load_island_snapshot(canon(), &path).is_err(),
        "half a snapshot loaded"
    );

    // And one whose magic was replaced but whose payload survived.
    let mut bytes = good.clone();
    bytes[0] = b'X';
    std::fs::write(&path, &bytes).unwrap();
    assert!(matches!(
        load_island_snapshot(canon(), &path).map(|_| ()),
        Err(IslandSnapshotError::NotASnapshot)
    ));

    // A file that does not exist at all is a file error, not a bad snapshot.
    assert!(matches!(
        load_island_snapshot(canon(), &dir.path().join("nothing.mks")).map(|_| ()),
        Err(IslandSnapshotError::Io(_))
    ));
}

#[test]
fn an_island_saved_under_other_physics_will_not_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("island.mks");
    save_island_snapshot(&mut small_island(), &path).unwrap();

    let mut other = CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap();
    other.rotation_period_s *= 2.0;
    match load_island_snapshot(Arc::new(other), &path) {
        Err(IslandSnapshotError::CanonMismatch { stored, canon }) => {
            assert_ne!(stored, canon, "the refusal named the same canon twice");
        }
        Err(other) => panic!("wrong refusal for other physics: {other}"),
        Ok(_) => panic!("a day twice as long was accepted"),
    }
}

#[test]
fn a_snapshot_from_a_future_build_is_refused_rather_than_guessed_at() {
    let life = small_island();
    let mut snapshot = life.snapshot();
    snapshot.version = u32::MAX;

    match IslandLife::restore(canon(), snapshot) {
        Err(IslandLifeError::SnapshotVersion(v)) => {
            assert_eq!(v, u32::MAX, "the refusal named the wrong format");
        }
        Err(other) => panic!("wrong refusal for a future format: {other}"),
        Ok(_) => panic!("a future format was accepted"),
    }
}

#[test]
fn a_version_one_snapshot_is_refused_after_the_heating_state_change() {
    let life = small_island();
    let mut snapshot = life.snapshot();
    assert_eq!(
        snapshot.version, 2,
        "the heating-state format must be version 2"
    );
    snapshot.version = 1;

    match IslandLife::restore(canon(), snapshot) {
        Err(IslandLifeError::SnapshotVersion(1)) => {}
        Err(other) => panic!("wrong refusal for an obsolete heating-state format: {other}"),
        Ok(_) => panic!("an obsolete version 1 snapshot was accepted"),
    }
}

#[test]
fn a_snapshot_carrying_a_scenario_this_build_cannot_run_is_refused() {
    let life = small_island();

    // A scenario format this build does not know.
    let mut snapshot = life.snapshot();
    snapshot.scenario.version = 99;
    assert!(
        matches!(
            IslandLife::restore(canon(), snapshot).map(|_| ()),
            Err(IslandLifeError::Scenario(_))
        ),
        "an unknown scenario version was accepted"
    );

    // A profile that no longer describes a domain. The profile is checked
    // where the domain is derived from it, not taken on trust from the file.
    let mut snapshot = life.snapshot();
    snapshot.scenario.profile.medium_cell_m = 0.0;
    assert!(
        matches!(
            IslandLife::restore(canon(), snapshot).map(|_| ()),
            Err(IslandLifeError::Scenario(_)) | Err(IslandLifeError::Domain(_))
        ),
        "a profile with no cell size was accepted"
    );
}

fn haul_job(worked_s: f64, duration_s: f64, ends_at_m: (f64, f64)) -> HaulJob {
    HaulJob {
        log_id: 1,
        method: HaulMethod::OnFoot,
        tasks: VecDeque::from([HaulTask {
            action: HaulAction::Walk,
            duration_s,
            met: 3.5,
            ends_at_m,
        }]),
        worked_s,
    }
}

#[test]
fn restore_rejects_conflicting_active_haul_claims() {
    let life = small_island();

    // Two founders cannot resume work against the same source log, even when
    // each individual job is otherwise well-formed.
    let mut duplicate_log = life.snapshot();
    duplicate_log
        .hauling
        .insert("Gem-D".to_owned(), haul_job(0.0, 60.0, (0.0, 0.0)));
    duplicate_log
        .hauling
        .insert("Gem-K".to_owned(), haul_job(0.0, 60.0, (1.0, 0.0)));
    assert!(matches!(
        IslandLife::restore(canon(), duplicate_log),
        Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState))
    ));

    // The island has one of each powered haul vehicle. Two active jobs cannot
    // both claim the same machine after a snapshot restore.
    for method in [HaulMethod::Ute, HaulMethod::Excavator] {
        let mut first = haul_job(0.0, 60.0, (0.0, 0.0));
        first.method = method;
        let mut second = haul_job(0.0, 60.0, (1.0, 0.0));
        second.log_id = 2;
        second.method = method;

        let mut duplicate_vehicle = life.snapshot();
        duplicate_vehicle.hauling.insert("Gem-D".to_owned(), first);
        duplicate_vehicle.hauling.insert("Gem-K".to_owned(), second);
        assert!(matches!(
            IslandLife::restore(canon(), duplicate_vehicle),
            Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState))
        ));
    }
}

#[test]
fn restore_rejects_malformed_persisted_haul_progress_and_task_inputs() {
    let life = small_island();
    let mut invalid_jobs = vec![
        haul_job(f64::NAN, 60.0, (0.0, 0.0)),
        haul_job(60.001, 60.0, (0.0, 0.0)),
        haul_job(10.0, f64::INFINITY, (0.0, 0.0)),
        haul_job(10.0, 60.0, (f64::NAN, 0.0)),
    ];
    let mut overflow_cut = haul_job(0.0, 60.0, (0.0, 0.0));
    overflow_cut.tasks.front_mut().unwrap().action = HaulAction::CrossCut {
        log_id: 1,
        pieces: 1,
        first_id: u64::MAX,
    };
    invalid_jobs.push(overflow_cut);

    for job in invalid_jobs {
        let mut snapshot = life.snapshot();
        snapshot.hauling.insert("Gem-D".to_owned(), job);
        assert!(matches!(
            IslandLife::restore(canon(), snapshot),
            Err(IslandLifeError::Labour(LabourError::InvalidHaulJobState))
        ));
    }
}

/// The real island through a file: a quarter of a million individual stems,
/// a dozen grids of 1,152,000 cells, two people with a day behind them, and
/// the keyed RNG streams that decide what happens next.
///
/// The fast tests above use a small patch because the framing does not care
/// how many trees there are. This one does care: it is the only check that
/// the size the owner actually runs fits through a file, at a size worth
/// keeping, and comes back as the same island.
#[test]
#[ignore = "slow: a full-size island through a file"]
fn slow_a_full_island_survives_a_trip_through_a_file() {
    let mut w = IslandLife::bootstrap(scenario(), canon()).expect("the island bootstraps");
    w.advance(86_400).unwrap();
    let before = hex(w.state_digest());
    let trees = w.vegetation.trees.len();
    assert!(trees > 100_000, "only {trees} trees to save");

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("island.mks");
    save_island_snapshot(&mut w, &path).unwrap();
    let bytes = std::fs::metadata(&path).unwrap().len();
    println!("{trees} trees, {} MB on disk", bytes / 1_048_576);
    assert!(
        bytes < 128 * 1_048_576,
        "a full island takes {} MB; it was 44 MB when this was written, from 338 MB uncompressed",
        bytes / 1_048_576
    );

    let mut back = load_island_snapshot(canon(), &path).unwrap();
    assert_eq!(hex(back.state_digest()), before, "the island changed");
    assert_eq!(back.vegetation.trees.len(), trees, "trees were lost");
    assert_eq!(back.vegetation.trees, w.vegetation.trees);

    // And it keeps running as the same island, not just reading as one.
    back.advance(6 * 3_600).unwrap();
    w.advance(6 * 3_600).unwrap();
    assert_eq!(
        hex(back.state_digest()),
        hex(w.state_digest()),
        "the restored island diverged over six hours"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn island_snapshot_refuses_fifo_without_waiting_for_writer() {
    use std::os::unix::fs::FileTypeExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.pipe");
    let result = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap();
    assert!(result.success());
    assert!(std::fs::symlink_metadata(&path)
        .unwrap()
        .file_type()
        .is_fifo());
    let result = load_island_snapshot(canon(), &path);
    assert!(matches!(result, Err(IslandSnapshotError::Io(_))));
}

#[cfg(target_os = "linux")]
#[test]
fn island_snapshot_refuses_symlink_without_touching_target() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target.snapshot");
    let link = dir.path().join("linked.snapshot");
    let original = b"external file must not be interpreted as snapshot";
    std::fs::write(&target, original).unwrap();
    symlink(&target, &link).unwrap();

    let result = load_island_snapshot(canon(), &link);
    assert!(matches!(result, Err(IslandSnapshotError::Io(_))));
    assert_eq!(std::fs::read(&target).unwrap(), original);
    assert!(std::fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
}

#[cfg(target_os = "linux")]
#[test]
fn island_snapshot_refuses_dangling_symlink() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let absent = dir.path().join("absent.snapshot");
    let link = dir.path().join("dangling.snapshot");
    symlink(&absent, &link).unwrap();

    let result = load_island_snapshot(canon(), &link);
    assert!(matches!(result, Err(IslandSnapshotError::Io(_))));
    assert!(
        !absent.exists(),
        "snapshot reader unexpectedly created the target"
    );
    assert!(std::fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
}

#[cfg(target_os = "linux")]
#[test]
fn island_snapshot_refuses_relative_symlink_without_touching_target() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("relative-target.snapshot");
    let link = dir.path().join("relative-link.snapshot");
    let original = b"relative target must remain untouched";
    std::fs::write(&target, original).unwrap();
    symlink("relative-target.snapshot", &link).unwrap();

    assert!(matches!(
        load_island_snapshot(canon(), &link),
        Err(IslandSnapshotError::Io(_))
    ));
    assert_eq!(std::fs::read(&target).unwrap(), original);
    assert_eq!(
        std::fs::read_link(&link).unwrap(),
        std::path::PathBuf::from("relative-target.snapshot")
    );
}

#[cfg(target_os = "linux")]
#[test]
fn island_snapshot_refuses_directory_input_without_modification() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("snapshot-directory");
    std::fs::create_dir(&input).unwrap();
    let sentinel = input.join("sentinel.txt");
    std::fs::write(&sentinel, b"preserve directory contents").unwrap();

    assert!(matches!(
        load_island_snapshot(canon(), &input),
        Err(IslandSnapshotError::Io(_))
    ));
    assert_eq!(
        std::fs::read(&sentinel).unwrap(),
        b"preserve directory contents"
    );
    assert!(input.is_dir());
}

#[test]
fn island_snapshot_refuses_missing_path_without_creating_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing-snapshot.mks");
    assert!(!path.exists());
    assert!(matches!(
        load_island_snapshot(canon(), &path),
        Err(IslandSnapshotError::Io(_))
    ));
    assert!(
        !path.exists(),
        "snapshot reader must never create input files"
    );
}

#[test]
fn island_snapshot_refuses_empty_regular_file_without_modifying_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.mks");
    std::fs::write(&path, b"").unwrap();
    assert!(load_island_snapshot(canon(), &path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"");
}

#[cfg(target_os = "linux")]
#[test]
fn island_snapshot_refuses_unix_socket_without_removing_it() {
    use std::os::unix::fs::FileTypeExt;
    use std::os::unix::net::UnixListener;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("snapshot.sock");
    let listener = UnixListener::bind(&path).unwrap();
    assert!(matches!(
        load_island_snapshot(canon(), &path),
        Err(IslandSnapshotError::Io(_))
    ));
    assert!(std::fs::symlink_metadata(&path)
        .unwrap()
        .file_type()
        .is_socket());
    drop(listener);
}
