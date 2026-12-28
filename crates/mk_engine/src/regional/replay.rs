//! Phase 4 Task 4: running an island's history again and arriving where it
//! arrived.
//!
//! An island's state follows from three things and nothing else: the
//! scenario it started from, the number of steps it has taken, and the
//! commands that reached it from outside. Record the third and all three
//! are in hand — so the same scenario, the same log and the same tick must
//! reach the same canonical digest as the original run.
//!
//! That is what makes the digest worth printing. A run that could not be
//! reproduced would be a number about one afternoon on one machine.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use mk_core::canon::CanonLocked;
use mk_island::IslandScenario;
use serde::{Deserialize, Serialize};

use super::command_journal::{JournalHeader, JOURNAL_VERSION};
use super::commands::{Applied, CommandError, ControlCommand, IslandCommand};
use super::life::{IslandLife, IslandLifeError};

/// The log's format. A log written by another version is refused rather
/// than guessed at, for the same reason a snapshot is.
pub const REPLAY_LOG_VERSION: u32 = 1;

/// The largest single JSON value a log may hold: a whole log saved as one
/// document, or one line of a command journal. An imported or corrupted file
/// cannot make the reader take more than this in one go. A journal as a whole
/// has no limit, because one that filled up would stop recording commands.
pub const MAX_REPLAY_LOG_BYTES: u64 = 64 * 1024 * 1024;

/// Default replay horizon in human ticks. The canonical local orbital year
/// spans 37,349,219 seconds, or 622,487 ticks at a 60-second cadence. This
/// ceiling allows a full local year plus over 10 percent margin; longer
/// replays require an explicitly selected budget.
pub const MAX_REPLAY_TICKS: u64 = 700_000;

/// Reserve a fresh sibling temporary file without following or replacing an existing path.
///
/// The bounded suffix search handles concurrent saves in one process and fails
/// closed if stale files occupy every candidate.
pub(super) fn create_replay_temp(path: &Path) -> std::io::Result<(PathBuf, File)> {
    const MAX_ATTEMPTS: u32 = 32;
    let process_id = std::process::id();

    for sequence in 0..MAX_ATTEMPTS {
        let temp = path.with_extension(format!("tmp-{process_id}-{sequence}"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        // A replay may contain private world or human data; do not rely on the
        // process umask to prevent disclosure to other local users.
        #[cfg(unix)]
        options.mode(0o600);
        match options.open(&temp) {
            Ok(file) => return Ok((temp, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }

    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not allocate a unique replay temporary file",
    ))
}

/// Put a finished temporary file on the disk and then in `path`'s place.
pub(super) fn publish_replay_temp(
    temp: &Path,
    file: &File,
    path: &Path,
) -> Result<(), IslandReplayError> {
    if let Err(error) = file.sync_all().and_then(|()| std::fs::rename(temp, path)) {
        std::fs::remove_file(temp).ok();
        return Err(IslandReplayError::Io(path.display().to_string(), error));
    }
    // A power cut can undo a rename whose directory was never flushed.
    // Not every filesystem allows this, and the log is whole either
    // way, so as for a snapshot a refusal is not a failure.
    let parent = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    if let Ok(dir) = File::open(parent) {
        dir.sync_all().ok();
    }
    Ok(())
}

struct LimitedWriter<'a, W> {
    inner: W,
    written: u64,
    limit_bytes: u64,
    exceeded: &'a mut bool,
}

impl<W: Write> Write for LimitedWriter<'_, W> {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        if buffer.len() as u64 > self.limit_bytes.saturating_sub(self.written) {
            *self.exceeded = true;
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "replay log exceeds configured size limit",
            ));
        }

        let written = self.inner.write(buffer)?;
        self.written += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// One command, and exactly when it was applied.
///
/// `sequence` orders commands that landed on the same tick. Without it a
/// log would say two creations happened at tick 40 and not which came
/// first, and they would come back as different people — the agent id of
/// the second depends on the first already being there.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IslandReplayEntry {
    pub tick: u64,
    pub sequence: u64,
    pub command: IslandCommand,
}

