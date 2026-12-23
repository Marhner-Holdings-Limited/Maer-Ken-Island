//! The file a running island records its commands in, as they are accepted.
//!
//! One JSON value to a line: a header naming the scenario, then an entry for
//! each command. Accepting a command adds a line and touches nothing before
//! it, so recording costs the same on the first day and in the hundredth
//! year, and the history has no size at which it stops being kept.
//! [`IslandReplayLog::load`] reads this and the older single document.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::replay::{
    create_replay_temp, publish_replay_temp, validate_scenario_digest, IslandReplayEntry,
    IslandReplayError, IslandReplayLog, MAX_REPLAY_LOG_BYTES,
};

/// The journal's format. One written by another version is refused.
pub(super) const JOURNAL_VERSION: u32 = 1;

/// The first line. No older log parses as one: they have no `journal`.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct JournalHeader {
    pub journal: u32,
    pub scenario_digest: String,
}

/// Keeps one file in step with an island's [`IslandReplayLog`].
#[derive(Debug)]
pub struct CommandJournal {
    path: PathBuf,
    open: Option<OpenJournal>,
}

#[derive(Debug)]
struct OpenJournal {
    file: File,
    scenario_digest: String,
    /// How many of the log's entries are in the file, and where they end.
    entries: usize,
    bytes: u64,
}

impl CommandJournal {
    /// Nothing is read or written until the first [`Self::write`].
    pub fn new(path: PathBuf) -> Self {
        Self { path, open: None }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Record whatever `log` holds that the file does not, and return once
    /// it is on the disk.
    ///
    /// The first call writes the file whole, replacing any that was there:
    /// that is what moves an older log to this format and clears an end cut
    /// short by a crash. So does a call that finds the file moved or changed
    /// by somebody else. Every other call only adds. After an error the
    /// commands are still in `log`, and the next call tries them again.
    pub fn write(&mut self, log: &IslandReplayLog) -> Result<(), IslandReplayError> {
        let current = self.open.take().filter(|open| {
            open.scenario_digest == log.scenario_digest
                && open.entries <= log.entries().len()
                && open.is_still_at(&self.path)
        });
        let Some(mut open) = current else {
            self.open = Some(OpenJournal::create(&self.path, log)?);
            return Ok(());
        };

        let mut batch = Vec::new();
        for entry in &log.entries()[open.entries..] {
            batch.extend(line(&self.path, entry)?);
        }
        if !batch.is_empty() {
            let failed = |e| IslandReplayError::Io(self.path.display().to_string(), e);
            if let Err(error) = open.file.write_all(&batch) {
                // Usually a full disk. Take the partial line back off, so
                // that the file is whole while it waits for room.
                if open.rewind().is_ok() {
                    self.open = Some(open);
                }
                return Err(failed(error));
            }
            // After a failed flush there is no knowing which part reached
            // the disk, so the next call starts a new file.
            open.file.sync_data().map_err(failed)?;
            open.entries = log.entries().len();
            open.bytes += batch.len() as u64;
        }
        self.open = Some(open);
        Ok(())
    }
}

impl OpenJournal {
    fn create(path: &Path, log: &IslandReplayLog) -> Result<Self, IslandReplayError> {
        validate_scenario_digest(&log.scenario_digest)?;
        let failed = |e| IslandReplayError::Io(path.display().to_string(), e);
        let (temp, file) = create_replay_temp(path).map_err(failed)?;
        let written = (|| {
            let mut out = BufWriter::new(&file);
            let header = line(
                path,
                &JournalHeader {
                    journal: JOURNAL_VERSION,
                    scenario_digest: log.scenario_digest.clone(),
                },
            )?;
            let mut bytes = header.len() as u64;
            out.write_all(&header).map_err(failed)?;
            for entry in log.entries() {
                let entry = line::<IslandReplayEntry>(path, entry)?;
                bytes += entry.len() as u64;
                out.write_all(&entry).map_err(failed)?;
            }
            out.flush().map_err(failed)?;
            Ok(bytes)
        })();
        let bytes = match written {
            Ok(bytes) => bytes,
            Err(error) => {
                std::fs::remove_file(&temp).ok();
                return Err(error);
            }
        };
        publish_replay_temp(&temp, &file, path)?;
        Ok(Self {
            file,
            scenario_digest: log.scenario_digest.clone(),
            entries: log.entries().len(),
            bytes,
        })
    }

    /// Whether `path` is still this file, exactly as it was left.
    fn is_still_at(&self, path: &Path) -> bool {
        let (Ok(there), Ok(here)) = (path.symlink_metadata(), self.file.metadata()) else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (there.dev(), there.ino()) != (here.dev(), here.ino()) {
                return false;
            }
        }
        there.len() == self.bytes && here.len() == self.bytes
    }

    fn rewind(&mut self) -> std::io::Result<()> {
        self.file.set_len(self.bytes)?;
        self.file.seek(SeekFrom::Start(self.bytes))?;
        Ok(())
    }
}

/// One value and its newline, refused if the reader would refuse it.
fn line<T: Serialize>(path: &Path, value: &T) -> Result<Vec<u8>, IslandReplayError> {
    let mut bytes = serde_json::to_vec(value)
        .map_err(|e| IslandReplayError::NotALog(path.display().to_string(), e.to_string()))?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_REPLAY_LOG_BYTES {
        return Err(IslandReplayError::TooLarge {
            path: path.display().to_string(),
            limit_bytes: MAX_REPLAY_LOG_BYTES,
        });
    }
    Ok(bytes)
}
