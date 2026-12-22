//! Gate 2 acceptance tests for hybrid canonical embodiment:
//! - Founders remain autonomous native humans (`CognitionProvider::Native`).
//! - External accounts enter with distinct adult biological inhabitants,
//!   never duplicating bodies or starter grants.
//! - External intentions execute through the canonical `step_on` pipeline and
//!   support deterministic replay, snapshot/restore, disconnect fallback,
//!   reconnect, revocation, mortality, and native-by-default offspring.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
use mk_core::rng::RngRegistry;
use mk_engine::humans::lifecycle::conceive_embryo;
use mk_engine::humans::reproduction::{Pregnancy, GESTATION_YEARS};
use mk_engine::humans::ActionKind;
use mk_engine::regional::commands::{Applied, CommandError, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, CognitionProvider, DisconnectFallbackPolicy, EmbodimentError,
    EmbodimentState, ExternalAccountLifecycleCommand, ExternalActionIntent,
    ExternalIntentionCommand,
};
use mk_engine::regional::life::{IslandLife, IslandLifeError, IslandLifeSnapshot};
use mk_engine::regional::replay::replay_island;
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

fn external_request(
    account_id: &str,
    name: &str,
    sex: BiologicalSex,
    age_years: f64,
    location: CreateLocation,
) -> AdmitExternalAccountRequest {
    AdmitExternalAccountRequest {
        account_id: account_id.to_string(),
        provider_kind: "external.llm-v1".to_string(),
        fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
        minor_parent_placement: None,
        human: IslandCreateHuman {
            name: name.to_string(),
            biological_sex: sex,
            birth_timestamp: "1996-05-10T04:00:00Z".to_string(),
            age_years,
            height_cm: 172.0,
            build: "average".to_string(),
            hair_color: "dark_brown".to_string(),
            eye_color: "brown".to_string(),
            skin_tone: "olive".to_string(),
            location,
            birthplace_here: true,
            birth_latitude: 0.0,
            birth_longitude: 0.0,
        },
    }
}

#[test]
fn founders_remain_native_and_two_external_agents_enter_without_duplication() {
    let mut life = island();
    let initial_count = life.humans.registry.count();
    assert!(initial_count >= 2);
    assert_eq!(life.cognition_provider("Gem-D"), CognitionProvider::Native);
    assert_eq!(life.cognition_provider("Gem-K"), CognitionProvider::Native);

    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;
    let house_space = life
        .placed
        .layout
        .spaces
        .iter()
        .find(|s| life.placed.layout.is_house_space(s.id))
        .expect("founders house space")
        .id;

    // Cannot co-opt a founder, place in the founders' house, or embody a minor.
    assert!(matches!(
        life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-steal",
                "Gem-D",
                BiologicalSex::Male,
                25.0,
                CreateLocation::EstateSpace(space),
            ),
        ))),
        Err(CommandError::Embodiment(
            EmbodimentError::ProtectedNativeInhabitant(_)
        ))
    ));
    assert!(matches!(
        life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-minor",
                "Youngling",
                BiologicalSex::Female,
                17.0,
                CreateLocation::EstateSpace(space),
            ),
        ))),
        Err(CommandError::Embodiment(
            EmbodimentError::UnderageExternalEmbodiment { .. }
        ))
    ));
    assert!(matches!(
        life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-house",
                "Intruder",
                BiologicalSex::Female,
                24.0,
                CreateLocation::EstateSpace(house_space),
            ),
        ))),
        Err(CommandError::Embodiment(EmbodimentError::Create(_)))
    ));
    assert_eq!(life.humans.registry.count(), initial_count);

    // Admit two distinct external accounts.
    let alpha = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-alpha",
                "Aria",
                BiologicalSex::Female,
                26.0,
                CreateLocation::EstateSpace(space),
            ),
        )))
        .expect("alpha admitted")
    {
        Applied::ExternalAdmitted(a) => a,
        other => panic!("unexpected outcome: {other:?}"),
    };
    let beta = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-beta",
                "Tane",
                BiologicalSex::Male,
                28.0,
                CreateLocation::EstateSpace(space),
            ),
        )))
        .expect("beta admitted")
    {
        Applied::ExternalAdmitted(b) => b,
        other => panic!("unexpected outcome: {other:?}"),
    };

    assert_ne!(alpha.created.agent_id, beta.created.agent_id);
    assert!(alpha.starter_grant_issued);
    assert!(beta.starter_grant_issued);
    assert_eq!(life.humans.registry.count(), initial_count + 2);
    assert!(life
        .materials
        .body_carbon_kg(&alpha.created.agent_id)
        .is_some());
    assert!(life
        .materials
        .body_carbon_kg(&beta.created.agent_id)
        .is_some());
    assert!(matches!(
        life.cognition_provider(&alpha.created.agent_id),
        CognitionProvider::External {
            ref account_id,
            state: EmbodimentState::ActiveConnected,
            ..
        } if account_id == "acct-alpha"
    ));
    assert!(matches!(
        life.cognition_provider(&beta.created.agent_id),
        CognitionProvider::External {
            ref account_id,
            state: EmbodimentState::ActiveConnected,
            ..
        } if account_id == "acct-beta"
    ));
    assert_eq!(life.cognition_provider("Gem-D"), CognitionProvider::Native);
    assert_eq!(life.cognition_provider("Gem-K"), CognitionProvider::Native);

    // Re-admitting the same account fails without duplicating bodies.
    assert!(matches!(
        life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-alpha",
                "AriaClone",
                BiologicalSex::Female,
                26.0,
                CreateLocation::EstateSpace(space),
            ),
        ))),
        Err(CommandError::Embodiment(EmbodimentError::DuplicateAccount(
            _
        )))
    ));
    assert_eq!(life.humans.registry.count(), initial_count + 2);

    life.advance(3 * STEP).expect("mixed population advances");
    assert_eq!(life.cognition_provider("Gem-D"), CognitionProvider::Native);
    assert_eq!(life.cognition_provider("Gem-K"), CognitionProvider::Native);
}