/// Everything that reached an island from outside, in order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IslandReplayLog {
    pub version: u32,
    /// The scenario this log belongs to. Replaying it against a different
    /// island would reproduce nothing, so the log says which one it is.
    pub scenario_digest: String,
    /// Append-only command history. Callers receive a read-only slice so the
    /// runtime sequence index cannot be invalidated by out-of-band mutation.
    entries: Vec<IslandReplayEntry>,
    /// Highest recorded sequence for each tick. Derived runtime state only:
    /// it is rebuilt from entries and never enters the persisted log format.
    #[serde(skip)]
    sequence_max_by_tick: BTreeMap<u64, u64>,
    /// Serde leaves the skipped index empty; the first append rebuilds it once.
    #[serde(skip)]
    sequence_index_ready: bool,
    /// The journal this was read from stopped part way through a line.
    #[serde(skip)]
    ended_mid_write: bool,
}

/// A same-tick command sequence cannot advance beyond the largest stored value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplaySequenceExhausted {
    pub tick: u64,
}

impl std::fmt::Display for ReplaySequenceExhausted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "replay command sequence exhausted at tick {}", self.tick)
    }
}
impl std::error::Error for ReplaySequenceExhausted {}

/// Replay scenario digests are 32 bytes expressed as canonical lowercase hex.
/// Refuse malformed metadata before publishing a file or accepting imported state.
pub(super) fn validate_scenario_digest(digest: &str) -> Result<(), IslandReplayError> {
    if digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        Ok(())
    } else {
        Err(IslandReplayError::InvalidScenarioDigest)
    }
}

impl IslandReplayLog {
    /// An empty log for a scenario.
    pub fn new(scenario_digest: String) -> Self {
        Self::from_entries(REPLAY_LOG_VERSION, scenario_digest, Vec::new())
    }

    /// Construct an in-memory log from supplied entries without validating
    /// replay semantics. Replay performs the same version, scenario and
    /// duplicate-position checks for loaded and in-memory logs.
    pub fn from_entries(
        version: u32,
        scenario_digest: String,
        entries: Vec<IslandReplayEntry>,
    ) -> Self {
        let mut log = Self {
            version,
            scenario_digest,
            entries,
            sequence_max_by_tick: BTreeMap::new(),
            sequence_index_ready: false,
            ended_mid_write: false,
        };
        log.rebuild_sequence_index();
        log
    }

    /// Read the append-only history without allowing callers to invalidate
    /// the per-tick sequence index.
    pub fn entries(&self) -> &[IslandReplayEntry] {
        &self.entries
    }

    /// Whether the file this was loaded from ended part way through a
    /// command, which was left out. A crash during a write does that, and
    /// nobody had been told that command was accepted.
    pub fn ended_mid_write(&self) -> bool {
        self.ended_mid_write
    }

    fn rebuild_sequence_index(&mut self) {
        let mut index = BTreeMap::<u64, u64>::new();
        for entry in &self.entries {
            index
                .entry(entry.tick)
                .and_modify(|last| *last = (*last).max(entry.sequence))
                .or_insert(entry.sequence);
        }
        self.sequence_max_by_tick = index;
        self.sequence_index_ready = true;
    }

    fn next_sequence(&mut self, tick: u64) -> Result<u64, ReplaySequenceExhausted> {
        if !self.sequence_index_ready {
            self.rebuild_sequence_index();
        }
        match self.sequence_max_by_tick.get(&tick).copied() {
            None => Ok(0),
            Some(last) => last.checked_add(1).ok_or(ReplaySequenceExhausted { tick }),
        }
    }

    fn record_with_sequence(&mut self, tick: u64, sequence: u64, command: IslandCommand) {
        if !self.sequence_index_ready {
            self.rebuild_sequence_index();
        }
        self.entries.push(IslandReplayEntry {
            tick,
            sequence,
            command,
        });
        self.sequence_max_by_tick
            .entry(tick)
            .and_modify(|last| *last = (*last).max(sequence))
            .or_insert(sequence);
    }

    /// Append a command applied at `tick`.
    ///
    /// The per-tick maximum is maintained incrementally, so appending N
    /// commands does not rescan the retained history N times. Refuse sequence
    /// exhaustion rather than reusing `u64::MAX`.
    pub fn record(
        &mut self,
        tick: u64,
        command: IslandCommand,
    ) -> Result<(), ReplaySequenceExhausted> {
        let sequence = self.next_sequence(tick)?;
        self.record_with_sequence(tick, sequence, command);
        Ok(())
    }

