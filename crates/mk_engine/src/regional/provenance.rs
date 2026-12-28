//! Auditable causal provenance export, secret scrubbing, and bounded atomic
//! crash-recovery helpers (Hybrid Civilisation Phase 6 `DETR-03`, `DETR-04`).
//!
//! Provenance entries are derived solely from the deterministic, tick-ordered
//! [`IslandReplayLog`] and scrubbed of any credentials, bearer tokens, storage
//! keys, or private host-service markers before serialization or export.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use serde::{Deserialize, Serialize};

use super::commands::{ControlCommand, IslandCommand};
use super::embodiment::ExternalAccountLifecycleCommand;
use super::interventions::action_name;
use super::replay::IslandReplayLog;

/// Hard upper bound (64 MiB) for offline replay/provenance serialization and
/// atomic file writes (`DETR-03`).
pub const MAX_REPLAY_LOG_BYTES: usize = 64 * 1024 * 1024;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

const REDACTED_SECRET: &str = "[REDACTED]";
const REDACTED_BEARER: &str = "[REDACTED_BEARER]";

const SECRET_FIELD_LABELS: [&str; 8] = [
    ".secret_storage_key",
    "secret_storage_key",
    "mk_storage_key",
    "token_hash",
    "island_control_token",
    "island_read_token",
    "computer_service_token",
    "computer_service_url",
];

/// Errors returned by causal provenance export and bounded persistence helpers.
#[derive(Debug)]
pub enum ProvenanceError {
    Io(std::io::Error),
    Serialize(serde_json::Error),
    ReplayCapExceeded {
        size_bytes: usize,
        limit_bytes: usize,
    },
}

impl std::fmt::Display for ProvenanceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "provenance I/O error: {err}"),
            Self::Serialize(err) => write!(f, "provenance serialization error: {err}"),
            Self::ReplayCapExceeded {
                size_bytes,
                limit_bytes,
            } => write!(
                f,
                "replay payload size {size_bytes} bytes exceeds {limit_bytes}-byte cap"
            ),
        }
    }
}

impl std::error::Error for ProvenanceError {}

impl From<std::io::Error> for ProvenanceError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for ProvenanceError {
    fn from(err: serde_json::Error) -> Self {
        Self::Serialize(err)
    }
}

/// One deterministic, secret-scrubbed causal provenance record corresponding to
/// an applied command in [`IslandReplayLog`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CausalProvenanceEntry {
    pub tick: u64,
    pub sequence: u64,
    pub account_id: Option<String>,
    pub inhabitant_id: Option<String>,
    pub command_id: Option<String>,
    pub command_kind: String,
    pub outcome: String,
}

/// Export an ordered, secret-scrubbed causal provenance timeline from `log`.
pub fn export_causal_provenance(log: &IslandReplayLog) -> Vec<CausalProvenanceEntry> {
    export_causal_provenance_with_secrets(log, &[])
}

/// Export causal provenance while also redacting caller-supplied runtime secrets
/// (such as active bearer tokens or storage keys).
pub fn export_causal_provenance_with_secrets(
    log: &IslandReplayLog,
    extra_secrets: &[&str],
) -> Vec<CausalProvenanceEntry> {
    let mut ordered: Vec<_> = log.entries().iter().collect();
    ordered.sort_by_key(|entry| (entry.tick, entry.sequence));

    ordered
        .into_iter()
        .map(|entry| {
            scrub_record(
                build_provenance_entry(entry.tick, entry.sequence, &entry.command),
                extra_secrets,
            )
        })
        .collect()
}

fn scrub_record(
    mut record: CausalProvenanceEntry,
    extra_secrets: &[&str],
) -> CausalProvenanceEntry {
    record.account_id = record.account_id.map(|v| scrub_secrets(&v, extra_secrets));
    record.inhabitant_id = record
        .inhabitant_id
        .map(|v| scrub_secrets(&v, extra_secrets));
    record.command_id = record.command_id.map(|v| scrub_secrets(&v, extra_secrets));
    record.command_kind = scrub_secrets(&record.command_kind, extra_secrets);
    record.outcome = scrub_secrets(&record.outcome, extra_secrets);
    record
}

