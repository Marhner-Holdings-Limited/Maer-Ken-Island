//! Gate 5 acceptance tests for hybrid social lifecycle & lineage (`SOCL-01`..`SOCL-05`):
//! - Uniform courtship, reciprocal adult consent, refusal, and withdrawal across
//!   all 3 pairings (`native–native`, `native–external`, `external–external`).
//! - Strict `MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0` gate on both parties and
//!   fail-closed snapshot validation on underage or corrupted pairings.
//! - Canonical conception via `attempt_conception` (zero instant-spawn
//!   shortcuts, 268-day gestation, heredity, persistent `BirthRecordSchema`)
//!   with naturally born offspring defaulting to `CognitionProvider::Native` and
//!   zero inherited external accounts/credentials.
//! - Canonical `DeceasedEstateHold` settlement to living spouse/offspring heirs
//!   or `Holder::Bank` / common estate if heirless, explicitly preventing
//!   transfer to a returning AI account's new body.
//! - Deterministic `replay_island` equivalence and unchanged `state_digest()` on
//!   untouched native-only islands.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
use mk_engine::humans::lifecycle::is_fertile;
use mk_engine::humans::reproduction::GESTATION_YEARS;
use mk_engine::regional::actions::{ExternalTimedActionCommand, TimedActionRequest};
use mk_engine::regional::commands::{Applied, CommandError, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, CognitionProvider, DisconnectFallbackPolicy, EmbodimentState,
    MinorParentPlacement, ParentingConsentCommand, MINIMUM_ADULT_CONSENT_AGE_YEARS,
};
use mk_engine::regional::geophysics::is_buildable_cell;
use mk_engine::regional::life::{IslandLife, IslandLifeError, IslandLifeSnapshot};
use mk_engine::regional::materials::Material;
use mk_engine::regional::replay::replay_island;
use mk_engine::regional::social_lifecycle::{
    ConsentState, CourtshipRecord, PairingKind, SocialLifecycleCommand, SocialLifecycleError,
    CO_LOCATION_MAX_GRID_DISTANCE,
};
use mk_engine::regional::society::{
    GatewayReconciliationImport, ReconciledCitizenBalance, ReconciledParcelClaim,
};
use mk_island::{DomainLevel, IslandProfile, IslandScenario};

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

fn human_request(
    name: &str,
    sex: BiologicalSex,
    age_years: f64,
    height_cm: f64,
    location: CreateLocation,
) -> IslandCreateHuman {
    IslandCreateHuman {
        name: name.to_string(),
        biological_sex: sex,
        birth_timestamp: "1996-05-10T04:00:00Z".to_string(),
        age_years,
        height_cm,
        build: "average".to_string(),
        hair_color: "dark_brown".to_string(),
        eye_color: "brown".to_string(),
        skin_tone: "olive".to_string(),
        location,
        birthplace_here: true,
        birth_latitude: 0.0,
        birth_longitude: 0.0,
    }
}

fn admit_external(
    life: &mut IslandLife,
    account_id: &str,
    name: &str,
    sex: BiologicalSex,
    age_years: f64,
    location: CreateLocation,
) -> String {
    let req = AdmitExternalAccountRequest {
        account_id: account_id.to_string(),
        provider_kind: "external.llm-v1".to_string(),
        fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
        minor_parent_placement: None,
        human: human_request(name, sex, age_years, 172.0, location),
    };
    match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(req)))
        .expect("external inhabitant admitted")
    {
        Applied::ExternalAdmitted(admitted) => admitted.created.agent_id,
        other => panic!("unexpected Applied variant: {other:?}"),
    }
}

fn create_native(
    life: &mut IslandLife,
    name: &str,
    sex: BiologicalSex,
    age_years: f64,
    location: CreateLocation,
) -> String {
    let req = human_request(name, sex, age_years, 170.0, location);
    match life
        .apply_command(IslandCommand::CreateHuman(Box::new(req)))
        .expect("native inhabitant created")
    {
        Applied::Created(created) => created.agent_id,
        other => panic!("unexpected Applied variant: {other:?}"),
    }
}

