use crate::world_integration::{WorldState, WORLD_STATE_SNAPSHOT_SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

#[derive(Debug)]
pub enum SnapshotError {
    SerializeError(String),
    FileError(String),
    CanonMismatch,
    HashError,
    /// The snapshot's canon fails `mk_core::canon::validator::validate_canon`.
    InvalidCanon(mk_core::canon::validator::CanonError),
}

impl std::fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            SnapshotError::SerializeError(msg) => write!(f, "Serialize error: {}", msg),
            SnapshotError::FileError(msg) => write!(f, "File error: {}", msg),
            SnapshotError::CanonMismatch => write!(f, "Canon digest mismatch"),
            SnapshotError::HashError => write!(f, "Hash chain error"),
            SnapshotError::InvalidCanon(err) => write!(f, "Snapshot canon is invalid: {err}"),
        }
    }
}

impl std::error::Error for SnapshotError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotHeader {
    pub canon_digest: [u8; 32],
    pub tick: u64,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonSnapshot {
    pub horizon: String,
    pub config: serde_json::Value,
    pub tick: u64,
    pub timestamp: u64,
}

/// Length of the BLAKE3 digest prefix written before the serialized state.
const DIGEST_LEN: usize = 32;

/// Serialize `state` as deterministic JSON, prefix the bytes with a BLAKE3
/// digest of that serialization, and write the result to `path`.
///
/// Previously this wrote raw bincode bytes with no digest at all —
/// `SnapshotError::HashError`/`CanonMismatch` existed as enum variants but
/// nothing ever produced them (see
/// `audit-results/maerken-vs-gemini-markenz-gap-audit.md` finding 7). The
/// error model is now backed by a real check, mirroring the digest scheme
/// `WorldState::create_snapshot`/`load_snapshot` already use correctly
/// elsewhere. JSON is intentional here: live UI worlds contain human schema
/// values represented by `serde_json::Value`, which bincode cannot restore
/// because it does not implement `deserialize_any`.
pub fn save_snapshot(state: &WorldState, path: &Path) -> Result<(), SnapshotError> {
    if state.snapshot_schema_version != WORLD_STATE_SNAPSHOT_SCHEMA_VERSION {
        return Err(SnapshotError::SerializeError(format!(
            "world state schema version {} is not current; expected {}",
            state.snapshot_schema_version, WORLD_STATE_SNAPSHOT_SCHEMA_VERSION
        )));
    }
    // Refuse to persist a world whose physical canon is invalid or whose
    // cached derived identity no longer matches its source parameters.
    mk_core::canon::validator::validate_canon(&state.canon).map_err(SnapshotError::InvalidCanon)?;
    if state.canon_derived.canon_digest
        != mk_core::canon::CanonDerived::from(&state.canon).canon_digest
    {
        return Err(SnapshotError::CanonMismatch);
    }
    let state_bytes =
        serde_json::to_vec(state).map_err(|e| SnapshotError::SerializeError(e.to_string()))?;

    let digest = blake3::hash(&state_bytes);

    let mut out = Vec::with_capacity(DIGEST_LEN + state_bytes.len());
    out.extend_from_slice(digest.as_bytes());
    out.extend_from_slice(&state_bytes);

    // Exclusive creation prevents concurrent writers from clobbering one another's
    // temporary snapshots. Never overwrite an existing temporary file.
    let mut temporary = None;
    for attempt in 0..16u32 {
        // Preserve non-UTF8 filename bytes rather than collapsing distinct
        // snapshot names to the same fallback temporary-file prefix.
        let mut temp_name = std::ffi::OsString::from(".");
        temp_name.push(
            path.file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("snapshot")),
        );
        temp_name.push(format!(".tmp-{}-{attempt}", std::process::id()));
        let candidate = path.with_file_name(temp_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                temporary = Some((candidate, file));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(SnapshotError::FileError(error.to_string())),
        }
    }
    let (temp_path, mut file) = temporary.ok_or_else(|| {
        SnapshotError::FileError("all snapshot temporary names are occupied".to_string())
    })?;
    let result = file.write_all(&out).and_then(|_| file.sync_all());
    drop(file);
    if let Err(error) = result {
        std::fs::remove_file(&temp_path).ok();
        return Err(SnapshotError::FileError(error.to_string()));
    }
    if let Err(error) = std::fs::rename(&temp_path, path) {
        std::fs::remove_file(&temp_path).ok();
        return Err(SnapshotError::FileError(error.to_string()));
    }