/// Replay the historical commands and attribute each result at application
/// time. Return no partial timeline on a refused command or invalid replay.
/// Use this offline for audits, since a log alone lacks generated identities.
pub fn replay_with_provenance(
    canon: std::sync::Arc<mk_core::canon::CanonLocked>,
    scenario: mk_island::IslandScenario,
    log: &IslandReplayLog,
    until_tick: u64,
    extra_secrets: &[&str],
) -> Result<(super::life::IslandLife, Vec<CausalProvenanceEntry>), super::replay::IslandReplayError>
{
    replay_with_provenance_budget(
        canon,
        scenario,
        log,
        until_tick,
        super::replay::MAX_REPLAY_TICKS,
        extra_secrets,
    )
}

/// Respect the same explicit tick limit as ordinary offline replay.
pub fn replay_with_provenance_budget(
    canon: std::sync::Arc<mk_core::canon::CanonLocked>,
    scenario: mk_island::IslandScenario,
    log: &IslandReplayLog,
    until_tick: u64,
    max_ticks: u64,
    extra_secrets: &[&str],
) -> Result<(super::life::IslandLife, Vec<CausalProvenanceEntry>), super::replay::IslandReplayError>
{
    let mut records = Vec::new();
    let life = super::replay::replay_observed(
        canon,
        scenario,
        log,
        until_tick,
        max_ticks,
        &mut |entry, result| {
            let mut record = build_provenance_entry(entry.tick, entry.sequence, &entry.command);
            apply_result(&mut record, result);
            records.push(scrub_record(record, extra_secrets));
        },
    )?;
    Ok((life, records))
}

// Only export selected fields. Free-form memos, host directives, and storage
// errors have no place in an audit of the simulation.
fn apply_result(record: &mut CausalProvenanceEntry, result: &super::commands::Applied) {
    use super::commands::Applied;
    use super::interventions::IslandApplied;
    record.outcome = match result {
        Applied::Created(c) => {
            record.inhabitant_id = Some(c.agent_id.clone());
            format!("created inhabitant at cell {:?}", c.cell)
        }
        Applied::ExternalAdmitted(a) => {
            record.inhabitant_id = Some(a.created.agent_id.clone());
            format!(
                "admitted inhabitant, starter grant issued={}",
                a.starter_grant_issued
            )
        }
        Applied::ExternalLifecycleUpdated(a) => {
            record.inhabitant_id = Some(a.inhabitant_id.clone());
            format!("binding state {:?}", a.state)
        }
        Applied::ExternalIntentionQueued(a) => {
            record.inhabitant_id = Some(a.inhabitant_id.clone());
            format!("queued intention {:?}", a.intent)
        }
        Applied::TimedActionStarted(a) => {
            record.inhabitant_id = Some(a.inhabitant_id.clone());
            format!(
                "started {}, duration {} seconds",
                a.kind_label, a.duration_s
            )
        }
        Applied::SocietyApplied(a) => {
            record.inhabitant_id = Some(a.inhabitant_id.clone());
            format!("applied {}", a.action_label)
        }
        Applied::GatewayReconciled(a) => format!(
            "imported {} citizens, {} jobs, {} parcels, {} cents",
            a.citizens_imported, a.jobs_imported, a.parcels_imported, a.total_cents_imported
        ),
        Applied::SocialLifecycleUpdated(a) => format!("consent state {:?}", a.consent),
        Applied::ParentingConsentUpdated(a) => format!("parenting consent={}", a.consenting),
        Applied::DeceasedEstateSettled(a) => format!(
            "settled estate, {} heirs, {} cents transferred",
            a.heirs.len(),
            a.transferred_cents
        ),
        Applied::PaydayCalled { businesses } => {
            format!("pay is waiting to be processed at {businesses} businesses")
        }
        Applied::AdministratorHired { enterprise, person } => {
            record.inhabitant_id = Some(person.clone());
            format!("'{enterprise}' hired {person} as an administrator")
        }
        Applied::ManagerHired { enterprise, person } => {
            record.inhabitant_id = Some(person.clone());
            format!("'{enterprise}' hired {person} as a manager")
        }
        Applied::EnterpriseFunded { enterprise, cents } => {
            format!("founders put {cents} cents into '{enterprise}'")
        }
        Applied::Intervened(IslandApplied::Mutated { touched, .. }) => {
            format!("{}, touched {touched}", record.outcome)
        }
        Applied::Intervened(IslandApplied::Control { .. }) => "issued host directive".into(),
        Applied::Noted => "recorded control request".into(),
        Applied::CoastalFisheryEnabled => "enabled coastal fishery".into(),
    };
}