fn ensure_fertile_adult(life: &mut IslandLife, id: &str) {
    let human = life
        .humans
        .registry
        .get_human_mut(id)
        .expect("adult exists");
    if !is_fertile(human) {
        if let Some(schema) = human.profile.canonical_schema.as_mut() {
            schema
                .reproductive_systems
                .reproduction_system
                .fertility_level = 0.85;
        }
    }
}

fn move_actor_to_cell(life: &mut IslandLife, actor_id: &str, cell: (usize, usize)) {
    let h = life
        .humans
        .registry
        .get_human_mut(actor_id)
        .expect("human exists");
    h.position.row = cell.0 as i32;
    h.position.col = cell.1 as i32;
}

fn find_unowned_buildable_cell(life: &IslandLife) -> (usize, usize) {
    let mask = &life.physical.geophysics.land_mask;
    let elev = &life.physical.geophysics.elevation_m;
    let cell_m = life.domain.cell_size_m(DomainLevel::Medium);
    for r in 0..mask.nlat() {
        for c in 0..mask.nlon() {
            if is_buildable_cell(elev, mask, cell_m, r, c)
                && (r.abs_diff(life.placed.location.0) > 2
                    || c.abs_diff(life.placed.location.1) > 2)
                && life.town_cell != Some((r, c))
                && !life.society.parcels.contains_key(&(r, c))
            {
                return (r, c);
            }
        }
    }
    panic!("expected at least one claimable buildable land cell outside estate/town");
}

fn find_forested_cell(life: &IslandLife) -> (usize, usize) {
    let mask = &life.physical.geophysics.land_mask;
    for r in 0..mask.nlat() {
        for c in 0..mask.nlon() {
            if *mask.get(r, c) && *life.ecology.biomass_kgc_m2.get(r, c) > 0.5 {
                return (r, c);
            }
        }
    }
    panic!("expected at least one forested cell");
}

fn find_distant_land_cell(
    life: &IslandLife,
    from: (usize, usize),
    min_dist: usize,
) -> (usize, usize) {
    let mask = &life.physical.geophysics.land_mask;
    for r in 0..mask.nlat() {
        for c in 0..mask.nlon() {
            if *mask.get(r, c) && r.abs_diff(from.0) + c.abs_diff(from.1) >= min_dist {
                return (r, c);
            }
        }
    }
    panic!("expected a land cell at distance >= {min_dist}");
}

fn advance_until_idle(life: &mut IslandLife, actor: &str, max_ticks: usize) {
    for _ in 0..max_ticks {
        if !life.actions.has_active(actor) {
            return;
        }
        life.advance(STEP).expect("advance succeeds");
    }
    panic!("timed action for {actor} did not finish within {max_ticks} ticks");
}