    // Persist the directory entry as well as the file contents. A successful
    // rename alone does not guarantee the new name survives sudden power loss.
    #[cfg(unix)]
    {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|error| SnapshotError::FileError(error.to_string()))?;
    }

    Ok(())
}

pub fn load_snapshot(path: &Path) -> Result<(SnapshotHeader, WorldState), SnapshotError> {
    let data = std::fs::read(path).map_err(|e| SnapshotError::FileError(e.to_string()))?;

    // Try JSON format first (verification snapshots are JSON)
    if let Ok(json_snapshot) = serde_json::from_slice::<JsonSnapshot>(&data) {
        // Convert JSON snapshot to bincode format
        return load_json_snapshot_as_bincode(&json_snapshot);
    }

    // Otherwise try the digest-prefixed JSON format written by `save_snapshot`.
    if data.len() < DIGEST_LEN {
        return Err(SnapshotError::HashError);
    }
    let (stored_digest, state_bytes) = data.split_at(DIGEST_LEN);
    let actual_digest = blake3::hash(state_bytes);
    if actual_digest.as_bytes().as_slice() != stored_digest {
        return Err(SnapshotError::HashError);
    }

    let mut state: WorldState = serde_json::from_slice(state_bytes)
        .map_err(|e| SnapshotError::SerializeError(e.to_string()))?;
    let stored_canon_digest = state.canon_derived.canon_digest;
    mk_core::canon::validator::validate_canon(&state.canon).map_err(SnapshotError::InvalidCanon)?;
    state
        .validate_snapshot_schema()
        .map_err(SnapshotError::SerializeError)?;

    // Recompute derived values from the persisted canon, but do not silently
    // repair a snapshot whose stored digest claims a different canon. The
    // outer payload digest proves byte integrity; this check proves that the
    // inner canon identity agrees with the physical parameters being restored.
    let recomputed_canon_derived = mk_core::canon::CanonDerived::from(&state.canon);
    if stored_canon_digest != recomputed_canon_derived.canon_digest {
        return Err(SnapshotError::CanonMismatch);
    }
    state.canon_derived = std::sync::Arc::new(recomputed_canon_derived);

    let header = SnapshotHeader {
        canon_digest: stored_canon_digest,
        tick: state.tick,
        timestamp: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    };

    Ok((header, state))
}