/// Serialize causal provenance to bounded JSON bytes, failing closed if the
/// encoded payload exceeds [`MAX_REPLAY_LOG_BYTES`].
pub fn export_causal_provenance_json_bounded(
    log: &IslandReplayLog,
    extra_secrets: &[&str],
) -> Result<Vec<u8>, ProvenanceError> {
    let entries = export_causal_provenance_with_secrets(log, extra_secrets);
    serialize_provenance_bounded(&entries)
}

/// Serialize an already scrubbed timeline, including verified replay results.
pub fn serialize_provenance_bounded(
    entries: &[CausalProvenanceEntry],
) -> Result<Vec<u8>, ProvenanceError> {
    let bytes = serde_json::to_vec_pretty(entries)?;
    enforce_replay_log_cap(&bytes)?;
    Ok(bytes)
}

/// Enforce the 64 MiB replay/provenance payload cap before writing or parsing.
pub fn enforce_replay_log_cap(bytes: &[u8]) -> Result<(), ProvenanceError> {
    if bytes.len() > MAX_REPLAY_LOG_BYTES {
        return Err(ProvenanceError::ReplayCapExceeded {
            size_bytes: bytes.len(),
            limit_bytes: MAX_REPLAY_LOG_BYTES,
        });
    }
    Ok(())
}

/// Write `bytes` after verifying they stay within [`MAX_REPLAY_LOG_BYTES`],
/// using [`atomic_write_with_parent_fsync`].
pub fn write_bounded_replay_bytes(path: &Path, bytes: &[u8]) -> Result<(), ProvenanceError> {
    enforce_replay_log_cap(bytes)?;
    atomic_write_with_parent_fsync(path, bytes)?;
    Ok(())
}

/// Atomically persist `bytes` to `path` via an exclusive (`create_new`, `0600` on
/// Unix) sibling temporary file, `file.sync_all()`, `rename`, and parent-directory
/// `sync_all()` (`DETR-03`).
pub fn atomic_write_with_parent_fsync(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "target path must include a file name",
            )
        })?;

    let parent_dir = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            std::fs::create_dir_all(parent)?;
            parent
        }
        _ => Path::new("."),
    };

    let (temp_path, mut temp_file) = create_exclusive_temp(parent_dir, file_name)?;
    let write_result = (|| -> std::io::Result<()> {
        temp_file.write_all(bytes)?;
        temp_file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        drop(temp_file);
        let _ = std::fs::remove_file(&temp_path);
        return Err(err);
    }
    drop(temp_file);

    if let Err(err) = std::fs::rename(&temp_path, path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err);
    }

    fsync_directory(parent_dir)?;
    Ok(())
}