    /// Read a command journal, or a log saved as one document, from a regular
    /// file. No single JSON value may exceed [`MAX_REPLAY_LOG_BYTES`].
    pub fn load(path: &Path) -> Result<Self, IslandReplayError> {
        // Reject symlinks before opening. On Unix O_NOFOLLOW below also closes
        // the replacement race between checking the path and opening it.
        let metadata = std::fs::symlink_metadata(path)
            .map_err(|e| IslandReplayError::Io(path.display().to_string(), e))?;
        if !metadata.file_type().is_file() {
            return Err(IslandReplayError::Io(
                path.display().to_string(),
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "replay source must be a regular file",
                ),
            ));
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        let file = options
            .open(path)
            .map_err(|e| IslandReplayError::Io(path.display().to_string(), e))?;
        // Check the opened handle too: the file could have been replaced
        // between the path-level inspection and open, including by a FIFO.
        if !file
            .metadata()
            .map_err(|e| IslandReplayError::Io(path.display().to_string(), e))?
            .is_file()
        {
            return Err(IslandReplayError::Io(
                path.display().to_string(),
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "replay source must be a regular file",
                ),
            ));
        }
        let mut reader = BufReader::new(file);
        let mut bytes = Vec::new();
        read_bounded(&mut reader, path, &mut bytes, true)?;
        let mut log = match serde_json::from_slice::<JournalHeader>(&bytes) {
            Ok(header) => {
                if header.journal != JOURNAL_VERSION {
                    return Err(IslandReplayError::Version(header.journal));
                }
                Self::read_journal(reader, path, header.scenario_digest)?
            }
            Err(_) => {
                read_bounded(&mut reader, path, &mut bytes, false)?;
                let log: Self = serde_json::from_slice(&bytes).map_err(|e| {
                    IslandReplayError::NotALog(path.display().to_string(), e.to_string())
                })?;
                if log.version != REPLAY_LOG_VERSION {
                    return Err(IslandReplayError::Version(log.version));
                }
                log
            }
        };
        validate_scenario_digest(&log.scenario_digest)?;
        log.rebuild_sequence_index();
        Ok(log)
    }

    /// The entries after a journal's header.
    fn read_journal(
        mut reader: impl BufRead,
        path: &Path,
        scenario_digest: String,
    ) -> Result<Self, IslandReplayError> {
        let mut log = Self::new(scenario_digest);
        let mut bytes = Vec::new();
        for number in 2_u64.. {
            bytes.clear();
            read_bounded(&mut reader, path, &mut bytes, true)?;
            if bytes.is_empty() {
                break;
            }
            match serde_json::from_slice(&bytes) {
                Ok(entry) => log.entries.push(entry),
                // Only the last line can lack its newline.
                Err(_) if bytes.last() != Some(&b'\n') => {
                    log.ended_mid_write = true;
                    break;
                }
                Err(e) => {
                    return Err(IslandReplayError::NotALog(
                        path.display().to_string(),
                        format!("line {number}: {e}"),
                    ))
                }
            }
        }
        Ok(log)
    }

    /// Write a log atomically, refusing output larger than the offline budget.
    pub fn save(&self, path: &Path) -> Result<(), IslandReplayError> {
        // Validate metadata before creating a temporary file or replacing an
        // existing replay. Import and export must obey the same boundary.
        if self.version != REPLAY_LOG_VERSION {
            return Err(IslandReplayError::Version(self.version));
        }
        validate_scenario_digest(&self.scenario_digest)?;
        let (temp, mut file) = create_replay_temp(path)
            .map_err(|e| IslandReplayError::Io(path.display().to_string(), e))?;
        let mut exceeded = false;
        let serialized = {
            let mut writer = LimitedWriter {
                inner: &mut file,
                written: 0,
                limit_bytes: MAX_REPLAY_LOG_BYTES,
                exceeded: &mut exceeded,
            };
            serde_json::to_writer_pretty(&mut writer, self)
        };
        if let Err(error) = serialized {
            drop(file);
            std::fs::remove_file(&temp).ok();
            if exceeded {
                return Err(IslandReplayError::TooLarge {
                    path: path.display().to_string(),
                    limit_bytes: MAX_REPLAY_LOG_BYTES,
                });
            }
            return Err(IslandReplayError::NotALog(
                path.display().to_string(),
                error.to_string(),
            ));
        }

        publish_replay_temp(&temp, &file, path)
    }
}