fn load_json_snapshot_as_bincode(
    _json_snapshot: &JsonSnapshot,
) -> Result<(SnapshotHeader, WorldState), SnapshotError> {
    Err(SnapshotError::SerializeError(
        "verification JSON snapshots are not supported for world-state restoration; use persisted state snapshots"
            .to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk_core::canon::CanonLocked;
    use std::sync::Arc;

    fn test_world() -> WorldState {
        WorldState::new(Arc::new(CanonLocked::default()), [7u8; 32])
    }

    #[test]
    fn save_rejects_mismatched_canon_without_creating_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("invalid-canon.bin");
        let mut world = test_world();
        world.canon_derived = Arc::new(mk_core::canon::CanonDerived::from(&CanonLocked::default()));
        // A digest mismatch must be detected even if the cached derived state
        // was replaced with an otherwise valid but unrelated identity.
        let mut derived = (*world.canon_derived).clone();
        derived.canon_digest = [0u8; 32];
        world.canon_derived = Arc::new(derived);
        assert!(matches!(
            save_snapshot(&world, &path),
            Err(SnapshotError::CanonMismatch)
        ));
        assert!(!path.exists());
    }

    #[test]
    fn invalid_canon_does_not_replace_existing_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("existing.bin");
        let valid = test_world();
        save_snapshot(&valid, &path).unwrap();
        let original = std::fs::read(&path).unwrap();
        let mut invalid = test_world();
        let mut derived = (*invalid.canon_derived).clone();
        derived.canon_digest = [0u8; 32];
        invalid.canon_derived = Arc::new(derived);
        assert!(matches!(
            save_snapshot(&invalid, &path),
            Err(SnapshotError::CanonMismatch)
        ));
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(load_snapshot(&path).unwrap().1.tick, valid.tick);
    }

    #[test]
    fn truncated_snapshot_digest_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("truncated.bin");
        std::fs::write(&path, [0u8; DIGEST_LEN - 1]).unwrap();
        assert!(matches!(
            load_snapshot(&path),
            Err(SnapshotError::HashError)
        ));
    }

    #[test]
    fn corrupted_snapshot_payload_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("corrupted.bin");
        save_snapshot(&test_world(), &path).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        assert!(matches!(
            load_snapshot(&path),
            Err(SnapshotError::HashError)
        ));
    }

    #[test]
    fn occupied_temporary_snapshot_is_preserved() {
        let dir =
            std::env::temp_dir().join(format!("mk_snapshot_temp_collision_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.bin");
        let occupied = dir.join(format!(".state.bin.tmp-{}-0", std::process::id()));
        std::fs::write(&occupied, b"existing temporary data").unwrap();
        save_snapshot(&test_world(), &path).unwrap();
        assert_eq!(
            std::fs::read(&occupied).unwrap(),
            b"existing temporary data"
        );
        load_snapshot(&path).unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exhausted_temporary_names_do_not_replace_existing_snapshot() {
        let dir = std::env::temp_dir().join(format!(
            "mk_snapshot_exhausted_names_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.bin");
        std::fs::write(&path, b"existing snapshot").unwrap();
        for attempt in 0..16 {
            let occupied = dir.join(format!(".state.bin.tmp-{}-{attempt}", std::process::id()));
            std::fs::write(occupied, b"reserved").unwrap();
        }
        assert!(matches!(
            save_snapshot(&test_world(), &path),
            Err(SnapshotError::FileError(_))
        ));
        assert_eq!(std::fs::read(&path).unwrap(), b"existing snapshot");
        for attempt in 0..16 {
            let occupied = dir.join(format!(".state.bin.tmp-{}-{attempt}", std::process::id()));
            assert_eq!(std::fs::read(occupied).unwrap(), b"reserved");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_snapshot_filename_round_trips() {
        use std::os::unix::ffi::OsStringExt;

        let dir = std::env::temp_dir().join(format!("mk_snapshot_non_utf8_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = std::ffi::OsString::from_vec(b"state_\xff.bin".to_vec());
        let path = dir.join(name);
        save_snapshot(&test_world(), &path).unwrap();
        let (_, loaded) = load_snapshot(&path).unwrap();
        assert_eq!(loaded.tick, test_world().tick);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir =
            std::env::temp_dir().join(format!("mk_snapshot_roundtrip_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.bin");

        let world = test_world();
        save_snapshot(&world, &path).unwrap();

        let (header, loaded) = load_snapshot(&path).unwrap();
        assert_eq!(header.tick, world.tick);
        assert_eq!(loaded.tick, world.tick);
        assert_eq!(header.canon_digest, world.canon_derived.canon_digest);

        std::fs::remove_dir_all(&dir).ok();
    }

    fn write_legacy_snapshot(path: &Path, invalid_geographic_range: bool) {
        let world = test_world();
        let mut value = serde_json::to_value(&world).expect("world state JSON");
        value
            .as_object_mut()
            .expect("world state object")
            .remove("snapshot_schema_version");
        if invalid_geographic_range {
            let species = value["biosphere_state"]["species"]
                .as_array_mut()
                .expect("persisted founding species");
            let species_43 = species
                .iter_mut()
                .find(|species| species["species_id"].as_u64() == Some(43))
                .expect("species 43");
            species_43["geographic_range"] = serde_json::json!(1.0175);
        }
        let state_bytes = serde_json::to_vec(&value).expect("legacy state JSON");
        let digest = blake3::hash(&state_bytes);
        let mut bytes = Vec::with_capacity(DIGEST_LEN + state_bytes.len());
        bytes.extend_from_slice(digest.as_bytes());
        bytes.extend_from_slice(&state_bytes);
        std::fs::write(path, bytes).expect("legacy snapshot file");
    }

    fn write_legacy_mixed_speciation_snapshot(path: &Path) {
        let world = test_world();
        let mut value = serde_json::to_value(&world).expect("world state JSON");
        value
            .as_object_mut()
            .expect("world state object")
            .remove("snapshot_schema_version");
        let species = value["biosphere_state"]["species"]
            .as_array_mut()
            .expect("persisted founding species");
        for entry in species.iter_mut() {
            entry["geographic_range"] = serde_json::json!(1.0);
        }
        let parent = species
            .iter()
            .find(|entry| entry["species_id"].as_u64() == Some(43))
            .expect("speciation parent")
            .clone();
        let child_id = species
            .iter()
            .filter_map(|entry| entry["species_id"].as_u64())
            .max()
            .expect("founding species id")
            + 1;
        let mut child = parent;
        child["species_id"] = serde_json::json!(child_id);
        child["species_name"] = serde_json::json!("Legacy speciation child");
        child["geographic_range"] = serde_json::json!(0.5);
        species.push(child);
        value["deep_time"]["step_index"] = serde_json::json!(1);
        value["deep_time"]["current_time_years"] = serde_json::json!(1.0);
        value["deep_time"]["last_speciation_times"] = serde_json::json!([[43, 0.0]]);

        let state_bytes = serde_json::to_vec(&value).expect("legacy state JSON");
        let digest = blake3::hash(&state_bytes);
        let mut bytes = Vec::with_capacity(DIGEST_LEN + state_bytes.len());
        bytes.extend_from_slice(digest.as_bytes());
        bytes.extend_from_slice(&state_bytes);
        std::fs::write(path, bytes).expect("mixed legacy snapshot file");
    }

    #[test]
    fn valid_legacy_file_snapshot_upgrades_schema_without_state_rewrite() {
        let dir =
            std::env::temp_dir().join(format!("mk_snapshot_legacy_valid_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.bin");
        write_legacy_snapshot(&path, false);

        let (_, loaded) = load_snapshot(&path).expect("valid legacy snapshot");
        assert_eq!(
            loaded.snapshot_schema_version,
            WORLD_STATE_SNAPSHOT_SCHEMA_VERSION
        );
        assert!(loaded.biosphere_state.species.iter().all(|species| species
            .geographic_range
            .is_finite()
            && species.geographic_range > 0.0
            && species.geographic_range <= 1.0));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn file_snapshot_with_mismatched_canon_digest_is_rejected() {
        let dir =
            std::env::temp_dir().join(format!("mk_snapshot_canon_digest_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.bin");

        let world = test_world();
        let mut value = serde_json::to_value(&world).expect("world state JSON");
        value["canon_derived"]["canon_digest"] =
            serde_json::to_value([0u8; 32]).expect("zero canon digest");
        let state_bytes = serde_json::to_vec(&value).expect("snapshot JSON");
        let digest = blake3::hash(&state_bytes);
        let mut bytes = Vec::with_capacity(DIGEST_LEN + state_bytes.len());
        bytes.extend_from_slice(digest.as_bytes());
        bytes.extend_from_slice(&state_bytes);
        std::fs::write(&path, bytes).expect("mismatched snapshot file");

        assert!(matches!(
            load_snapshot(&path),
            Err(SnapshotError::CanonMismatch)
        ));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn mixed_speciation_legacy_file_snapshot_is_rejected_at_load() {
        let dir =
            std::env::temp_dir().join(format!("mk_snapshot_legacy_mixed_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.bin");
        write_legacy_mixed_speciation_snapshot(&path);

        let error = load_snapshot(&path).expect_err("ambiguous mixed legacy ranges");
        assert!(
            matches!(error, SnapshotError::SerializeError(ref message)
                if message.contains("legacy snapshot schema 0 is incompatible")
                    && message.contains("lossless migration is impossible")),
            "unexpected error: {error}"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn invalid_legacy_file_snapshot_is_rejected_at_load() {
        let dir =
            std::env::temp_dir().join(format!("mk_snapshot_legacy_invalid_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.bin");
        write_legacy_snapshot(&path, true);

        let error = load_snapshot(&path).expect_err("invalid legacy range");
        assert!(
            matches!(error, SnapshotError::SerializeError(ref message)
                if message.contains("legacy snapshot schema 0 is incompatible")
                    && message.contains("Species 43")),
            "unexpected error: {error}"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn snapshot_with_an_invalid_canon_is_rejected() {
        let dir = std::env::temp_dir().join(format!("mk_snapshot_canon_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.bin");

        // A correctly digested payload whose canon was altered before saving.
        let mut world = test_world();
        world.canon = Arc::new(CanonLocked {
            rotation_period_s: CanonLocked::default().rotation_period_s * 2.0,
            ..CanonLocked::default()
        });
        save_snapshot(&world, &path).unwrap();

        assert!(matches!(
            load_snapshot(&path),
            Err(SnapshotError::InvalidCanon(_))
        ));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tampered_file_is_rejected() {
        let dir = std::env::temp_dir().join(format!("mk_snapshot_tamper_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.bin");

        save_snapshot(&test_world(), &path).unwrap();

        // Flip a byte in the state payload (after the digest prefix) —
        // this is exactly the scenario `SnapshotError::HashError` exists to
        // catch, and previously nothing ever did.
        let mut bytes = std::fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        std::fs::write(&path, &bytes).unwrap();

        let result = load_snapshot(&path);
        assert!(matches!(result, Err(SnapshotError::HashError)));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn truncated_file_is_rejected() {
        let dir =
            std::env::temp_dir().join(format!("mk_snapshot_truncated_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.bin");
        std::fs::write(&path, [0u8; 4]).unwrap();

        let result = load_snapshot(&path);
        assert!(matches!(result, Err(SnapshotError::HashError)));

        std::fs::remove_dir_all(&dir).ok();
    }
}