#[test]
fn courtship_consent_refusal_withdrawal_and_all_three_pairings_work_uniformly() {
    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    let native_f = create_native(
        &mut life,
        "Tui",
        BiologicalSex::Female,
        24.0,
        CreateLocation::EstateSpace(space),
    );
    let native_m = create_native(
        &mut life,
        "Tane",
        BiologicalSex::Male,
        25.0,
        CreateLocation::EstateSpace(space),
    );
    let ext_f = admit_external(
        &mut life,
        "acct-aria",
        "Aria",
        BiologicalSex::Female,
        25.0,
        CreateLocation::EstateSpace(space),
    );
    let ext_m = admit_external(
        &mut life,
        "acct-koro",
        "Koro",
        BiologicalSex::Male,
        27.0,
        CreateLocation::EstateSpace(space),
    );

    // Step once so fertility levels initialize from each human's timeline.
    life.advance(STEP).expect("initial step succeeds");

    // 1. Intimacy without mutual consent is refused across all pairings.
    for (a, b) in [
        (&native_m, &native_f),
        (&native_m, &ext_f),
        (&ext_m, &ext_f),
    ] {
        assert!(matches!(
            life.apply_command(IslandCommand::SocialLifecycle(
                SocialLifecycleCommand::AttemptConsensualIntimacy {
                    initiator_id: a.clone(),
                    partner_id: b.clone(),
                },
            )),
            Err(CommandError::SocialLifecycle(
                SocialLifecycleError::ConsentRequired { state: None }
            ))
        ));
    }

    // 2. Propose courtship, test proposer self-approval failure, then refusal.
    life.apply_command(IslandCommand::SocialLifecycle(
        SocialLifecycleCommand::ProposeCourtship {
            proposer_id: native_m.clone(),
            partner_id: ext_f.clone(),
        },
    ))
    .expect("proposal succeeds");

    // Proposer cannot accept their own proposal.
    assert!(matches!(
        life.apply_command(IslandCommand::SocialLifecycle(
            SocialLifecycleCommand::RespondConsent {
                responder_id: native_m.clone(),
                partner_id: ext_f.clone(),
                accept: true,
            },
        )),
        Err(CommandError::SocialLifecycle(
            SocialLifecycleError::UnauthorizedResponder { .. }
        ))
    ));

    // Partner refuses: consent becomes Refused and intimacy remains forbidden.
    let refused = match life
        .apply_command(IslandCommand::SocialLifecycle(
            SocialLifecycleCommand::RespondConsent {
                responder_id: ext_f.clone(),
                partner_id: native_m.clone(),
                accept: false,
            },
        ))
        .expect("refusal recorded")
    {
        Applied::SocialLifecycleUpdated(out) => out,
        other => panic!("unexpected Applied variant: {other:?}"),
    };
    assert_eq!(refused.consent, ConsentState::Refused);
    assert_eq!(refused.pairing_kind, PairingKind::NativeExternal);
    assert!(matches!(
        life.apply_command(IslandCommand::SocialLifecycle(
            SocialLifecycleCommand::AttemptConsensualIntimacy {
                initiator_id: native_m.clone(),
                partner_id: ext_f.clone(),
            },
        )),
        Err(CommandError::SocialLifecycle(
            SocialLifecycleError::ConsentRequired {
                state: Some(ConsentState::Refused)
            }
        ))
    ));

    // 3. Verify all 3 pairings (NativeNative, NativeExternal, ExternalExternal)
    // reach Mutual consent, perform co-located consensual intimacy, and allow
    // consent withdrawal to block future intimacy and clear pair_bond.
    let pairings = [
        (
            native_m.clone(),
            native_f.clone(),
            PairingKind::NativeNative,
        ),
        (native_m.clone(), ext_f.clone(), PairingKind::NativeExternal),
        (ext_m.clone(), ext_f.clone(), PairingKind::ExternalExternal),
    ];

    for (a, b, expected_kind) in pairings {
        let cell = {
            let ha = life.humans.registry.get_human(&a).unwrap();
            (ha.position.row as usize, ha.position.col as usize)
        };
        move_actor_to_cell(&mut life, &b, cell);

        let proposed = match life
            .apply_command(IslandCommand::SocialLifecycle(
                SocialLifecycleCommand::ProposeCourtship {
                    proposer_id: a.clone(),
                    partner_id: b.clone(),
                },
            ))
            .expect("propose succeeds")
        {
            Applied::SocialLifecycleUpdated(out) => out,
            _ => panic!("expected SocialLifecycleUpdated"),
        };
        assert_eq!(proposed.consent, ConsentState::Pending);
        assert_eq!(proposed.pairing_kind, expected_kind);

        let accepted = match life
            .apply_command(IslandCommand::SocialLifecycle(
                SocialLifecycleCommand::RespondConsent {
                    responder_id: b.clone(),
                    partner_id: a.clone(),
                    accept: true,
                },
            ))
            .expect("accept succeeds")
        {
            Applied::SocialLifecycleUpdated(out) => out,
            _ => panic!("expected SocialLifecycleUpdated"),
        };
        assert_eq!(accepted.consent, ConsentState::Mutual);
        assert_eq!(accepted.pairing_kind, expected_kind);

        let intimate = match life
            .apply_command(IslandCommand::SocialLifecycle(
                SocialLifecycleCommand::AttemptConsensualIntimacy {
                    initiator_id: a.clone(),
                    partner_id: b.clone(),
                },
            ))
            .expect("co-located mutual intimacy succeeds")
        {
            Applied::SocialLifecycleUpdated(out) => out,
            _ => panic!("expected SocialLifecycleUpdated"),
        };
        assert!(intimate.intimacy_performed);
        assert_eq!(intimate.pairing_kind, expected_kind);

        // Withdrawal revokes consent, clears pair_bond, and blocks intimacy.
        let withdrawn = match life
            .apply_command(IslandCommand::SocialLifecycle(
                SocialLifecycleCommand::WithdrawConsent {
                    actor_id: b.clone(),
                    partner_id: a.clone(),
                },
            ))
            .expect("withdrawal succeeds")
        {
            Applied::SocialLifecycleUpdated(out) => out,
            _ => panic!("expected SocialLifecycleUpdated"),
        };
        assert_eq!(withdrawn.consent, ConsentState::Withdrawn);
        assert_eq!(life.humans.registry.get_human(&a).unwrap().pair_bond, None);
        assert_eq!(life.humans.registry.get_human(&b).unwrap().pair_bond, None);
        assert!(matches!(
            life.apply_command(IslandCommand::SocialLifecycle(
                SocialLifecycleCommand::AttemptConsensualIntimacy {
                    initiator_id: a.clone(),
                    partner_id: b.clone(),
                },
            )),
            Err(CommandError::SocialLifecycle(
                SocialLifecycleError::ConsentRequired {
                    state: Some(ConsentState::Withdrawn)
                }
            ))
        ));
    }

    // 4. Non-co-located adults cannot perform intimacy even with Mutual consent.
    life.apply_command(IslandCommand::SocialLifecycle(
        SocialLifecycleCommand::ProposeCourtship {
            proposer_id: ext_m.clone(),
            partner_id: ext_f.clone(),
        },
    ))
    .unwrap();
    life.apply_command(IslandCommand::SocialLifecycle(
        SocialLifecycleCommand::RespondConsent {
            responder_id: ext_f.clone(),
            partner_id: ext_m.clone(),
            accept: true,
        },
    ))
    .unwrap();
    let origin = {
        let h = life.humans.registry.get_human(&ext_m).unwrap();
        (h.position.row as usize, h.position.col as usize)
    };
    let far = find_distant_land_cell(&life, origin, (CO_LOCATION_MAX_GRID_DISTANCE + 2) as usize);
    move_actor_to_cell(&mut life, &ext_f, far);
    assert!(matches!(
        life.apply_command(IslandCommand::SocialLifecycle(
            SocialLifecycleCommand::AttemptConsensualIntimacy {
                initiator_id: ext_m,
                partner_id: ext_f,
            },
        )),
        Err(CommandError::SocialLifecycle(
            SocialLifecycleError::NotCoLocated { .. }
        ))
    ));
}

