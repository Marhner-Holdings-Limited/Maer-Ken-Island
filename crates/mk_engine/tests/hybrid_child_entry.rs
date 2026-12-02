use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
use mk_engine::regional::commands::{Applied, CommandError, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, CognitionProvider, DisconnectFallbackPolicy, EmbodimentError,
    EmbodimentState, MinorParentPlacement, ParentingConsentCommand,
};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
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

fn make_request(
    account_id: &str,
    name: &str,
    sex: BiologicalSex,
    age_years: f64,
    height_cm: f64,
    location: CreateLocation,
    minor_parent_placement: Option<MinorParentPlacement>,
) -> AdmitExternalAccountRequest {
    AdmitExternalAccountRequest {
        account_id: account_id.to_string(),
        provider_kind: "external.llm-v1".to_string(),
        fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
        minor_parent_placement,
        human: IslandCreateHuman {
            name: name.to_string(),
            biological_sex: sex,
            birth_timestamp: "2020-01-01T00:00:00Z".to_string(),
            age_years,
            height_cm,
            build: "average".to_string(),
            hair_color: "black".to_string(),
            eye_color: "brown".to_string(),
            skin_tone: "medium".to_string(),
            location,
            birthplace_here: true,
            birth_latitude: 0.0,
            birth_longitude: 0.0,
        },
    }
}

#[test]
fn child_to_adult_external_entry_requires_consenting_eligible_parents_for_minors() {
    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    // 1. Minor without minor_parent_placement fails closed with UnderageExternalEmbodiment.
    assert!(matches!(
        life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(make_request(
            "acct-no-parents",
            "Koa",
            BiologicalSex::Male,
            8.0,
            125.0,
            CreateLocation::EstateSpace(space),
            None,
        )))),
        Err(CommandError::Embodiment(
            EmbodimentError::UnderageExternalEmbodiment { .. }
        ))
    ));

    // 2. Minor with non-consenting founders fails closed with IneligibleOrNonConsentingParent.
    assert!(matches!(
        life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(make_request(
            "acct-no-consent",
            "Koa",
            BiologicalSex::Male,
            8.0,
            125.0,
            CreateLocation::EstateSpace(space),
            Some(MinorParentPlacement {
                parent_ids: vec!["Gem-D".to_string(), "Gem-K".to_string()],
            }),
        )))),
        Err(CommandError::Embodiment(
            EmbodimentError::IneligibleOrNonConsentingParent { .. }
        ))
    ));

    // 3. Record explicit parenting consent for Gem-D and Gem-K.
    for founder in ["Gem-D", "Gem-K"] {
        assert!(matches!(
            life.apply_command(IslandCommand::SetParentingConsent(ParentingConsentCommand {
                inhabitant_id: founder.to_string(),
                consenting: true,
            })),
            Ok(Applied::ParentingConsentUpdated(out)) if out.consenting
        ));
    }

    // 4. Adolescent age 15.0 with ~25-year-old founders fails age-gap check (< 12 years).
    assert!(matches!(
        life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(make_request(
            "acct-narrow-gap",
            "Teen",
            BiologicalSex::Female,
            15.0,
            160.0,
            CreateLocation::EstateSpace(space),
            Some(MinorParentPlacement {
                parent_ids: vec!["Gem-D".to_string()],
            }),
        )))),
        Err(CommandError::Embodiment(
            EmbodimentError::IneligibleOrNonConsentingParent { .. }
        ))
    ));

    // 5. Newborn/infant (age 0.0, height 49.5 cm) & child (age 8.0) succeed with consenting founders.
    let baby = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(make_request(
            "acct-baby",
            "Piko",
            BiologicalSex::Female,
            0.0,
            49.5,
            CreateLocation::EstateSpace(space),
            Some(MinorParentPlacement {
                parent_ids: vec!["Gem-D".to_string(), "Gem-K".to_string()],
            }),
        ))))
        .expect("newborn minor admitted")
    {
        Applied::ExternalAdmitted(a) => a,
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert_eq!(
        life.cognition_provider(&baby.created.agent_id),
        CognitionProvider::External {
            account_id: "acct-baby".to_string(),
            state: EmbodimentState::ActiveConnected,
            fallback: DisconnectFallbackPolicy::SafeSurvival,
        }
    );
    let baby_human = life
        .humans
        .registry
        .get_human(&baby.created.agent_id)
        .expect("baby exists");
    assert_eq!(
        baby_human.parent_agent_ids(),
        Some(("Gem-D".to_string(), "Gem-K".to_string()))
    );
    let gem_d_pos = life.humans.registry.get_human("Gem-D").unwrap().position;
    assert_eq!(baby_human.position, gem_d_pos);

    // 6. Native-name collision is still rejected for minor entry.
    assert!(matches!(
        life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(make_request(
            "acct-takeover",
            "gem-d",
            BiologicalSex::Male,
            6.0,
            115.0,
            CreateLocation::EstateSpace(space),
            Some(MinorParentPlacement {
                parent_ids: vec!["Gem-K".to_string()],
            }),
        )))),
        Err(CommandError::Embodiment(
            EmbodimentError::ProtectedNativeInhabitant(_)
        ))
    ));

    // 7. Adult entry with minor_parent_placement is rejected.
    assert!(matches!(
        life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(make_request(
            "acct-adult-bad",
            "Rangi",
            BiologicalSex::Male,
            24.0,
            175.0,
            CreateLocation::EstateSpace(space),
            Some(MinorParentPlacement {
                parent_ids: vec!["Gem-D".to_string()],
            }),
        )))),
        Err(CommandError::Embodiment(EmbodimentError::InvalidField(_)))
    ));
}