fn create_exclusive_temp(parent_dir: &Path, file_name: &str) -> std::io::Result<(PathBuf, File)> {
    const MAX_ATTEMPTS: u32 = 64;
    let pid = std::process::id();

    for _ in 0..MAX_ATTEMPTS {
        let serial = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent_dir.join(format!(".{file_name}.tmp-{pid}-{serial}"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        match options.open(&temp_path) {
            Ok(file) => return Ok((temp_path, file)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }

    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "exhausted exclusive temporary file attempts",
    ))
}

fn fsync_directory(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let dir_handle = File::open(dir)?;
        match dir_handle.sync_all() {
            Ok(()) => Ok(()),
            // Some virtual filesystems return EINVAL on directory fsync.
            Err(err) if err.kind() == std::io::ErrorKind::InvalidInput => Ok(()),
            Err(err) => Err(err),
        }
    }
    #[cfg(not(unix))]
    {
        if let Ok(dir_handle) = File::open(dir) {
            let _ = dir_handle.sync_all();
        }
        Ok(())
    }
}

/// Remove explicit runtime secrets, bearer tokens, `token_hash` values,
/// `MK_STORAGE_KEY`, `.secret_storage_key` references, and private
/// `computer-service` credentials/URLs from `text`.
pub fn scrub_secrets(text: &str, extra_secrets: &[&str]) -> String {
    let pass_one = redact_exact_secrets(text, extra_secrets);
    let pass_two = redact_bearer_tokens(&pass_one);
    redact_labeled_secrets(&pass_two)
}

fn redact_exact_secrets(input: &str, extra_secrets: &[&str]) -> String {
    let mut secrets: Vec<&str> = extra_secrets
        .iter()
        .copied()
        .filter(|s| !s.is_empty())
        .collect();
    if secrets.is_empty() {
        return input.to_string();
    }
    secrets.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    secrets.dedup();

    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while cursor < input.len() {
        let rest = &input[cursor..];
        if let Some(matched) = secrets.iter().find(|secret| rest.starts_with(**secret)) {
            out.push_str(REDACTED_SECRET);
            cursor += matched.len();
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            cursor += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn redact_bearer_tokens(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let bytes = input.as_bytes();
    let lower_bytes = lower.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;

    while cursor < bytes.len() {
        if lower_bytes[cursor..].starts_with(b"bearer")
            && is_word_boundary_before(bytes, cursor)
            && bytes
                .get(cursor + 6)
                .is_some_and(|b| *b == b' ' || *b == b'\t')
        {
            let mut end = cursor + 6;
            while end < bytes.len() && (bytes[end] == b' ' || bytes[end] == b'\t') {
                end += 1;
            }
            if end < bytes.len() && (bytes[end] == b'"' || bytes[end] == b'\'') {
                let quote = bytes[end];
                end += 1;
                while end < bytes.len() && bytes[end] != quote {
                    if bytes[end] == b'\\' && end + 1 < bytes.len() {
                        end += 1;
                        end += input[end..].chars().next().map_or(0, char::len_utf8);
                    } else {
                        end += 1;
                    }
                }
                if end < bytes.len() && bytes[end] == quote {
                    end += 1;
                }
            } else {
                while end < bytes.len() && !is_token_delimiter(bytes[end]) {
                    end += 1;
                }
            }
            out.push_str(REDACTED_BEARER);
            cursor = end;
        } else {
            let ch = input[cursor..]
                .chars()
                .next()
                .expect("valid utf-8 boundary");
            out.push(ch);
            cursor += ch.len_utf8();
        }
    }
    out
}

fn redact_labeled_secrets(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let bytes = input.as_bytes();
    let lower_bytes = lower.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;

    while cursor < bytes.len() {
        let matched = SECRET_FIELD_LABELS.iter().find(|label| {
            let label_bytes = label.as_bytes();
            if !lower_bytes[cursor..].starts_with(label_bytes) {
                return false;
            }
            let after = cursor + label_bytes.len();
            let boundary_before = label.starts_with('.') || is_word_boundary_before(bytes, cursor);
            let boundary_after = is_word_boundary_after(bytes, after);
            boundary_before && boundary_after
        });

        if let Some(label) = matched {
            let mut end = cursor + label.len();
            if let Some(after_value) = consume_optional_assignment(input, bytes, end) {
                end = after_value;
            }
            out.push_str(REDACTED_SECRET);
            cursor = end;
        } else {
            let ch = input[cursor..]
                .chars()
                .next()
                .expect("valid utf-8 boundary");
            out.push(ch);
            cursor += ch.len_utf8();
        }
    }
    out
}

fn consume_optional_assignment(input: &str, bytes: &[u8], start: usize) -> Option<usize> {
    let mut pos = start;
    // Allow closing quote of a JSON key such as `"token_hash": "abc"`.
    if pos < bytes.len() && (bytes[pos] == b'"' || bytes[pos] == b'\'') {
        pos += 1;
    }
    while pos < bytes.len() && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
        pos += 1;
    }
    if pos >= bytes.len() || (bytes[pos] != b':' && bytes[pos] != b'=') {
        return None;
    }
    pos += 1;
    while pos < bytes.len() && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
        pos += 1;
    }
    if pos >= bytes.len() {
        return Some(pos);
    }
    if bytes[pos] == b'"' || bytes[pos] == b'\'' {
        let quote = bytes[pos];
        pos += 1;
        while pos < bytes.len() && bytes[pos] != quote {
            if bytes[pos] == b'\\' && pos + 1 < bytes.len() {
                pos += 1;
                pos += input[pos..].chars().next().map_or(0, char::len_utf8);
            } else {
                pos += 1;
            }
        }
        if pos < bytes.len() && bytes[pos] == quote {
            pos += 1;
        }
    } else {
        while pos < bytes.len() && !is_token_delimiter(bytes[pos]) {
            pos += 1;
        }
    }
    Some(pos)
}

fn is_word_boundary_before(bytes: &[u8], idx: usize) -> bool {
    idx == 0 || !is_ident_byte(bytes[idx - 1])
}

fn is_word_boundary_after(bytes: &[u8], idx: usize) -> bool {
    idx >= bytes.len() || !is_ident_byte(bytes[idx])
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_token_delimiter(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(
            b,
            b'"' | b'\'' | b',' | b';' | b')' | b']' | b'}' | b'<' | b'>'
        )
}

fn build_provenance_entry(
    tick: u64,
    sequence: u64,
    command: &IslandCommand,
) -> CausalProvenanceEntry {
    match command {
        IslandCommand::CreateHuman(req) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: None,
            command_id: None,
            command_kind: "CreateHuman".to_string(),
            outcome: format!("created human '{}'", req.name),
        },
        IslandCommand::Intervention(action) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: None,
            command_id: None,
            command_kind: "Intervention".to_string(),
            outcome: format!("applied intervention {}", action_name(action)),
        },
        IslandCommand::Control(ctrl) => {
            let outcome = match ctrl {
                ControlCommand::Pause => "paused".to_string(),
                ControlCommand::Resume => "resumed".to_string(),
                ControlCommand::Step(n) => format!("stepped {n} ticks"),
                ControlCommand::Snapshot => "wrote snapshot".to_string(),
                ControlCommand::SetSpeed(speed) => format!("set speed {speed}"),
            };
            CausalProvenanceEntry {
                tick,
                sequence,
                account_id: None,
                inhabitant_id: None,
                command_id: None,
                command_kind: "Control".to_string(),
                outcome,
            }
        }
        IslandCommand::AdmitExternalAccount(req) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: Some(req.account_id.clone()),
            inhabitant_id: None,
            command_id: None,
            command_kind: "AdmitExternalAccount".to_string(),
            outcome: format!(
                "admitted external account '{}' ({})",
                req.account_id, req.provider_kind
            ),
        },
        IslandCommand::SetParentingConsent(cmd) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: Some(cmd.inhabitant_id.clone()),
            command_id: None,
            command_kind: "SetParentingConsent".to_string(),
            outcome: format!(
                "set parenting consent={} for '{}'",
                cmd.consenting, cmd.inhabitant_id
            ),
        },
        IslandCommand::ExternalAccountLifecycle(cmd) => match cmd {
            ExternalAccountLifecycleCommand::Participant {
                account_id,
                inhabitant_id,
                command_id,
                action,
                ..
            } => CausalProvenanceEntry {
                tick,
                sequence,
                account_id: Some(account_id.clone()),
                inhabitant_id: Some(inhabitant_id.clone()),
                command_id: Some(command_id.clone()),
                command_kind: format!("ExternalAccountLifecycle::{action:?}"),
                outcome: format!("applied participant lifecycle action {action:?}"),
            },
            ExternalAccountLifecycleCommand::Disconnect { account_id } => CausalProvenanceEntry {
                tick,
                sequence,
                account_id: Some(account_id.clone()),
                inhabitant_id: None,
                command_id: None,
                command_kind: "ExternalAccountLifecycle::Disconnect".to_string(),
                outcome: format!("disconnected external account '{account_id}'"),
            },
            ExternalAccountLifecycleCommand::Reconnect { account_id } => CausalProvenanceEntry {
                tick,
                sequence,
                account_id: Some(account_id.clone()),
                inhabitant_id: None,
                command_id: None,
                command_kind: "ExternalAccountLifecycle::Reconnect".to_string(),
                outcome: format!("reconnected external account '{account_id}'"),
            },
            ExternalAccountLifecycleCommand::Revoke { account_id } => CausalProvenanceEntry {
                tick,
                sequence,
                account_id: Some(account_id.clone()),
                inhabitant_id: None,
                command_id: None,
                command_kind: "ExternalAccountLifecycle::Revoke".to_string(),
                outcome: format!("revoked external account '{account_id}'"),
            },
        },
        IslandCommand::ExternalIntention(cmd) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: Some(cmd.account_id.clone()),
            inhabitant_id: None,
            command_id: Some(cmd.command_id.clone()),
            command_kind: "ExternalIntention".to_string(),
            outcome: format!("queued external intention {:?}", cmd.intent),
        },
        IslandCommand::EnableCoastalFishery {
            resilience,
            carrying_capacity_t,
        } => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: None,
            command_id: None,
            command_kind: "EnableCoastalFishery".to_string(),
            outcome: format!(
                "enabled coastal fishery ({resilience:?}, {carrying_capacity_t:.1} t)"
            ),
        },
        IslandCommand::NativeTimedAction(cmd) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: Some(cmd.inhabitant_id.clone()),
            command_id: None,
            command_kind: "NativeTimedAction".to_string(),
            outcome: format!("started native timed action for '{}'", cmd.inhabitant_id),
        },
        IslandCommand::ExternalTimedAction(cmd) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: Some(cmd.account_id.clone()),
            inhabitant_id: None,
            command_id: Some(cmd.command_id.clone()),
            command_kind: "ExternalTimedAction".to_string(),
            outcome: format!("started external timed action for '{}'", cmd.account_id),
        },
        IslandCommand::NativeSocietyAction(cmd) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: Some(cmd.inhabitant_id.clone()),
            command_id: None,
            command_kind: "NativeSocietyAction".to_string(),
            outcome: format!("applied native society action for '{}'", cmd.inhabitant_id),
        },
        IslandCommand::ExternalSocietyAction(cmd) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: Some(cmd.account_id.clone()),
            inhabitant_id: None,
            command_id: Some(cmd.command_id.clone()),
            command_kind: "ExternalSocietyAction".to_string(),
            outcome: format!("applied external society action for '{}'", cmd.account_id),
        },
        IslandCommand::ReconcileGatewayLedger(import) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: None,
            command_id: Some(import.reconciliation_id.clone()),
            command_kind: "ReconcileGatewayLedger".to_string(),
            outcome: format!(
                "reconciled gateway ledger '{}' ({} citizens, {} jobs, {} parcels)",
                import.reconciliation_id,
                import.citizens.len(),
                import.open_jobs.len(),
                import.parcels.len()
            ),
        },
        IslandCommand::RunEnterprisePayroll => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: None,
            command_id: None,
            command_kind: "RunEnterprisePayroll".to_string(),
            outcome: "called payday".to_string(),
        },
        IslandCommand::HireAdministrator { enterprise } => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: None,
            command_id: None,
            command_kind: "HireAdministrator".to_string(),
            outcome: format!("founders offered an administrator's job at '{enterprise}'"),
        },
        IslandCommand::HireManager { enterprise } => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: None,
            command_id: None,
            command_kind: "HireManager".to_string(),
            outcome: format!("founders offered a manager's job at '{enterprise}'"),
        },
        IslandCommand::FundEnterprise { enterprise, cents } => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: None,
            command_id: None,
            command_kind: "FundEnterprise".to_string(),
            outcome: format!("founders put {cents} cents into '{enterprise}'"),
        },
        IslandCommand::SocialLifecycle(cmd) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: Some(cmd.actor_id().to_string()),
            command_id: None,
            command_kind: "SocialLifecycle".to_string(),
            outcome: format!(
                "applied social lifecycle action for '{}' with '{}'",
                cmd.actor_id(),
                cmd.partner_id()
            ),
        },
        IslandCommand::NativeSocialLifecycle(cmd) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: Some(cmd.action.actor_id().to_string()),
            command_id: None,
            command_kind: "NativeSocialLifecycle".to_string(),
            outcome: format!(
                "applied native social lifecycle action for '{}' with '{}'",
                cmd.action.actor_id(),
                cmd.action.partner_id()
            ),
        },
        IslandCommand::ExternalSocialLifecycle(cmd) => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: Some(cmd.account_id.clone()),
            inhabitant_id: Some(cmd.action.actor_id().to_string()),
            command_id: Some(cmd.command_id.clone()),
            command_kind: "ExternalSocialLifecycle".to_string(),
            outcome: format!(
                "applied external social lifecycle action for '{}' with '{}'",
                cmd.account_id,
                cmd.action.partner_id()
            ),
        },
        IslandCommand::SettleDeceasedEstate { deceased_id } => CausalProvenanceEntry {
            tick,
            sequence,
            account_id: None,
            inhabitant_id: Some(deceased_id.clone()),
            command_id: None,
            command_kind: "SettleDeceasedEstate".to_string(),
            outcome: format!("settled deceased estate hold for '{deceased_id}'"),
        },
    }
}
