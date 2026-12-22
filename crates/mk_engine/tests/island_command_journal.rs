//! The file a running island writes its commands to.
//!
//! It is added to, never rewritten, so it can outgrow the limit on a single
//! JSON document: an island that stopped recording at 64 MiB would lose
//! every later command in its next crash.

use std::io::Write;
use std::path::Path;

use mk_engine::regional::command_journal::CommandJournal;
use mk_engine::regional::commands::IslandCommand;
use mk_engine::regional::replay::{IslandReplayError, IslandReplayLog, MAX_REPLAY_LOG_BYTES};
use mk_engine::regional::society::{NativeSocietyCommand, SocietyAction};

fn payment(memo: String) -> IslandCommand {
    IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::TransferMoney {
            to_inhabitant_id: "Gem-K".to_string(),
            cents: 1,
            memo,
        },
    })
}

fn log_of(count: u64) -> IslandReplayLog {
    let mut log = IslandReplayLog::new("a".repeat(64));
    for tick in 0..count {
        log.record(tick, payment(format!("payment {tick}")))
            .unwrap();
    }
    log
}

fn json(log: &IslandReplayLog) -> String {
    serde_json::to_string(log.entries()).unwrap()
}

fn same(path: &Path, log: &IslandReplayLog) {
    let back = IslandReplayLog::load(path).expect("the journal reads back");
    assert_eq!(back.scenario_digest, log.scenario_digest);
    assert_eq!(json(&back), json(log));
}

fn append_raw(path: &Path, bytes: &[u8]) {
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(bytes).unwrap();
}

#[test]
fn each_batch_is_added_to_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("commands.jsonl");
    let mut journal = CommandJournal::new(path.clone());
    let mut log = log_of(3);
    journal.write(&log).unwrap();
    same(&path, &log);
    let before = std::fs::read(&path).unwrap();

    log.record(3, payment("one\nmore".into())).unwrap();
    log.record(3, payment("and another".into())).unwrap();
    journal.write(&log).unwrap();
    same(&path, &log);
    let after = std::fs::read(&path).unwrap();
    assert_eq!(after[..before.len()], before[..], "what was there stays");
    assert_eq!(after.iter().filter(|b| **b == b'\n').count(), 6);

    journal.write(&log).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), after, "nothing new to write");
}

#[test]
fn a_history_past_the_document_limit_is_still_recorded_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("commands.jsonl");
    let mut journal = CommandJournal::new(path.clone());
    let mut log = IslandReplayLog::new("a".repeat(64));
    let mib = "x".repeat(1024 * 1024);
    for tick in 0..66 {
        log.record(tick, payment(mib.clone())).unwrap();
        journal.write(&log).unwrap();
    }
    assert!(std::fs::metadata(&path).unwrap().len() > MAX_REPLAY_LOG_BYTES);
    assert!(
        matches!(
            log.save(&dir.path().join("document.json")),
            Err(IslandReplayError::TooLarge { .. })
        ),
        "as one document it would have been refused"
    );
    let back = IslandReplayLog::load(&path).unwrap();
    assert_eq!(back.entries().len(), 66);

    // And a restarted island carries on from there.
    let mut journal = CommandJournal::new(path.clone());
    log.record(66, payment("after".into())).unwrap();
    journal.write(&log).unwrap();
    assert_eq!(IslandReplayLog::load(&path).unwrap().entries().len(), 67);
}

/// A power cut can stop a write part way. That command was never answered,
/// so it is dropped, and said to be.
#[test]
fn a_line_cut_short_is_dropped_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("commands.jsonl");
    let log = log_of(3);
    CommandJournal::new(path.clone()).write(&log).unwrap();
    assert!(!IslandReplayLog::load(&path).unwrap().ended_mid_write());

    let whole = std::fs::read(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() - 20]).unwrap();
    let mut back = IslandReplayLog::load(&path).unwrap();
    assert_eq!(back.entries().len(), 2);
    assert!(back.ended_mid_write());

    // The next command must not be glued to the broken end.
    back.record(9, payment("next".into())).unwrap();
    CommandJournal::new(path.clone()).write(&back).unwrap();
    same(&path, &back);
    assert!(!IslandReplayLog::load(&path).unwrap().ended_mid_write());

    // Only the unfinished newline is missing: the command is all there.
    let whole = std::fs::read(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() - 1]).unwrap();
    same(&path, &back);
}

/// Damage anywhere else is not a crash's doing and must not pass quietly.
#[test]
fn a_damaged_line_is_refused_by_number() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("commands.jsonl");
    CommandJournal::new(path.clone()).write(&log_of(2)).unwrap();
    append_raw(&path, b"{\"tick\":\n");
    let why = IslandReplayLog::load(&path).unwrap_err().to_string();
    assert!(why.contains("line 4"), "{why}");
}

#[test]
fn a_log_in_the_old_format_is_read_and_carried_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("commands.jsonl");
    log_of(2).save(&path).unwrap();
    let mut log = IslandReplayLog::load(&path).unwrap();
    assert_eq!(log.entries().len(), 2);
    // Also when somebody has put it on one line.
    std::fs::write(&path, serde_json::to_vec(&log).unwrap()).unwrap();
    same(&path, &log);

    let mut journal = CommandJournal::new(path.clone());
    log.record(5, payment("new".into())).unwrap();
    journal.write(&log).unwrap();
    same(&path, &log);
    log.record(6, payment("newer".into())).unwrap();
    journal.write(&log).unwrap();
    same(&path, &log);
}

/// Somebody moving, cutting or adding to the file while the island runs
/// must not send later commands somewhere nobody will look.
#[test]
fn a_file_changed_underneath_is_written_again_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("commands.jsonl");
    let mut journal = CommandJournal::new(path.clone());
    let mut log = log_of(2);
    journal.write(&log).unwrap();

    std::fs::rename(&path, dir.path().join("moved")).unwrap();
    log.record(2, payment("after the move".into())).unwrap();
    journal.write(&log).unwrap();
    same(&path, &log);

    append_raw(&path, b"stray");
    log.record(3, payment("after the stray".into())).unwrap();
    journal.write(&log).unwrap();
    same(&path, &log);

    let other = dir.path().join("other");
    std::fs::copy(&path, &other).unwrap();
    std::fs::rename(&other, &path).unwrap();
    log.record(4, payment("after a swap".into())).unwrap();
    journal.write(&log).unwrap();
    same(&path, &log);
}

#[test]
fn a_journal_from_a_later_format_or_a_bad_scenario_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("commands.jsonl");
    let digest = "a".repeat(64);
    std::fs::write(
        &path,
        format!("{{\"journal\":2,\"scenario_digest\":\"{digest}\"}}\n"),
    )
    .unwrap();
    assert!(matches!(
        IslandReplayLog::load(&path),
        Err(IslandReplayError::Version(2))
    ));
    std::fs::write(&path, "{\"journal\":1,\"scenario_digest\":\"A\"}\n").unwrap();
    assert!(matches!(
        IslandReplayLog::load(&path),
        Err(IslandReplayError::InvalidScenarioDigest)
    ));
    let mut journal = CommandJournal::new(dir.path().join("never"));
    assert!(journal.write(&IslandReplayLog::new("A".into())).is_err());
    assert!(!dir.path().join("never").exists());
}

#[cfg(unix)]
#[test]
fn the_journal_is_for_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("commands.jsonl");
    CommandJournal::new(path.clone()).write(&log_of(1)).unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}
