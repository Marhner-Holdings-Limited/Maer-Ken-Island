use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::BiologicalSex;
use mk_core::rng::RngRegistry;
use mk_engine::humans::autonomy::{age_substitute, ADULT_CONSENT_AGE_YEARS};
use mk_engine::humans::lifecycle::attempt_conception;
use mk_engine::humans::{ActionKind, HumanBeing};
use mk_engine::regional::actions::{
    ExternalTimedActionCommand, NativeTimedActionCommand, TimedActionError, TimedActionRequest,
};
use mk_engine::regional::commands::{Applied, CommandError, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, DisconnectFallbackPolicy, MinorParentPlacement,
    ParentingConsentCommand, MINIMUM_ADULT_CONSENT_AGE_YEARS,
};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::society::{
    ExternalSocietyCommand, NativeSocietyCommand, SocietyAction, SocietyError,
};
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

#[test]
fn intimacy_and_conception_are_blocked_under_18_for_native_and_external() {
    assert_eq!(ADULT_CONSENT_AGE_YEARS, 18.0);
    assert_eq!(MINIMUM_ADULT_CONSENT_AGE_YEARS, 18.0);
    assert_eq!(
        age_substitute(ActionKind::Intimacy, 17.99),
        Some(ActionKind::SocialApproach)
    );
    assert_eq!(age_substitute(ActionKind::Intimacy, 18.0), None);

    let mut mother = HumanBeing::new("minor-f".to_string(), BiologicalSex::Female);
    mother.development.age_years = 17.5;
    mother.reproduction.fertility_level = 1.0;

    let mut father = HumanBeing::new("adult-m".to_string(), BiologicalSex::Male);
    father.development.age_years = 24.0;
    father.reproduction.fertility_level = 1.0;

    let rng = RngRegistry::new([7u8; 32]);
    for tick in 0..20 {
        assert!(!attempt_conception(&mut mother, &father, 1.0, &rng, tick));
        assert!(mother.reproduction.pregnancy.is_none());
    }

    // Also block when father is under 18.0 and mother is adult.
    mother.development.age_years = 24.0;
    father.development.age_years = 17.9;
    for tick in 0..20 {
        assert!(!attempt_conception(&mut mother, &father, 1.0, &rng, tick));
        assert!(mother.reproduction.pregnancy.is_none());
    }
}