#[test]
fn external_intentions_and_disconnect_reconnect_preserve_identity_and_determinism() {
    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    let admitted = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-alpha",
                "Aria",
                BiologicalSex::Female,
                26.0,
                CreateLocation::EstateSpace(space),
            ),
        )))
        .expect("alpha admitted")
    {
        Applied::ExternalAdmitted(a) => a,
        _ => panic!("expected ExternalAdmitted"),
    };
    let inhabitant_id = admitted.created.agent_id;

    // Queue an intention and step once; intention executes and is consumed.
    life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
        account_id: "acct-alpha".to_string(),
        command_id: "cmd-1".to_string(),
        intent: ExternalActionIntent::Gather,
        intensity: 0.75,
    }))
    .expect("intention queued");

    // Duplicate command_id is rejected idempotently.
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct-alpha".to_string(),
            command_id: "cmd-1".to_string(),
            intent: ExternalActionIntent::Gather,
            intensity: 0.75,
        })),
        Err(CommandError::Embodiment(
            EmbodimentError::DuplicateCommandId { .. }
        ))
    ));

    life.advance(STEP).expect("step executes queued intention");
    let human = life
        .humans
        .registry
        .get_human(&inhabitant_id)
        .expect("inhabitant exists");
    assert_eq!(human.economy_action.kind, ActionKind::Gather);
    assert!(life
        .embodiments
        .binding_by_account("acct-alpha")
        .unwrap()
        .pending_intention
        .is_none());

    let admitted_tick = life
        .embodiments
        .binding_by_account("acct-alpha")
        .unwrap()
        .admitted_tick;
    let request = |id: &str, action: &str, tick: u64| {
        IslandCommand::ExternalAccountLifecycle(
            serde_json::from_value(serde_json::json!({
                "Participant": {
                    "account_id":"acct-alpha", "inhabitant_id":inhabitant_id,
                    "admitted_tick":tick, "command_id":id, "action":action
                }
            }))
            .expect("participant lifecycle wire format"),
        )
    };
    let before = life.state_digest();
    assert!(life
        .apply_command(request("leave", "Disconnect", admitted_tick + 1))
        .is_err());
    assert!(matches!(
        life.apply_command(request("cmd-1", "Disconnect", admitted_tick)),
        Err(CommandError::Embodiment(
            EmbodimentError::DuplicateCommandId { .. }
        ))
    ));
    assert_eq!(life.state_digest(), before);
    life.apply_command(request("leave", "Disconnect", admitted_tick))
        .expect("disconnect succeeds");
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct-alpha".to_string(),
            command_id: "cmd-while-disconnected".to_string(),
            intent: ExternalActionIntent::Explore,
            intensity: 0.5,
        })),
        Err(CommandError::Embodiment(
            EmbodimentError::AccountNotConnected { .. }
        ))
    ));
    let count_before_disconnect_steps = life.humans.registry.count();
    life.advance(5 * STEP)
        .expect("world continues ticking while external agent is disconnected");

    // Reconnect: same inhabitant, same body count, no duplicate grant, new commands work.
    life.apply_command(request("return", "Reconnect", admitted_tick))
        .expect("reconnect succeeds");
    assert_eq!(life.humans.registry.count(), count_before_disconnect_steps);
    assert_eq!(
        life.embodiments
            .binding_by_account("acct-alpha")
            .unwrap()
            .inhabitant_id,
        inhabitant_id
    );
    life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
        account_id: "acct-alpha".to_string(),
        command_id: "cmd-2".to_string(),
        intent: ExternalActionIntent::Explore,
        intensity: 0.6,
    }))
    .expect("intention after reconnect succeeds");
    life.advance(STEP).expect("step after reconnect");

    let history = mk_engine::regional::provenance::export_causal_provenance(life.replay_log());
    for id in ["leave", "return"] {
        let mut events = history
            .iter()
            .filter(|e| e.command_id.as_deref() == Some(id));
        let event = events.next().expect("accepted transition in provenance");
        assert_eq!(event.account_id.as_deref(), Some("acct-alpha"));
        assert_eq!(event.inhabitant_id.as_deref(), Some(inhabitant_id.as_str()));
        assert!(events.next().is_none());
    }

    // Deterministic replay without external model calls reproduces exact digest.
    let expected_digest = life.state_digest();
    let replayed =
        replay_island(canon(), scenario(), life.replay_log(), life.tick).expect("replay succeeds");
    assert_eq!(replayed.state_digest(), expected_digest);

    // Snapshot round-trip preserves exact digest, and tampered snapshots fail closed.
    let snap = life.snapshot();
    let mut restored = IslandLife::restore(canon(), snap.clone()).expect("snapshot restores");
    assert_eq!(restored.state_digest(), expected_digest);

    for action in ["Disconnect", "Revoke"] {
        assert!(matches!(
            restored.apply_command(request("leave", action, admitted_tick)),
            Err(CommandError::Embodiment(
                EmbodimentError::DuplicateCommandId { .. }
            ))
        ));
        assert_eq!(restored.state_digest(), expected_digest);
    }

    let mut tampered = snap;
    tampered
        .embodiments
        .by_inhabitant
        .insert("Gem-D".to_string(), "acct-alpha".to_string());
    assert!(matches!(
        IslandLife::restore(canon(), tampered),
        Err(IslandLifeError::Embodiment(_))
    ));
}

