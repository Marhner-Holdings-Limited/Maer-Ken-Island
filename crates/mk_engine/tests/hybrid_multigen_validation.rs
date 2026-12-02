//! Phase 9 (`VALD-01`) multi-generational hybrid civilisation validation:
//! - Fast sanity test exercising mixed `native–external` reproduction,
//!   gestation, canonical birth, `CognitionProvider::Native` offspring default,
//!   aging/mortality estate settlement, and economic/material conservation.
//! - `#[ignore]` slow multi-generational test (`slow_multigenerational_hybrid_validation`)
//!   spanning Generation 1 -> Generation 2 -> Generation 3 across mixed
//!   native + external lineages with Siler/age mortality, estate settlement, and
//!   full conservation + snapshot round-trip closure.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
use mk_engine::humans::lifecycle::is_fertile;
use mk_engine::humans::reproduction::GESTATION_YEARS;
use mk_engine::regional::actions::{ExternalTimedActionCommand, TimedActionRequest};
use mk_engine::regional::commands::{Applied, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, CognitionProvider, DisconnectFallbackPolicy,
};
use mk_engine::regional::geophysics::is_buildable_cell;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::materials::Material;
use mk_engine::regional::social_lifecycle::SocialLifecycleCommand;
use mk_engine::regional::society::{
    GatewayReconciliationImport, ReconciledCitizenBalance, ReconciledParcelClaim,
};
use mk_island::{DomainLevel, IslandProfile, IslandScenario};

const STEP: u64 = 60;
const OLDEST_POSSIBLE_AGE_YEARS: f64 = 122.0;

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
    location: CreateLocation,
) -> IslandCreateHuman {
    IslandCreateHuman {
        name: name.to_string(),
        biological_sex: sex,
        birth_timestamp: "1996-05-10T04:00:00Z".to_string(),
        age_years,
        height_cm: 171.0,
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
        human: human_request(name, sex, age_years, location),
    };
    match life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(req)))
        .expect("external admitted")
    {
        Applied::ExternalAdmitted(a) => a.created.agent_id,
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
    match life
        .apply_command(IslandCommand::CreateHuman(Box::new(human_request(
            name, sex, age_years, location,
        ))))
        .expect("native created")
    {
        Applied::Created(c) => c.agent_id,
        other => panic!("unexpected Applied variant: {other:?}"),
    }
}

fn ensure_fertile(life: &mut IslandLife, id: &str) {
    let human = life
        .humans
        .registry
        .get_human_mut(id)
        .expect("human exists");
    if !is_fertile(human) {
        if let Some(schema) = human.profile.canonical_schema.as_mut() {
            schema
                .reproductive_systems
                .reproduction_system
                .fertility_level = 0.85;
        }
    }
}

fn move_to_cell(life: &mut IslandLife, id: &str, cell: (usize, usize)) {
    let human = life
        .humans
        .registry
        .get_human_mut(id)
        .expect("human exists");
    human.position.row = cell.0 as i32;
    human.position.col = cell.1 as i32;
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
    panic!("expected buildable cell");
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
    panic!("expected forested cell");
}

fn conceive_and_deliver_child(
    life: &mut IslandLife,
    mother_id: &str,
    father_id: &str,
    cell: (usize, usize),
) -> String {
    ensure_fertile(life, mother_id);
    ensure_fertile(life, father_id);
    life.advance(STEP).expect("fertility step succeeds");

    life.apply_command(IslandCommand::SocialLifecycle(
        SocialLifecycleCommand::ProposeCourtship {
            proposer_id: father_id.to_string(),
            partner_id: mother_id.to_string(),
        },
    ))
    .unwrap();
    life.apply_command(IslandCommand::SocialLifecycle(
        SocialLifecycleCommand::RespondConsent {
            responder_id: mother_id.to_string(),
            partner_id: father_id.to_string(),
            accept: true,
        },
    ))
    .unwrap();

    let mut conceived = false;
    for _ in 0..800 {
        move_to_cell(life, mother_id, cell);
        move_to_cell(life, father_id, cell);
        if let Applied::SocialLifecycleUpdated(out) = life
            .apply_command(IslandCommand::SocialLifecycle(
                SocialLifecycleCommand::AttemptConsensualIntimacy {
                    initiator_id: father_id.to_string(),
                    partner_id: mother_id.to_string(),
                },
            ))
            .expect("intimacy succeeds")
        {
            if out.conceived {
                conceived = true;
                break;
            }
        }
        life.advance(STEP).expect("step succeeds");
    }
    assert!(
        conceived,
        "expected conception between {father_id} and {mother_id}"
    );

    // Advance several real ticks, then finish the 268-day gestation canonically.
    for _ in 0..5 {
        life.advance(STEP).expect("gestation tick succeeds");
    }
    let child_id = {
        let mother = life.humans.registry.get_human_mut(mother_id).unwrap();
        let pregnancy = mother
            .reproduction
            .pregnancy
            .as_mut()
            .expect("pregnancy active");
        pregnancy.gestation_years = GESTATION_YEARS - 1e-9;
        pregnancy.embryo.agent_id().to_string()
    };
    life.advance(STEP)
        .expect("canonical delivery step succeeds");

    life.verify_native_offspring_invariant(&child_id)
        .expect("offspring defaults to Native with persistent lineage");
    child_id
}