#[test]
fn adult_only_society_contracts_and_enterprise_shifts_reject_native_and_external_minors() {
    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    // Admit a 35-year-old native human who consents to parent a 17.0-year-old external minor.
    let elder_req = IslandCreateHuman {
        name: "Kaitiaki".to_string(),
        biological_sex: BiologicalSex::Female,
        birth_timestamp: "1990-01-01T00:00:00Z".to_string(),
        age_years: 35.0,
        height_cm: 170.0,
        build: "average".to_string(),
        hair_color: "black".to_string(),
        eye_color: "brown".to_string(),
        skin_tone: "medium".to_string(),
        location: CreateLocation::EstateSpace(space),
        birthplace_here: true,
        birth_latitude: 0.0,
        birth_longitude: 0.0,
    };
    let elder_id = match life
        .apply_command(IslandCommand::CreateHuman(Box::new(elder_req)))
        .unwrap()
    {
        Applied::Created(c) => c.agent_id,
        _ => panic!("expected Created"),
    };
    life.apply_command(IslandCommand::SetParentingConsent(
        ParentingConsentCommand {
            inhabitant_id: elder_id.clone(),
            consenting: true,
        },
    ))
    .unwrap();

    // Also create a native minor (age 16.0).
    let native_minor_req = IslandCreateHuman {
        name: "NativeMinor".to_string(),
        biological_sex: BiologicalSex::Male,
        birth_timestamp: "2010-01-01T00:00:00Z".to_string(),
        age_years: 16.0,
        height_cm: 168.0,
        build: "average".to_string(),
        hair_color: "black".to_string(),
        eye_color: "brown".to_string(),
        skin_tone: "medium".to_string(),
        location: CreateLocation::EstateSpace(space),
        birthplace_here: true,
        birth_latitude: 0.0,
        birth_longitude: 0.0,
    };
    let native_minor_id = match life
        .apply_command(IslandCommand::CreateHuman(Box::new(native_minor_req)))
        .unwrap()
    {
        Applied::Created(c) => c.agent_id,
        _ => panic!("expected Created"),
    };

    // Admit an external minor (age 17.99).
    let ext_minor_id = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            AdmitExternalAccountRequest {
                account_id: "acct-minor-17".to_string(),
                provider_kind: "external.llm-v1".to_string(),
                fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
                minor_parent_placement: Some(MinorParentPlacement {
                    parent_ids: vec![elder_id.clone()],
                }),
                human: IslandCreateHuman {
                    name: "ExtMinor".to_string(),
                    biological_sex: BiologicalSex::Female,
                    birth_timestamp: "2008-01-01T00:00:00Z".to_string(),
                    age_years: 17.99,
                    height_cm: 165.0,
                    build: "average".to_string(),
                    hair_color: "brown".to_string(),
                    eye_color: "brown".to_string(),
                    skin_tone: "medium".to_string(),
                    location: CreateLocation::EstateSpace(space),
                    birthplace_here: true,
                    birth_latitude: 0.0,
                    birth_longitude: 0.0,
                },
            },
        )))
        .unwrap()
    {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
        _ => panic!("expected ExternalAdmitted"),
    };

    // Register an enterprise as adult Gem-D so OfferEmployment / WorkEnterpriseShift can be tested.
    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::RegisterEnterprise {
            name: "Foundry".to_string(),
            initial_capital_cents: 1_000,
        },
    }))
    .unwrap();

    // Adult-to-minor allowance transfer is allowed, while minor-initiated contracts fail.
    assert!(matches!(
        life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
            inhabitant_id: "Gem-D".to_string(),
            action: SocietyAction::TransferMoney {
                to_inhabitant_id: ext_minor_id.clone(),
                cents: 500,
                memo: "allowance".to_string(),
            },
        })),
        Ok(Applied::SocietyApplied(_))
    ));

    // Adult offering employment to a minor fails with MinorContractForbidden.
    assert!(matches!(
        life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
            inhabitant_id: "Gem-D".to_string(),
            action: SocietyAction::OfferEmployment {
                offer_id: "offer-minor".to_string(),
                enterprise: "Foundry".to_string(),
                candidate_id: ext_minor_id.clone(),
                hourly_cents: 2_500,
                admin: false,
            },
        })),
        Err(CommandError::Society(
            SocietyError::MinorContractForbidden { .. }
        ))
    ));

    // Native minor contracts fail with MinorContractForbidden.
    for action in [
        SocietyAction::TransferMoney {
            to_inhabitant_id: "Gem-D".to_string(),
            cents: 10,
            memo: "blocked".to_string(),
        },
        SocietyAction::PostJobContract {
            job_id: "job-minor".to_string(),
            reward_cents: 100,
            description: "blocked".to_string(),
        },
        SocietyAction::RegisterEnterprise {
            name: "MinorCo".to_string(),
            initial_capital_cents: 500,
        },
    ] {
        assert!(matches!(
            life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
                inhabitant_id: native_minor_id.clone(),
                action,
            })),
            Err(CommandError::Society(
                SocietyError::MinorContractForbidden { .. }
            ))
        ));
    }

    // External minor contracts fail with MinorContractForbidden.
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalSocietyAction(
            ExternalSocietyCommand {
                account_id: "acct-minor-17".to_string(),
                command_id: "cmd-minor-transfer".to_string(),
                action: SocietyAction::TransferMoney {
                    to_inhabitant_id: "Gem-D".to_string(),
                    cents: 10,
                    memo: "blocked".to_string(),
                },
            },
        )),
        Err(CommandError::Society(
            SocietyError::MinorContractForbidden { .. }
        ))
    ));

    // WorkEnterpriseShift is blocked for both native and external minors.
    assert!(matches!(
        life.apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
            inhabitant_id: native_minor_id,
            request: TimedActionRequest::WorkEnterpriseShift {
                enterprise: "Foundry".to_string(),
                hours: 1.0,
            },
        })),
        Err(CommandError::TimedAction(
            TimedActionError::MinorContractForbidden { .. }
        ))
    ));
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalTimedAction(
            ExternalTimedActionCommand {
                account_id: "acct-minor-17".to_string(),
                command_id: "cmd-minor-shift".to_string(),
                request: TimedActionRequest::WorkEnterpriseShift {
                    enterprise: "Foundry".to_string(),
                    hours: 1.0,
                },
            },
        )),
        Err(CommandError::TimedAction(
            TimedActionError::MinorContractForbidden { .. }
        ))
    ));

    // Once the 17.99-year-old external minor ages across 18.0, adult contracts unlock.
    for _ in 0..6_000 {
        life.advance(STEP).unwrap();
        if life
            .humans
            .registry
            .get_human(&ext_minor_id)
            .is_some_and(|h| h.development.age_years >= 18.0)
        {
            break;
        }
    }
    assert!(
        life.humans
            .registry
            .get_human(&ext_minor_id)
            .unwrap()
            .development
            .age_years
            >= 18.0
    );
    assert!(matches!(
        life.apply_command(IslandCommand::ExternalSocietyAction(
            ExternalSocietyCommand {
                account_id: "acct-minor-17".to_string(),
                command_id: "cmd-adult-transfer".to_string(),
                action: SocietyAction::TransferMoney {
                    to_inhabitant_id: "Gem-D".to_string(),
                    cents: 100,
                    memo: "now-adult".to_string(),
                },
            },
        )),
        Ok(Applied::SocietyApplied(_))
    ));
}