#[test]
fn revocation_mortality_and_independent_native_offspring() {
    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    let mother_admitted = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-mother",
                "Hina",
                BiologicalSex::Female,
                25.0,
                CreateLocation::EstateSpace(space),
            ),
        )))
        .expect("mother admitted")
    {
        Applied::ExternalAdmitted(a) => a,
        _ => panic!("expected ExternalAdmitted"),
    };
    let father_admitted = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-father",
                "Rangi",
                BiologicalSex::Male,
                27.0,
                CreateLocation::EstateSpace(space),
            ),
        )))
        .expect("father admitted")
    {
        Applied::ExternalAdmitted(a) => a,
        _ => panic!("expected ExternalAdmitted"),
    };
    let mortal_admitted = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-mortal",
                "Koro",
                BiologicalSex::Male,
                60.0,
                CreateLocation::EstateSpace(space),
            ),
        )))
        .expect("mortal admitted")
    {
        Applied::ExternalAdmitted(a) => a,
        _ => panic!("expected ExternalAdmitted"),
    };

    // Revocation stops external control without deleting the living human.
    life.apply_command(IslandCommand::ExternalAccountLifecycle(
        ExternalAccountLifecycleCommand::Revoke {
            account_id: "acct-father".to_string(),
        },
    ))
    .expect("revocation succeeds");
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct-father".to_string(),
            command_id: "cmd-revoked".to_string(),
            intent: ExternalActionIntent::Explore,
            intensity: 0.5,
        })),
        Err(CommandError::Embodiment(EmbodimentError::AccountRevoked(_)))
    ));
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalAccountLifecycle(
            ExternalAccountLifecycleCommand::Reconnect {
                account_id: "acct-father".to_string(),
            },
        )),
        Err(CommandError::Embodiment(EmbodimentError::AccountRevoked(_)))
    ));
    assert!(life
        .humans
        .registry
        .get_human(&father_admitted.created.agent_id)
        .is_some());

    // Canonical birth from externally embodied parents yields a Native offspring.
    let mother_id = mother_admitted.created.agent_id.clone();
    let father_id = father_admitted.created.agent_id.clone();
    let rng = RngRegistry::new([9; 32]);
    let embryo = {
        let mother = life.humans.registry.get_human(&mother_id).unwrap();
        let father = life.humans.registry.get_human(&father_id).unwrap();
        conceive_embryo(mother, father, &rng, life.tick).expect("canonical embryo conceived")
    };
    let child_id = embryo.agent_id().to_string();
    {
        let mother = life.humans.registry.get_human_mut(&mother_id).unwrap();
        mother.reproduction.pregnancy = Some(Pregnancy {
            father_id: father_id.clone(),
            conceived_tick: life.tick,
            gestation_years: GESTATION_YEARS,
            embryo: Box::new(embryo),
        });
    }

    // Biological death transitions binding to Deceased and rejects future intentions.
    {
        let mortal = life
            .humans
            .registry
            .get_human_mut(&mortal_admitted.created.agent_id)
            .unwrap();
        mortal.profile.status = HumanStatus::Dead;
        mortal.death_reason = Some("natural".to_string());
    }

    life.advance(STEP).expect("birth delivery and burial step");

    // Verify offspring is alive, adopted in MaterialLedger, has lineage, and is Native.
    let child = life
        .humans
        .registry
        .get_human(&child_id)
        .expect("newborn delivered into registry");
    assert!(matches!(child.profile.status, HumanStatus::Alive));
    assert!(life.materials.is_registered(&child_id));
    assert_eq!(
        life.cognition_provider(&child_id),
        CognitionProvider::Native
    );
    let schema = child
        .profile
        .canonical_schema
        .as_ref()
        .expect("newborn has canonical schema");
    let birth_rec = schema
        .reproductive_systems
        .genetics_system
        .birth_records
        .last()
        .expect("newborn has birth record");
    assert_eq!(birth_rec.mother_id, mother_id);
    assert_eq!(birth_rec.father_id, father_id);

    // Verify deceased embodiment state and burial.
    assert!(matches!(
        life.embodiments
            .binding_by_account("acct-mortal")
            .unwrap()
            .state,
        EmbodimentState::Deceased { .. }
    ));
    assert!(!life
        .materials
        .is_registered(&mortal_admitted.created.agent_id));
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct-mortal".to_string(),
            command_id: "cmd-after-death".to_string(),
            intent: ExternalActionIntent::Idle,
            intensity: 0.0,
        })),
        Err(CommandError::Embodiment(
            EmbodimentError::InhabitantDeceased(_)
        ))
    ));
}