/// Add the next line, or everything left, to `bytes`, refusing to hold more
/// than [`MAX_REPLAY_LOG_BYTES`].
fn read_bounded(
    reader: &mut impl BufRead,
    path: &Path,
    bytes: &mut Vec<u8>,
    one_line: bool,
) -> Result<(), IslandReplayError> {
    let room = (MAX_REPLAY_LOG_BYTES + 1).saturating_sub(bytes.len() as u64);
    let mut limited = reader.take(room);
    if one_line {
        limited.read_until(b'\n', bytes)
    } else {
        limited.read_to_end(bytes)
    }
    .map_err(|e| IslandReplayError::Io(path.display().to_string(), e))?;
    if bytes.len() as u64 > MAX_REPLAY_LOG_BYTES {
        return Err(IslandReplayError::TooLarge {
            path: path.display().to_string(),
            limit_bytes: MAX_REPLAY_LOG_BYTES,
        });
    }
    Ok(())
}

/// Why a replay did not happen, or did not finish.
#[derive(Debug)]
pub enum IslandReplayError {
    Io(String, std::io::Error),
    NotALog(String, String),
    /// A log written by a format this build does not know.
    Version(u32),
    /// The scenario fingerprint must be 64 canonical lowercase hexadecimal characters.
    InvalidScenarioDigest,
    /// A replay file exceeds the bounded offline import/export size.
    TooLarge {
        path: String,
        limit_bytes: u64,
    },
    /// A replay request would exceed the caller's tick budget.
    ReplayBudgetExceeded {
        tick: u64,
        max_ticks: u64,
    },
    /// Two commands claim the same ordering position within one tick.
    DuplicateSequence {
        tick: u64,
        sequence: u64,
    },
    /// The log belongs to a different scenario. Replaying it here would
    /// reproduce nothing and look like it had.
    WrongScenario {
        log: String,
        scenario: String,
    },
    /// The log has commands at exactly the tick of an older save that does
    /// not say which of them it holds. Applying them could do them twice.
    AmbiguousSave {
        tick: u64,
    },
    /// The island would not start, or would not step.
    Island(IslandLifeError),
    /// A command the original run applied was refused on the replay. The
    /// run cannot be reproduced, and saying so is the only honest answer.
    Refused {
        tick: u64,
        sequence: u64,
        why: String,
    },
}

impl std::fmt::Display for IslandReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(path, e) => write!(f, "{path}: {e}"),
            Self::NotALog(path, why) => write!(f, "{path} is not a replay log: {why}"),
            Self::Version(v) => write!(
                f,
                "that log is format {v}; this build reads {REPLAY_LOG_VERSION}"
            ),
            Self::InvalidScenarioDigest => {
                write!(
                    f,
                    "replay scenario digest must be 64 lowercase hexadecimal characters"
                )
            }
            Self::TooLarge { path, limit_bytes } => {
                write!(f, "{path} exceeds the {limit_bytes}-byte replay log limit")
            }
            Self::ReplayBudgetExceeded { tick, max_ticks } => write!(
                f,
                "replay tick {tick} exceeds the per-call limit of {max_ticks} ticks; replay from a snapshot or explicitly raise the budget"
            ),
            Self::DuplicateSequence { tick, sequence } => write!(
                f,
                "replay log contains duplicate command sequence {sequence} at tick {tick}"
            ),
            Self::WrongScenario { log, scenario } => write!(
                f,
                "that log was recorded against scenario {log}, and this is {scenario}"
            ),
            Self::AmbiguousSave { tick } => write!(
                f,
                "the save is from an older version and does not say which of the commands \
                 logged at tick {tick} it already holds"
            ),
            Self::Island(e) => write!(f, "{e}"),
            Self::Refused {
                tick,
                sequence,
                why,
            } => write!(
                f,
                "the command at tick {tick} ({sequence}) was accepted on the original run and \
                 refused on this one, so the run cannot be reproduced: {why}"
            ),
        }
    }
}