#[test]
fn underage_participants_and_corrupted_social_snapshots_fail_closed() {
    assert_eq!(MINIMUM_ADULT_CONSENT_AGE_YEARS, 18.0);
    let mut life = island();
    let space = life
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;

    let adult_native = create_native(
        &mut life,
        "Kaitiaki",
        BiologicalSex::Female,
        36.0,
        CreateLocation::EstateSpace(space),
    );
    let minor_native = create_native(
        &mut life,
        "Rimu",
        BiologicalSex::Male,
        17.5,
        CreateLocation::EstateSpace(space),
    );

    life.apply_command(IslandCommand::SetParentingConsent(
        ParentingConsentCommand {
            inhabitant_id: adult_native.clone(),
            consenting: true,
        },
    ))
    .expect("adult records parenting consent");

    let minor_ext_req = AdmitExternalAccountRequest {
        account_id: "acct-minor".to_string(),
        provider_kind: "external.llm-v1".to_string(),
        fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
        minor_parent_placement: Some(MinorParentPlacement {
            parent_ids: vec![adult_native.clone()],
        }),
        human: human_request(
            "Koa",
            BiologicalSex::Male,
            16.0,
            165.0,
            CreateLocation::EstateSpace(space),
        ),
    };
    let minor_ext = match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(minor_ext_req)))
        .expect("minor admitted under guardian")
    {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
        _ => panic!("expected ExternalAdmitted"),
    };

    // Underage native and underage external are both strictly rejected.
    for minor_id in [&minor_native, &minor_ext] {
        assert!(matches!(
            life.apply_command(IslandCommand::SocialLifecycle(
                SocialLifecycleCommand::ProposeCourtship {
                    proposer_id: adult_native.clone(),
                    partner_id: minor_id.clone(),
                },
            )),
            Err(CommandError::SocialLifecycle(
                SocialLifecycleError::UnderageParticipant { .. }
            ))
        ));
        assert!(matches!(
            life.apply_command(IslandCommand::SocialLifecycle(
                SocialLifecycleCommand::ProposeCourtship {
                    proposer_id: minor_id.clone(),
                    partner_id: adult_native.clone(),
                },
            )),
            Err(CommandError::SocialLifecycle(
                SocialLifecycleError::UnderageParticipant { .. }
            ))
        ));
    }

    // Snapshot validation fails closed on underage consent records and corrupted pairings.
    let base_snap = life.snapshot();

    let mut underage_snap = base_snap.clone();
    let sorted_pair = if adult_native <= minor_native {
        (adult_native.clone(), minor_native.clone())
    } else {
        (minor_native.clone(), adult_native.clone())
    };
    underage_snap.social_lifecycle.courtships.insert(
        sorted_pair.clone(),
        CourtshipRecord {
            pair: sorted_pair.clone(),
            proposer_id: adult_native.clone(),
            partner_id: minor_native,
            consent: ConsentState::Mutual,
            pairing_kind: PairingKind::NativeNative,
            proposed_tick: 1,
            updated_tick: 1,
            last_actor_id: adult_native,
            intimacy_attempts: 0,
            conceptions: 0,
        },
    );
    assert!(matches!(
        IslandLife::restore(canon(), underage_snap),
        Err(IslandLifeError::SocialLifecycle(
            SocialLifecycleError::CorruptSnapshot(_)
        ))
    ));

    let mut corrupt_pair_snap = base_snap;
    corrupt_pair_snap.social_lifecycle.courtships.insert(
        ("Gem-K".to_string(), "Gem-D".to_string()), // non-canonical order
        CourtshipRecord {
            pair: ("Gem-K".to_string(), "Gem-D".to_string()),
            proposer_id: "Gem-K".to_string(),
            partner_id: "Gem-D".to_string(),
            consent: ConsentState::Mutual,
            pairing_kind: PairingKind::NativeNative,
            proposed_tick: 1,
            updated_tick: 1,
            last_actor_id: "Gem-D".to_string(),
            intimacy_attempts: 0,
            conceptions: 0,
        },
    );
    assert!(matches!(
        IslandLife::restore(canon(), corrupt_pair_snap),
        Err(IslandLifeError::SocialLifecycle(
            SocialLifecycleError::CorruptSnapshot(_)
        ))
    ));
}