#[test]
fn hybrid_multigen_sanity_conservation_and_native_offspring_default() {
    let mut life = island();
    let forest_cell = find_forested_cell(&life);
    let parcel_cell = find_unowned_buildable_cell(&life);

    let ext_mother = admit_external(
        &mut life,
        "acct-gen1-m",
        "Gen1Mother",
        BiologicalSex::Female,
        24.0,
        CreateLocation::IslandCell {
            row: forest_cell.0,
            col: forest_cell.1,
        },
    );
    let native_father = create_native(
        &mut life,
        "Gen1Father",
        BiologicalSex::Male,
        25.0,
        CreateLocation::IslandCell {
            row: forest_cell.0,
            col: forest_cell.1,
        },
    );

    life.apply_command(IslandCommand::ReconcileGatewayLedger(Box::new(
        GatewayReconciliationImport {
            reconciliation_id: "rec-multigen-sanity".to_string(),
            citizens: vec![ReconciledCitizenBalance {
                account_id: "acct-gen1-m".to_string(),
                inhabitant_id: ext_mother.clone(),
                balance_cents: 40_000,
            }],
            open_jobs: Vec::new(),
            parcels: vec![ReconciledParcelClaim {
                row: parcel_cell.0,
                col: parcel_cell.1,
                owner_inhabitant_id: ext_mother.clone(),
            }],
        },
    )))
    .unwrap();

    let gen2_child =
        conceive_and_deliver_child(&mut life, &ext_mother, &native_father, forest_cell);
    assert_eq!(
        life.cognition_provider(&gen2_child),
        CognitionProvider::Native
    );
    assert!(life.physiques.genomes.contains_key(&gen2_child));

    // Mother dies at verified lifespan cap via canonical Siler/age mortality path.
    life.humans
        .registry
        .get_human_mut(&ext_mother)
        .unwrap()
        .development
        .age_years = OLDEST_POSSIBLE_AGE_YEARS + 1.0;
    for _ in 0..3 {
        life.advance(STEP).unwrap();
    }
    assert!(matches!(
        life.humans
            .registry
            .get_human(&ext_mother)
            .unwrap()
            .profile
            .status,
        HumanStatus::Dead
    ));

    let settled = match life
        .apply_command(IslandCommand::SettleDeceasedEstate {
            deceased_id: ext_mother,
        })
        .expect("estate settles to surviving spouse and child")
    {
        Applied::DeceasedEstateSettled(out) => out,
        _ => panic!("expected DeceasedEstateSettled"),
    };
    assert_eq!(settled.heirs, vec![native_father, gen2_child]);
    life.audit_natural_offspring_native_defaults()
        .expect("all natural offspring remain native");
    life.audit_society().expect("money and materials conserve");
    IslandLife::restore(canon(), life.snapshot()).expect("snapshot restores cleanly");
}