#[test]
fn child_entrant_receives_caregiving_grows_and_replays_bit_identically() {
    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    life.apply_command(IslandCommand::SetParentingConsent(
        ParentingConsentCommand {
            inhabitant_id: "Gem-D".to_string(),
            consenting: true,
        },
    ))
    .unwrap();
    life.apply_command(IslandCommand::SetParentingConsent(
        ParentingConsentCommand {
            inhabitant_id: "Gem-K".to_string(),
            consenting: true,
        },
    ))
    .unwrap();

    let admitted = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(make_request(
            "acct-child",
            "Hine",
            BiologicalSex::Female,
            5.0,
            109.4,
            CreateLocation::EstateSpace(space),
            Some(MinorParentPlacement {
                parent_ids: vec!["Gem-D".to_string(), "Gem-K".to_string()],
            }),
        ))))
        .unwrap()
    {
        Applied::ExternalAdmitted(a) => a,
        _ => panic!("expected ExternalAdmitted"),
    };
    let child_id = admitted.created.agent_id;
    let initial_h = life
        .humans
        .registry
        .get_human(&child_id)
        .unwrap()
        .body
        .height_cm;
    let initial_age = life
        .humans
        .registry
        .get_human(&child_id)
        .unwrap()
        .development
        .age_years;

    for _ in 0..30 {
        life.advance(STEP).unwrap();
    }

    let child = life.humans.registry.get_human(&child_id).unwrap();
    assert!(matches!(child.profile.status, HumanStatus::Alive));
    assert!(child.development.age_years > initial_age);
    assert!(child.body.height_cm > initial_h);
    assert!(child.needs.thirst <= 0.36);
    assert!(child.needs.hunger <= 0.36);

    // Snapshot & restore validation succeeds.
    let snap = life.snapshot();
    let restored = IslandLife::restore(canon(), snap).expect("snapshot restores cleanly");
    assert_eq!(restored.state_digest(), life.state_digest());

    // Replay reproduces bit-identical digest.
    let replay =
        replay_island(canon(), scenario(), life.replay_log(), life.tick).expect("replay succeeds");
    assert_eq!(replay.state_digest(), life.state_digest());
}