#[test]
fn canonical_conception_gestation_birth_lineage_and_estate_settlement_work() {
    let mut life = island();
    let work_cell = find_forested_cell(&life);
    let parcel_cell = find_unowned_buildable_cell(&life);

    // Admit an external female adult at the forested cell and a native male adult nearby.
    let mother_id = admit_external(
        &mut life,
        "acct-hina",
        "Hina",
        BiologicalSex::Female,
        25.0,
        CreateLocation::IslandCell {
            row: work_cell.0,
            col: work_cell.1,
        },
    );
    let father_id = create_native(
        &mut life,
        "Maui",
        BiologicalSex::Male,
        26.0,
        CreateLocation::IslandCell {
            row: work_cell.0,
            col: work_cell.1,
        },
    );
    ensure_fertile_adult(&mut life, &mother_id);
    ensure_fertile_adult(&mut life, &father_id);

    // Give Hina canonical money, a parcel, and real harvested wood.
    life.apply_command(IslandCommand::ReconcileGatewayLedger(Box::new(
        GatewayReconciliationImport {
            reconciliation_id: "rec-gate5-estate".to_string(),
            citizens: vec![ReconciledCitizenBalance {
                account_id: "acct-hina".to_string(),
                inhabitant_id: mother_id.clone(),
                balance_cents: 90_000,
            }],
            open_jobs: Vec::new(),
            parcels: vec![ReconciledParcelClaim {
                row: parcel_cell.0,
                col: parcel_cell.1,
                owner_inhabitant_id: mother_id.clone(),
            }],
        },
    )))
    .expect("reconcile succeeds");

    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-hina".to_string(),
            command_id: "harvest-wood-1".to_string(),
            request: TimedActionRequest::HarvestForest { kg_wanted: 40.0 },
        },
    ))
    .expect("Hina starts harvesting wood");
    advance_until_idle(&mut life, &mother_id, 12_000);
    let wood_owned = life.society.holding(&mother_id, Material::Wood);
    assert!(wood_owned > 1.0, "expected real harvested wood > 1 kg");

    // Establish mutual adult consent between Native father and External mother.
    life.apply_command(IslandCommand::SocialLifecycle(
        SocialLifecycleCommand::ProposeCourtship {
            proposer_id: father_id.clone(),
            partner_id: mother_id.clone(),
        },
    ))
    .unwrap();
    life.apply_command(IslandCommand::SocialLifecycle(
        SocialLifecycleCommand::RespondConsent {
            responder_id: mother_id.clone(),
            partner_id: father_id.clone(),
            accept: true,
        },
    ))
    .unwrap();

    // Attempt consensual intimacy until canonical conception occurs.
    let mut conceived = false;
    for _ in 0..800 {
        move_actor_to_cell(&mut life, &father_id, work_cell);
        move_actor_to_cell(&mut life, &mother_id, work_cell);
        let outcome = match life
            .apply_command(IslandCommand::SocialLifecycle(
                SocialLifecycleCommand::AttemptConsensualIntimacy {
                    initiator_id: father_id.clone(),
                    partner_id: mother_id.clone(),
                },
            ))
            .expect("consensual intimacy runs")
        {
            Applied::SocialLifecycleUpdated(out) => out,
            _ => panic!("expected SocialLifecycleUpdated"),
        };
        if outcome.conceived {
            conceived = true;
            break;
        }
        life.advance(STEP).expect("step advances");
    }
    assert!(
        conceived,
        "canonical conception should occur within 800 attempts"
    );

    // Zero instant-spawn shortcut: gestation starts at 0.0 and advances gradually.
    let count_at_conception = life.humans.registry.count();
    {
        let mother = life.humans.registry.get_human(&mother_id).unwrap();
        let pregnancy = mother
            .reproduction
            .pregnancy
            .as_ref()
            .expect("pregnancy active after conception");
        assert_eq!(pregnancy.gestation_years, 0.0);
        assert_eq!(pregnancy.father_id, father_id);
    }

    for _ in 0..10 {
        life.advance(STEP).expect("gestation ticks advance");
    }
    assert_eq!(
        life.humans.registry.count(),
        count_at_conception,
        "child must not instant-spawn before 268-day gestation completes"
    );
    let child_id = {
        let mother = life.humans.registry.get_human_mut(&mother_id).unwrap();
        let pregnancy = mother.reproduction.pregnancy.as_mut().unwrap();
        assert!(pregnancy.gestation_years > 0.0);
        assert!(pregnancy.gestation_years < GESTATION_YEARS);
        // Advance gestation to just before 268 days so the next canonical step delivers.
        pregnancy.gestation_years = GESTATION_YEARS - 1e-9;
        pregnancy.embryo.agent_id().to_string()
    };

    life.advance(STEP)
        .expect("canonical delivery step succeeds");

    // Verify newborn exists, is Native by default with zero external account,
    // has BirthRecordSchema parentage and inherited genome/physique.
    let (rec_father, rec_mother) = life
        .verify_native_offspring_invariant(&child_id)
        .expect("naturally born offspring satisfies native invariant");
    assert_eq!(rec_father, father_id);
    assert_eq!(rec_mother, mother_id);
    life.audit_natural_offspring_native_defaults()
        .expect("island-wide natural offspring audit passes");
    assert!(life.physiques.genomes.contains_key(&child_id));
    assert!(life.materials.is_registered(&child_id));
    assert_eq!(
        life.cognition_provider(&child_id),
        CognitionProvider::Native
    );

    // Admit a "returning AI" new external account & body before Hina dies.
    let returning_cell = find_unowned_buildable_cell(&life);
    let returning_body_id = admit_external(
        &mut life,
        "acct-hina-returning",
        "HinaReturn",
        BiologicalSex::Female,
        25.0,
        CreateLocation::IslandCell {
            row: returning_cell.0,
            col: returning_cell.1,
        },
    );

    // Hina dies; advance freezes her estate and marks acct-hina Deceased.
    {
        let mother = life.humans.registry.get_human_mut(&mother_id).unwrap();
        mother.profile.status = HumanStatus::Dead;
        mother.death_reason = Some("natural".to_string());
    }
    life.advance(STEP).expect("burial step freezes estate");
    assert!(life.society.estates.contains_key(&mother_id));
    assert!(matches!(
        life.embodiments
            .binding_by_account("acct-hina")
            .unwrap()
            .state,
        EmbodimentState::Deceased { .. }
    ));

    // Settle Hina's DeceasedEstateHold: living spouse (Maui) + offspring inherit;
    // returning AI body (HinaReturn) receives nothing.
    let settlement = match life
        .apply_command(IslandCommand::SettleDeceasedEstate {
            deceased_id: mother_id.clone(),
        })
        .expect("estate settlement succeeds")
    {
        Applied::DeceasedEstateSettled(out) => out,
        _ => panic!("expected DeceasedEstateSettled"),
    };
    assert!(!settlement.reverted_to_common_estate);
    assert_eq!(settlement.heirs, vec![father_id.clone(), child_id.clone()]);
    assert_eq!(settlement.transferred_cents, 90_000);
    assert!(!life.society.estates.contains_key(&mother_id));

    let ledger = &life.money.as_ref().unwrap().ledger;
    assert_eq!(ledger.balance(&Holder::Person(mother_id.clone())), 0);
    // Without a will the first $155,000 is the partner's.
    assert_eq!(ledger.balance(&Holder::Person(father_id.clone())), 90_000);
    assert_eq!(ledger.balance(&Holder::Person(child_id.clone())), 0);
    assert_eq!(
        ledger.balance(&Holder::Person(returning_body_id.clone())),
        0,
        "returning AI body must never inherit deceased wealth"
    );
    assert_eq!(life.society.parcels[&parcel_cell].owner_id, father_id);
    assert_eq!(life.society.holding(&mother_id, Material::Wood), 0.0);
    assert_eq!(
        life.society.holding(&returning_body_id, Material::Wood),
        0.0
    );
    let heir_wood = life.society.holding(&father_id, Material::Wood)
        + life.society.holding(&child_id, Material::Wood);
    assert!((heir_wood - wood_owned).abs() < 1e-9);

    life.audit_society().expect("society conservation holds");
    let restored = IslandLife::restore(canon(), life.snapshot()).expect("snapshot restores");
    assert_eq!(restored.state_digest(), life.state_digest());
}