#[test]
#[ignore = "slow: multi-generational mixed population validation"]
fn slow_multigenerational_hybrid_validation() {
    let mut life = island();
    let forest_cell = find_forested_cell(&life);
    let parcel_cell = find_unowned_buildable_cell(&life);

    // Generation 1: mixed External + Native founders of a new lineage.
    let gen1_ext_f = admit_external(
        &mut life,
        "acct-g1-f",
        "ArohaG1",
        BiologicalSex::Female,
        22.0,
        CreateLocation::IslandCell {
            row: forest_cell.0,
            col: forest_cell.1,
        },
    );
    let gen1_nat_m = create_native(
        &mut life,
        "TaneG1",
        BiologicalSex::Male,
        24.0,
        CreateLocation::IslandCell {
            row: forest_cell.0,
            col: forest_cell.1,
        },
    );

    // Give ArohaG1 canonical wealth, a parcel, and real harvested wood.
    life.apply_command(IslandCommand::ReconcileGatewayLedger(Box::new(
        GatewayReconciliationImport {
            reconciliation_id: "rec-multigen-slow".to_string(),
            citizens: vec![ReconciledCitizenBalance {
                account_id: "acct-g1-f".to_string(),
                inhabitant_id: gen1_ext_f.clone(),
                balance_cents: 120_000,
            }],
            open_jobs: Vec::new(),
            parcels: vec![ReconciledParcelClaim {
                row: parcel_cell.0,
                col: parcel_cell.1,
                owner_inhabitant_id: gen1_ext_f.clone(),
            }],
        },
    )))
    .unwrap();
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-g1-f".to_string(),
            command_id: "g1-harvest-1".to_string(),
            request: TimedActionRequest::HarvestForest { kg_wanted: 10.0 },
        },
    ))
    .unwrap();
    for _ in 0..4000 {
        if !life.actions.has_active(&gen1_ext_f) {
            break;
        }
        life.advance(STEP).unwrap();
    }
    assert!(life.society.holding(&gen1_ext_f, Material::Wood) > 1.0);

    let gen1_ext_partner_f = admit_external(
        &mut life,
        "acct-g1-ext2",
        "NgaioG1",
        BiologicalSex::Female,
        23.0,
        CreateLocation::IslandCell {
            row: forest_cell.0,
            col: forest_cell.1,
        },
    );
    let gen1_ext_partner_m = admit_external(
        &mut life,
        "acct-g1-ext3",
        "RangiG1",
        BiologicalSex::Male,
        25.0,
        CreateLocation::IslandCell {
            row: forest_cell.0,
            col: forest_cell.1,
        },
    );

    // Generation 2 births from mixed (Native-External) and (External-External) pairings.
    let gen2_a = conceive_and_deliver_child(&mut life, &gen1_ext_f, &gen1_nat_m, forest_cell);
    let gen2_b = conceive_and_deliver_child(
        &mut life,
        &gen1_ext_partner_f,
        &gen1_ext_partner_m,
        forest_cell,
    );

    // Ensure an opposite-sex Gen-2 pair by aligning BiologicalSex if needed for Gen-3 test,
    // or spawn a third Gen-2 native adult partner so Gen-2 -> Gen-3 is biologically valid.
    let gen2_b_sex = *life
        .humans
        .registry
        .get_human(&gen2_a)
        .unwrap()
        .biological_sex();
    let gen2_partner = match gen2_b_sex {
        BiologicalSex::Female => {
            if matches!(
                life.humans
                    .registry
                    .get_human(&gen2_b)
                    .unwrap()
                    .biological_sex(),
                BiologicalSex::Male
            ) {
                gen2_b.clone()
            } else {
                create_native(
                    &mut life,
                    "Gen2MateM",
                    BiologicalSex::Male,
                    20.0,
                    CreateLocation::IslandCell {
                        row: forest_cell.0,
                        col: forest_cell.1,
                    },
                )
            }
        }
        _ => {
            if matches!(
                life.humans
                    .registry
                    .get_human(&gen2_b)
                    .unwrap()
                    .biological_sex(),
                BiologicalSex::Female
            ) {
                gen2_b.clone()
            } else {
                create_native(
                    &mut life,
                    "Gen2MateF",
                    BiologicalSex::Female,
                    20.0,
                    CreateLocation::IslandCell {
                        row: forest_cell.0,
                        col: forest_cell.1,
                    },
                )
            }
        }
    };

    // Mature Gen-2 individuals to adulthood (>= 18.0) and step real ticks.
    for gid in [&gen2_a, &gen2_partner] {
        let h = life.humans.registry.get_human_mut(gid).unwrap();
        if h.development.age_years < 20.0 {
            h.development.age_years = 20.0;
            h.development.recompute_from_age();
        }
    }
    for _ in 0..10 {
        life.advance(STEP).unwrap();
    }

    // Generation 3 birth from Gen-2 Native descendants.
    let (g3_mother, g3_father) = if matches!(
        life.humans
            .registry
            .get_human(&gen2_a)
            .unwrap()
            .biological_sex(),
        BiologicalSex::Female
    ) {
        (gen2_a.as_str(), gen2_partner.as_str())
    } else {
        (gen2_partner.as_str(), gen2_a.as_str())
    };
    let gen3_child = conceive_and_deliver_child(&mut life, g3_mother, g3_father, forest_cell);
    assert_eq!(
        life.cognition_provider(&gen3_child),
        CognitionProvider::Native
    );

    // Gen-1 external matriarch reaches natural Siler/lifespan mortality and settles estate.
    life.humans
        .registry
        .get_human_mut(&gen1_ext_f)
        .unwrap()
        .development
        .age_years = OLDEST_POSSIBLE_AGE_YEARS + 1.0;
    for _ in 0..3 {
        life.advance(STEP).unwrap();
    }
    assert!(matches!(
        life.humans
            .registry
            .get_human(&gen1_ext_f)
            .unwrap()
            .profile
            .status,
        HumanStatus::Dead
    ));
    life.apply_command(IslandCommand::SettleDeceasedEstate {
        deceased_id: gen1_ext_f,
    })
    .expect("Gen-1 estate settles cleanly to Gen-1 spouse and Gen-2 offspring");

    // Verify all natural offspring defaults, society conservation, and snapshot round-trip.
    life.audit_natural_offspring_native_defaults()
        .expect("all natural Gen-2 and Gen-3 offspring default to Native");
    life.audit_society()
        .expect("double-entry money and material ledgers conserve");
    let snap = life.snapshot();
    let restored = IslandLife::restore(canon(), snap).expect("multigen snapshot restores");
    assert_eq!(restored.state_digest(), life.state_digest());
}