impl std::error::Error for IslandReplayError {}

/// Run a scenario forward to `until_tick`, applying the log as it goes.
///
/// Commands are applied at the start of the tick they were recorded at, in
/// `sequence` order, which is where the original run applied them. Anything
/// in the log past `until_tick` is left alone, so a replay can stop
/// anywhere.
pub fn replay_island(
    canon: Arc<CanonLocked>,
    scenario: IslandScenario,
    log: &IslandReplayLog,
    until_tick: u64,
) -> Result<IslandLife, IslandReplayError> {
    replay_island_with_budget(canon, scenario, log, until_tick, MAX_REPLAY_TICKS)
}

/// Replay with an explicit absolute tick ceiling for intentionally longer
/// histories. This preserves the modern sparse-sequence and horizon-scoped
/// validation semantics of the parent replay engine.
pub fn replay_island_with_budget(
    canon: Arc<CanonLocked>,
    scenario: IslandScenario,
    log: &IslandReplayLog,
    until_tick: u64,
    max_replay_ticks: u64,
) -> Result<IslandLife, IslandReplayError> {
    replay_observed(
        canon,
        scenario,
        log,
        until_tick,
        max_replay_ticks,
        &mut |_, _| {},
    )
}

/// Check a log and put its commands up to `until_tick` in the order they
/// were applied.
fn ordered_entries(
    log: &IslandReplayLog,
    until_tick: u64,
) -> Result<Vec<&IslandReplayEntry>, IslandReplayError> {
    // File loading checks the format version, but public in-memory logs can be
    // constructed directly. Apply the same fail-fast contract before the
    // scenario is bootstrapped or any entry is interpreted.
    if log.version != REPLAY_LOG_VERSION {
        return Err(IslandReplayError::Version(log.version));
    }
    // Direct in-memory logs bypass load(): enforce the same canonical
    // scenario identity boundary before scanning entries or bootstrapping.
    validate_scenario_digest(&log.scenario_digest)?;

    // Validate the requested replay horizon before bootstrapping. A duplicate
    // (tick, sequence) pair has no deterministic command order, even if the
    // caller has reordered the underlying vector.
    let mut entries: Vec<&IslandReplayEntry> = log
        .entries()
        .iter()
        .filter(|entry| entry.tick <= until_tick)
        .collect();
    entries.sort_by_key(|entry| (entry.tick, entry.sequence));
    for pair in entries.windows(2) {
        if pair[0].tick == pair[1].tick && pair[0].sequence == pair[1].sequence {
            return Err(IslandReplayError::DuplicateSequence {
                tick: pair[0].tick,
                sequence: pair[0].sequence,
            });
        }
    }
    Ok(entries)
}

pub(super) fn replay_observed(
    canon: Arc<CanonLocked>,
    scenario: IslandScenario,
    log: &IslandReplayLog,
    until_tick: u64,
    max_replay_ticks: u64,
    observe: &mut dyn FnMut(&IslandReplayEntry, &Applied),
) -> Result<IslandLife, IslandReplayError> {
    let entries = ordered_entries(log, until_tick)?;

    // Validate replay metadata and command ordering before enforcing the
    // requested horizon, but never start an unbounded simulation.
    if until_tick > max_replay_ticks {
        return Err(IslandReplayError::ReplayBudgetExceeded {
            tick: until_tick,
            max_ticks: max_replay_ticks,
        });
    }
    let mut life = IslandLife::bootstrap(scenario, canon).map_err(IslandReplayError::Island)?;

    let here = life.scenario_digest_hex();
    if here != log.scenario_digest {
        return Err(IslandReplayError::WrongScenario {
            log: log.scenario_digest.clone(),
            scenario: here,
        });
    }

    // The validated entries are now in deterministic (tick, sequence) order.
    let step = life.scenario.cadences.human_seconds;
    life.apply_recorded(&entries, observe)?;
    while life.tick < until_tick {
        life.advance(step).map_err(IslandReplayError::Island)?;
    }
    Ok(life)
}