#[test]
fn native_only_island_digest_is_unchanged_when_no_embodiments_exist() {
    let mut a = island();
    let mut b = island();
    assert!(a.embodiments.is_empty());
    a.advance(3 * STEP).unwrap();
    b.advance(3 * STEP).unwrap();
    assert_eq!(a.state_digest(), b.state_digest());
}

#[test]
fn case_insensitive_founder_and_native_name_protection_rejects_external_takeover() {
    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    for founder_variant in ["gem-d", "GEM-K", "  Gem-D  "] {
        assert!(matches!(
            life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
                external_request(
                    "acct-founder-takeover",
                    founder_variant,
                    BiologicalSex::Male,
                    25.0,
                    CreateLocation::EstateSpace(space),
                ),
            ))),
            Err(CommandError::Embodiment(
                EmbodimentError::ProtectedNativeInhabitant(_)
            ))
        ));
    }

    // Create a non-founder Native human and verify external admission cannot collide with them.
    let native_req = IslandCreateHuman {
        name: "Tui".to_string(),
        biological_sex: BiologicalSex::Female,
        birth_timestamp: "1998-03-14T00:00:00Z".to_string(),
        age_years: 24.0,
        height_cm: 168.0,
        build: "average".to_string(),
        hair_color: "black".to_string(),
        eye_color: "brown".to_string(),
        skin_tone: "olive".to_string(),
        location: CreateLocation::EstateSpace(space),
        birthplace_here: true,
        birth_latitude: 0.0,
        birth_longitude: 0.0,
    };
    let created = match life
        .apply_command(IslandCommand::CreateHuman(Box::new(native_req)))
        .expect("native human created")
    {
        Applied::Created(c) => c,
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert_eq!(
        life.cognition_provider(&created.agent_id),
        CognitionProvider::Native
    );

    assert!(matches!(
        life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                "acct-native-collide",
                "tui",
                BiologicalSex::Female,
                24.0,
                CreateLocation::EstateSpace(space),
            ),
        ))),
        Err(CommandError::Embodiment(
            EmbodimentError::ProtectedNativeInhabitant(_)
        ))
    ));
}

