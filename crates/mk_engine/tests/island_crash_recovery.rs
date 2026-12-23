//! A crash between two saves must not lose a command the island accepted.
//!
//! The backend saves the island every so often and records every accepted
//! command as it happens. After a crash the save is older than the log, and
//! the difference is work people were told had been done.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::BiologicalSex;
use mk_engine::regional::commands::IslandCommand;
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::replay::{
    replay_island, IslandReplayError, IslandReplayLog, REPLAY_LOG_VERSION,
};
use mk_engine::regional::society::{NativeSocietyCommand, SocietyAction};
use mk_island::{IslandProfile, IslandScenario};

const STEP: u64 = 60;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"))
}

fn scenario() -> IslandScenario {
    let mut scenario =
        IslandScenario::load(&repo("fixtures/island/default_scenario.json")).expect("scenario");
    scenario.profile = IslandProfile::test_small();
    scenario.seed = [0; 32];
    scenario.seed[0] = 16;
    scenario.spin_up_years = 0;
    scenario.estate_patch.tree_cap = 50;
    scenario
}

fn island() -> IslandLife {
    static BOOTSTRAPPED: OnceLock<IslandLifeSnapshot> = OnceLock::new();
    let snapshot = BOOTSTRAPPED
        .get_or_init(|| {
            IslandLife::bootstrap(scenario(), canon())
                .expect("test island bootstraps")
                .snapshot()
        })
        .clone();
    IslandLife::restore(canon(), snapshot).expect("test island restores")
}

/// What a restarted process has: the save, read back from its file format.
fn reopened(snapshot: &IslandLifeSnapshot) -> IslandLife {
    let bytes = serde_json::to_vec(snapshot).expect("snapshot encodes");
    let snapshot = serde_json::from_slice(&bytes).expect("snapshot decodes");
    IslandLife::restore(canon(), snapshot).expect("saved island restores")
}

fn pay(life: &mut IslandLife, cents: i64) {
    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::TransferMoney {
            to_inhabitant_id: "Gem-K".to_string(),
            cents,
            memo: format!("payment {cents}"),
        },
    }))
    .expect("the payment is accepted");
}

fn arrive(life: &mut IslandLife, name: &str) {
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("a space outside the house")
        .id;
    life.apply_command(IslandCommand::CreateHuman(Box::new(IslandCreateHuman {
        name: name.to_string(),
        biological_sex: BiologicalSex::Female,
        birth_timestamp: "1996-05-10T04:00:00Z".to_string(),
        age_years: 25.0,
        height_cm: 172.0,
        build: "average".to_string(),
        hair_color: "dark_brown".to_string(),
        eye_color: "brown".to_string(),
        skin_tone: "olive".to_string(),
        location: CreateLocation::EstateSpace(space),
        birthplace_here: true,
        birth_latitude: 0.0,
        birth_longitude: 0.0,
    })))
    .expect("the arrival is accepted");
}

#[test]
fn commands_accepted_after_the_last_save_survive_a_crash() {
    let mut life = island();
    pay(&mut life, 100);
    life.advance(2 * STEP).unwrap();
    let saved = life.snapshot();

    pay(&mut life, 250);
    life.advance(STEP).unwrap();
    arrive(&mut life, "Hine");
    pay(&mut life, 75);
    let log = life.replay_log().clone();

    let mut recovered = reopened(&saved);
    assert_eq!(recovered.recover_commands(&log, 100).unwrap(), 3);
    assert_eq!(recovered.tick, life.tick);
    assert_eq!(recovered.state_digest(), life.state_digest());

    // The history is whole again too, so the next write of the log cannot
    // replace it with a shorter one, and the run still replays from its
    // scenario.
    assert_eq!(recovered.replay_log().entries().len(), 4);
    pay(&mut recovered, 10);
    recovered.advance(STEP).unwrap();
    let replayed =
        replay_island(canon(), scenario(), recovered.replay_log(), recovered.tick).unwrap();
    assert_eq!(replayed.state_digest(), recovered.state_digest());
}

/// A paused island takes commands without its clock moving, so a save can
/// fall between two commands of one tick.
#[test]
fn a_save_between_two_commands_of_one_tick_replays_only_the_second() {
    let mut life = island();
    life.advance(STEP).unwrap();
    pay(&mut life, 100);
    let saved = life.snapshot();
    pay(&mut life, 250);
    let log = life.replay_log().clone();

    let mut recovered = reopened(&saved);
    assert_eq!(recovered.recover_commands(&log, 100).unwrap(), 1);
    assert_eq!(recovered.state_digest(), life.state_digest());
}

#[test]
fn a_clean_restart_keeps_the_history_and_applies_nothing_again() {
    let mut life = island();
    pay(&mut life, 100);
    let saved = life.snapshot();
    let log = life.replay_log().clone();

    let mut recovered = reopened(&saved);
    assert_eq!(recovered.recover_commands(&log, 100).unwrap(), 0);
    assert_eq!(recovered.state_digest(), life.state_digest());
    pay(&mut recovered, 5);
    let positions: Vec<_> = recovered
        .replay_log()
        .entries()
        .iter()
        .map(|entry| (entry.tick, entry.sequence))
        .collect();
    assert_eq!(positions, [(0, 0), (0, 1)]);
}

#[test]
fn a_log_that_cannot_be_trusted_is_refused() {
    let mut life = island();
    let saved = life.snapshot();
    life.advance(5 * STEP).unwrap();
    pay(&mut life, 100);
    let log = life.replay_log().clone();

    assert!(matches!(
        reopened(&saved).recover_commands(&log, 4),
        Err(IslandReplayError::ReplayBudgetExceeded { .. })
    ));
    let foreign =
        IslandReplayLog::from_entries(REPLAY_LOG_VERSION, "a".repeat(64), log.entries().to_vec());
    assert!(matches!(
        reopened(&saved).recover_commands(&foreign, 100),
        Err(IslandReplayError::WrongScenario { .. })
    ));
    let mut twice = log.entries().to_vec();
    twice.extend_from_slice(log.entries());
    let twice =
        IslandReplayLog::from_entries(REPLAY_LOG_VERSION, log.scenario_digest.clone(), twice);
    assert!(matches!(
        reopened(&saved).recover_commands(&twice, 100),
        Err(IslandReplayError::DuplicateSequence { .. })
    ));
}

/// Saves written before the save said which commands it holds: only a
/// command at exactly the saved tick is in doubt, and doubt is refused.
#[test]
fn an_older_save_recovers_unless_a_command_could_be_applied_twice() {
    let mut life = island();
    pay(&mut life, 100);
    life.advance(STEP).unwrap();
    let mut older = life.snapshot();
    older.commands_at_tick = None;
    let mut later = reopened(&older);
    life.advance(STEP).unwrap();
    pay(&mut life, 250);
    let log = life.replay_log().clone();
    assert_eq!(later.recover_commands(&log, 100).unwrap(), 1);
    assert_eq!(later.state_digest(), life.state_digest());

    let mut in_doubt = life.snapshot();
    in_doubt.commands_at_tick = None;
    assert!(matches!(
        reopened(&in_doubt).recover_commands(&log, 100),
        Err(IslandReplayError::AmbiguousSave { .. })
    ));
}