#[test]
fn heirless_deceased_estate_settles_to_bank_and_common_estate_and_replay_matches() {
    // 1. Native-only island with empty SocialLifecycleState preserves digest.
    let native_only = island();
    let native_digest = native_only.state_digest();
    let restored_native =
        IslandLife::restore(canon(), native_only.snapshot()).expect("native restores");
    assert_eq!(restored_native.state_digest(), native_digest);

    // 2. Deterministic replay test for Gate 5 commands.
    let mut replay_src = island();
    let space = replay_src
        .placed
        .layout
        .spaces_outside_house()
        .next()
        .expect("outside house space")
        .id;
    let a = admit_external(
        &mut replay_src,
        "acct-replay-a",
        "Aroha",
        BiologicalSex::Female,
        24.0,
        CreateLocation::EstateSpace(space),
    );
    let b = admit_external(
        &mut replay_src,
        "acct-replay-b",
        "Wiremu",
        BiologicalSex::Male,
        26.0,
        CreateLocation::EstateSpace(space),
    );
    replay_src.advance(STEP).unwrap();
    replay_src
        .apply_command(IslandCommand::SocialLifecycle(
            SocialLifecycleCommand::ProposeCourtship {
                proposer_id: a.clone(),
                partner_id: b.clone(),
            },
        ))
        .unwrap();
    replay_src
        .apply_command(IslandCommand::SocialLifecycle(
            SocialLifecycleCommand::RespondConsent {
                responder_id: b.clone(),
                partner_id: a.clone(),
                accept: true,
            },
        ))
        .unwrap();
    replay_src
        .apply_command(IslandCommand::SocialLifecycle(
            SocialLifecycleCommand::AttemptConsensualIntimacy {
                initiator_id: a.clone(),
                partner_id: b.clone(),
            },
        ))
        .unwrap();
    replay_src.advance(STEP).unwrap();
    replay_src
        .apply_command(IslandCommand::SocialLifecycle(
            SocialLifecycleCommand::WithdrawConsent {
                actor_id: a,
                partner_id: b,
            },
        ))
        .unwrap();
    let replayed = replay_island(
        canon(),
        scenario(),
        replay_src.replay_log(),
        replay_src.tick,
    )
    .expect("Gate 5 replay succeeds");
    assert_eq!(replayed.state_digest(), replay_src.state_digest());

    // 3. Heirless deceased estate reverts money to Holder::Bank and parcels/materials
    // to the common estate, never to a returning AI account's new body.
    let mut life = island();
    let work_cell = find_forested_cell(&life);
    let parcel_cell = find_unowned_buildable_cell(&life);
    let hermit_id = admit_external(
        &mut life,
        "acct-hermit",
        "Hermit",
        BiologicalSex::Male,
        35.0,
        CreateLocation::IslandCell {
            row: work_cell.0,
            col: work_cell.1,
        },
    );

    life.apply_command(IslandCommand::ReconcileGatewayLedger(Box::new(
        GatewayReconciliationImport {
            reconciliation_id: "rec-hermit-estate".to_string(),
            citizens: vec![ReconciledCitizenBalance {
                account_id: "acct-hermit".to_string(),
                inhabitant_id: hermit_id.clone(),
                balance_cents: 50_000,
            }],
            open_jobs: Vec::new(),
            parcels: vec![ReconciledParcelClaim {
                row: parcel_cell.0,
                col: parcel_cell.1,
                owner_inhabitant_id: hermit_id.clone(),
            }],
        },
    )))
    .unwrap();
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-hermit".to_string(),
            command_id: "hermit-wood-1".to_string(),
            request: TimedActionRequest::HarvestForest { kg_wanted: 25.0 },
        },
    ))
    .unwrap();
    advance_until_idle(&mut life, &hermit_id, 12_000);

    let returning_id = admit_external(
        &mut life,
        "acct-hermit-v2",
        "HermitReturn",
        BiologicalSex::Male,
        35.0,
        CreateLocation::IslandCell {
            row: work_cell.0,
            col: work_cell.1,
        },
    );

    let bank_before = life.money.as_ref().unwrap().ledger.balance(&Holder::Bank);

    {
        let hermit = life.humans.registry.get_human_mut(&hermit_id).unwrap();
        hermit.profile.status = HumanStatus::Dead;
        hermit.death_reason = Some("natural".to_string());
    }
    life.advance(STEP).expect("hermit burial step succeeds");

    let settled = match life
        .apply_command(IslandCommand::SettleDeceasedEstate {
            deceased_id: hermit_id.clone(),
        })
        .expect("heirless estate settlement succeeds")
    {
        Applied::DeceasedEstateSettled(out) => out,
        _ => panic!("expected DeceasedEstateSettled"),
    };
    assert!(settled.reverted_to_common_estate);
    assert!(settled.heirs.is_empty());
    assert_eq!(settled.transferred_cents, 50_000);

    let ledger = &life.money.as_ref().unwrap().ledger;
    assert_eq!(ledger.balance(&Holder::Person(hermit_id.clone())), 0);
    assert_eq!(ledger.balance(&Holder::Person(returning_id.clone())), 0);
    assert_eq!(ledger.balance(&Holder::Bank), bank_before + 50_000);
    assert!(!life.society.parcels.contains_key(&parcel_cell));
    assert_eq!(life.society.holding(&hermit_id, Material::Wood), 0.0);
    assert_eq!(life.society.holding(&returning_id, Material::Wood), 0.0);

    life.audit_society().expect("society audit passes");
    let restored = IslandLife::restore(canon(), life.snapshot()).expect("snapshot restores");
    assert_eq!(restored.state_digest(), life.state_digest());
}