impl IslandLife {
    /// Bring a restored island up to the last command in `log`, and take the
    /// log's history as its own.
    ///
    /// A save holds the state and the log holds the commands, so after a
    /// crash the log is the longer of the two. Commands the save already
    /// holds are kept as history and not applied again; later ones are
    /// applied at the ticks they were recorded at, exactly as a replay from
    /// the scenario would. Returns how many were applied.
    ///
    /// Call this on a freshly restored or bootstrapped island, before
    /// anything else is asked of it. On an error the island may have been
    /// partly advanced and must be discarded.
    pub fn recover_commands(
        &mut self,
        log: &IslandReplayLog,
        max_ticks: u64,
    ) -> Result<usize, IslandReplayError> {
        let saved_at = self.tick;
        let (held, missing) = self.split_at_save(log)?;
        if let Some(end) = missing.last() {
            if end.tick - saved_at > max_ticks {
                return Err(IslandReplayError::ReplayBudgetExceeded {
                    tick: end.tick,
                    max_ticks,
                });
            }
        }

        self.replay_log = IslandReplayLog::from_entries(
            log.version,
            log.scenario_digest.clone(),
            held.iter().map(|entry| (*entry).clone()).collect(),
        );
        // Nothing at this tick is in doubt any more.
        self.commands_unknown_at = None;
        self.apply_recorded(&missing, &mut |_, _| {})?;
        Ok(missing.len())
    }

    /// `log` cut where this freshly restored island was saved: the commands
    /// the save already holds, and how many came after them. A rollback
    /// keeps the first part, because a save does not carry its own history
    /// and a log that began part way through could not be replayed.
    pub fn history_until_save(
        &self,
        log: &IslandReplayLog,
    ) -> Result<(IslandReplayLog, usize), IslandReplayError> {
        let (held, missing) = self.split_at_save(log)?;
        let held = held.into_iter().cloned().collect();
        Ok((
            IslandReplayLog::from_entries(log.version, log.scenario_digest.clone(), held),
            missing.len(),
        ))
    }