#[test]
fn safe_survival_is_speed_independent_and_keeps_revoked_body_alive() {
    let mut single_steps = island();
    let space = single_steps
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    let admit = IslandCommand::AdmitExternalAccount(Box::new(external_request(
        "acct-speed",
        "Mako",
        BiologicalSex::Male,
        28.0,
        CreateLocation::EstateSpace(space),
    )));
    let mako_id = match single_steps.apply_command(admit.clone()).unwrap() {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
        _ => panic!("expected ExternalAdmitted"),
    };

    let mut batched = island();
    batched.apply_command(admit).unwrap();

    // ActiveConnected with no queued intention falls back to SafeSurvival deterministically
    // regardless of whether advance is called in 10x1-tick or 1x10-tick chunks.
    for _ in 0..10 {
        single_steps.advance(STEP).unwrap();
    }
    batched.advance(10 * STEP).unwrap();
    assert_eq!(single_steps.state_digest(), batched.state_digest());

    // Revoking keeps Mako alive under SafeSurvival while blocking reconnects and intentions.
    single_steps
        .apply_command(IslandCommand::ExternalAccountLifecycle(
            ExternalAccountLifecycleCommand::Revoke {
                account_id: "acct-speed".to_string(),
            },
        ))
        .unwrap();
    single_steps.advance(5 * STEP).unwrap();
    let mako = single_steps
        .humans
        .registry
        .get_human(&mako_id)
        .expect("revoked human remains alive");
    assert!(matches!(mako.profile.status, HumanStatus::Alive));
}

#[test]
fn corrupt_embodiment_snapshots_and_secret_free_logs_are_enforced() {
    use mk_engine::regional::embodiment::{QueuedExternalIntention, MAX_RECENT_COMMAND_IDS};

    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;
    life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(
        external_request(
            "acct-snap",
            "Ngaio",
            BiologicalSex::Female,
            25.0,
            CreateLocation::EstateSpace(space),
        ),
    )))
    .unwrap();
    life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
        account_id: "acct-snap".to_string(),
        command_id: "cmd-snap-1".to_string(),
        intent: ExternalActionIntent::Explore,
        intensity: 0.5,
    }))
    .unwrap();
    life.advance(STEP).unwrap();

    let snap = life.snapshot();

    // 1. Oversized recent_command_ids fails closed.
    let mut oversized = snap.clone();
    {
        let binding = oversized
            .embodiments
            .by_account
            .get_mut("acct-snap")
            .unwrap();
        binding.recent_command_ids.clear();
        for i in 0..=MAX_RECENT_COMMAND_IDS {
            binding.recent_command_ids.push_back(format!("cmd-{i}"));
        }
    }
    assert!(matches!(
        IslandLife::restore(canon(), oversized),
        Err(IslandLifeError::Embodiment(
            EmbodimentError::CorruptSnapshot(_)
        ))
    ));

    // 2. Duplicate recent_command_ids fails closed.
    let mut dup_cmds = snap.clone();
    {
        let binding = dup_cmds
            .embodiments
            .by_account
            .get_mut("acct-snap")
            .unwrap();
        binding.recent_command_ids.clear();
        binding.recent_command_ids.push_back("dup-1".to_string());
        binding.recent_command_ids.push_back("dup-1".to_string());
    }
    assert!(matches!(
        IslandLife::restore(canon(), dup_cmds),
        Err(IslandLifeError::Embodiment(
            EmbodimentError::CorruptSnapshot(_)
        ))
    ));

    // 3. Inactive binding carrying a pending intention fails closed.
    let mut inactive_pending = snap.clone();
    {
        let binding = inactive_pending
            .embodiments
            .by_account
            .get_mut("acct-snap")
            .unwrap();
        binding.state = EmbodimentState::ActiveDisconnected;
        binding.pending_intention = Some(QueuedExternalIntention {
            command_id: "cmd-stale".to_string(),
            submitted_tick: 1,
            intent: ExternalActionIntent::Idle,
            intensity: 0.0,
        });
    }
    assert!(matches!(
        IslandLife::restore(canon(), inactive_pending),
        Err(IslandLifeError::Embodiment(
            EmbodimentError::CorruptSnapshot(_)
        ))
    ));

    // 4. Serialized snapshot and replay log contain no secret/token fields.
    let snap_json = serde_json::to_string(&snap).unwrap();
    let log_json = serde_json::to_string(life.replay_log()).unwrap();
    for forbidden in ["token_hash", "secret_storage_key", "Bearer "] {
        assert!(!snap_json.contains(forbidden));
        assert!(!log_json.contains(forbidden));
    }
}