    /// The commands in `log` this save holds, then the ones it does not.
    #[allow(clippy::type_complexity)]
    fn split_at_save<'a>(
        &self,
        log: &'a IslandReplayLog,
    ) -> Result<(Vec<&'a IslandReplayEntry>, Vec<&'a IslandReplayEntry>), IslandReplayError> {
        let mut held = ordered_entries(log, u64::MAX)?;
        let here = self.scenario_digest_hex();
        if here != log.scenario_digest {
            return Err(IslandReplayError::WrongScenario {
                log: log.scenario_digest.clone(),
                scenario: here,
            });
        }
        let saved_at = self.tick;
        if self.commands_unknown_at == Some(saved_at)
            && held.iter().any(|entry| entry.tick == saved_at)
        {
            return Err(IslandReplayError::AmbiguousSave { tick: saved_at });
        }
        let last = self.replay_sequence_by_tick.get(&saved_at).copied();
        let missing = held.split_off(held.partition_point(|entry| {
            entry.tick < saved_at
                || (entry.tick == saved_at && last.is_some_and(|last| entry.sequence <= last))
        }));
        Ok((held, missing))
    }

    /// Advance through `entries`, applying each at the tick it was recorded.
    fn apply_recorded(
        &mut self,
        entries: &[&IslandReplayEntry],
        observe: &mut dyn FnMut(&IslandReplayEntry, &Applied),
    ) -> Result<(), IslandReplayError> {
        let step = self.scenario.cadences.human_seconds;
        for entry in entries {
            while self.tick < entry.tick {
                self.advance(step).map_err(IslandReplayError::Island)?;
            }
            let applied = self
                .apply_command_with_sequence(entry.command.clone(), entry.sequence)
                .map_err(|e| IslandReplayError::Refused {
                    tick: entry.tick,
                    sequence: entry.sequence,
                    why: e.to_string(),
                })?;
            observe(entry, &applied);
        }
        Ok(())
    }

    /// Append a successfully applied command and advance the live per-tick sequence index.
    fn record_command(&mut self, sequence: u64, command: IslandCommand) {
        self.replay_log
            .record_with_sequence(self.tick, sequence, command);
        self.replay_sequence_by_tick.insert(self.tick, sequence);
    }

    /// The next sequence a live command can use at the current tick.
    fn next_command_sequence(&self) -> Result<u64, CommandError> {
        match self.replay_sequence_by_tick.get(&self.tick).copied() {
            Some(last) => last
                .checked_add(1)
                .ok_or(CommandError::ReplaySequenceExhausted { tick: self.tick }),
            None => Ok(0),
        }
    }

    /// Apply a command while preserving the sequence recorded by a replay log.
    ///
    /// Gaps are valid in an imported log, but moving backwards is not. The
    /// check happens before the command can mutate the island.
    fn apply_command_with_sequence(
        &mut self,
        command: IslandCommand,
        sequence: u64,
    ) -> Result<Applied, CommandError> {
        let expected_at_least = self.next_command_sequence()?;
        if sequence < expected_at_least {
            return Err(CommandError::ReplaySequenceOutOfOrder {
                tick: self.tick,
                expected_at_least,
                received: sequence,
            });
        }

        match &command {
            IslandCommand::CreateHuman(request) => {
                let made = self
                    .create_human((**request).clone())
                    .map_err(CommandError::Create)?;
                self.record_command(sequence, command);
                Ok(Applied::Created(made))
            }
            IslandCommand::Intervention(action) => {
                // Applied before it is recorded, because an intervention
                // the island refuses never happened and must not be in a
                // log that claims to reproduce the run.
                let outcome = self.intervene(action).map_err(CommandError::Intervention)?;
                self.record_command(sequence, command);
                Ok(Applied::Intervened(outcome))
            }
            IslandCommand::Control(control) => {
                // Nothing in the world moves. It is recorded because a replay
                // should be able to say what the operator did.
                let _: &ControlCommand = control;
                self.record_command(sequence, command);
                Ok(Applied::Noted)
            }
            IslandCommand::AdmitExternalAccount(request) => {
                let admitted = self
                    .admit_external_account((**request).clone())
                    .map_err(CommandError::Embodiment)?;
                self.record_command(sequence, command);
                Ok(Applied::ExternalAdmitted(admitted))
            }
            IslandCommand::SetParentingConsent(cmd) => {
                let outcome = self
                    .set_parenting_consent(cmd.clone())
                    .map_err(CommandError::Embodiment)?;
                self.record_command(sequence, command);
                Ok(Applied::ParentingConsentUpdated(outcome))
            }
            IslandCommand::ExternalAccountLifecycle(cmd) => {
                let outcome = self
                    .apply_external_lifecycle(cmd.clone())
                    .map_err(CommandError::Embodiment)?;
                self.record_command(sequence, command);
                Ok(Applied::ExternalLifecycleUpdated(outcome))
            }
            IslandCommand::ExternalIntention(cmd) => {
                let outcome = self
                    .submit_external_intention(cmd.clone())
                    .map_err(CommandError::Embodiment)?;
                self.record_command(sequence, command);
                Ok(Applied::ExternalIntentionQueued(outcome))
            }
            IslandCommand::EnableCoastalFishery {
                resilience,
                carrying_capacity_t,
            } => {
                self.enable_coastal_fishery(*resilience, *carrying_capacity_t)
                    .map_err(CommandError::TimedAction)?;
                self.record_command(sequence, command);
                Ok(Applied::CoastalFisheryEnabled)
            }
            IslandCommand::NativeTimedAction(cmd) => {
                let started = self
                    .submit_native_timed_action(cmd.clone())
                    .map_err(CommandError::TimedAction)?;
                self.record_command(sequence, command);
                Ok(Applied::TimedActionStarted(started))
            }
            IslandCommand::ExternalTimedAction(cmd) => {
                let started = self
                    .submit_external_timed_action(cmd.clone())
                    .map_err(CommandError::TimedAction)?;
                self.record_command(sequence, command);
                Ok(Applied::TimedActionStarted(started))
            }
            IslandCommand::NativeSocietyAction(cmd) => {
                let outcome = self
                    .submit_native_society_action(cmd.clone())
                    .map_err(CommandError::Society)?;
                self.record_command(sequence, command);
                Ok(Applied::SocietyApplied(outcome))
            }
            IslandCommand::ExternalSocietyAction(cmd) => {
                let outcome = self
                    .submit_external_society_action(cmd.clone())
                    .map_err(CommandError::Society)?;
                self.record_command(sequence, command);
                Ok(Applied::SocietyApplied(outcome))
            }
            IslandCommand::ReconcileGatewayLedger(import) => {
                let report = self
                    .reconcile_gateway_ledger((**import).clone())
                    .map_err(CommandError::Society)?;
                self.record_command(sequence, command);
                Ok(Applied::GatewayReconciled(report))
            }
            IslandCommand::RunEnterprisePayroll => {
                let businesses = self.call_payday_now().map_err(CommandError::Society)?;
                self.record_command(sequence, command);
                Ok(Applied::PaydayCalled { businesses })
            }
            IslandCommand::HireAdministrator { enterprise } => {
                let enterprise = enterprise.clone();
                let person = self
                    .hire_administrator(&enterprise)
                    .map_err(CommandError::Society)?;
                self.record_command(sequence, command);
                Ok(Applied::AdministratorHired { enterprise, person })
            }
            IslandCommand::HireManager { enterprise } => {
                let enterprise = enterprise.clone();
                let person = self
                    .hire_manager(&enterprise)
                    .map_err(CommandError::Society)?;
                self.record_command(sequence, command);
                Ok(Applied::ManagerHired { enterprise, person })
            }
            IslandCommand::FundEnterprise { enterprise, cents } => {
                let (enterprise, cents) = (enterprise.clone(), *cents);
                self.fund_enterprise(&enterprise, cents)
                    .map_err(CommandError::Society)?;
                self.record_command(sequence, command);
                Ok(Applied::EnterpriseFunded { enterprise, cents })
            }
            IslandCommand::SocialLifecycle(cmd) => {
                let outcome = self
                    .apply_social_lifecycle(cmd.clone())
                    .map_err(CommandError::SocialLifecycle)?;
                self.record_command(sequence, command);
                Ok(Applied::SocialLifecycleUpdated(outcome))
            }
            IslandCommand::NativeSocialLifecycle(cmd) => {
                let outcome = self
                    .submit_native_social_lifecycle(cmd.clone())
                    .map_err(CommandError::SocialLifecycle)?;
                self.record_command(sequence, command);
                Ok(Applied::SocialLifecycleUpdated(outcome))
            }
            IslandCommand::ExternalSocialLifecycle(cmd) => {
                let outcome = self
                    .submit_external_social_lifecycle(cmd.clone())
                    .map_err(CommandError::SocialLifecycle)?;
                self.record_command(sequence, command);
                Ok(Applied::SocialLifecycleUpdated(outcome))
            }
            IslandCommand::SettleDeceasedEstate { deceased_id } => {
                let outcome = self
                    .settle_deceased_estate(deceased_id)
                    .map_err(CommandError::SocialLifecycle)?;
                self.record_command(sequence, command);
                Ok(Applied::DeceasedEstateSettled(outcome))
            }
        }
    }

    /// Apply a live command using the next contiguous sequence for this tick.
    pub fn apply_command(&mut self, command: IslandCommand) -> Result<Applied, CommandError> {
        let sequence = self.next_command_sequence()?;
        self.apply_command_with_sequence(command, sequence)
    }

    /// Everything that has reached this island from outside.
    pub fn replay_log(&self) -> &IslandReplayLog {
        &self.replay_log
    }

    /// The scenario's digest, as the log records it.
    pub fn scenario_digest_hex(&self) -> String {
        self.scenario_digest()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}

#[cfg(test)]
mod bounded_writer_tests {
    use super::LimitedWriter;
    use std::io::{Cursor, Write};

    #[test]
    fn limited_writer_never_writes_past_its_limit() {
        let mut exceeded = false;
        let bytes = {
            let mut writer = LimitedWriter {
                inner: Cursor::new(Vec::new()),
                written: 0,
                limit_bytes: 4,
                exceeded: &mut exceeded,
            };

            writer.write_all(b"1234").expect("the limit is inclusive");
            assert!(writer.write_all(b"5").is_err());
            writer.inner.into_inner()
        };

        assert!(exceeded);
        assert_eq!(bytes.as_slice(), b"1234");
    }
}
