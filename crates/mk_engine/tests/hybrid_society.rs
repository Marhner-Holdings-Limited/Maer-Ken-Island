//! Gate 4 acceptance tests for shared canonical society:
//! - Money transfers, escrowed jobs, land parcels, material ownership & trading,
//!   enterprises, employment, and gateway reconciliation all run on `IslandLife`
//!   without synthetic minting or double-entry conservation violations.
//! - Both `CognitionProvider::Native` and `CognitionProvider::External`
//!   inhabitants share one authoritative `SocietyState` and `IslandEconomy`.
//! - Death freezes estates without transferring wealth to returning bodies,
//!   command logs replay deterministically, snapshots round-trip, and native-only
//!   islands keep an unchanged `state_digest()`.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::{BiologicalSex, HumanStatus};
use mk_engine::regional::actions::{
    ExternalTimedActionCommand, NativeTimedActionCommand, TimedActionError, TimedActionRequest,
};
use mk_engine::regional::commands::{Applied, CommandError, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, DisconnectFallbackPolicy, EmbodimentState,
};
use mk_engine::regional::geophysics::is_buildable_cell;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::materials::Material;
use mk_engine::regional::replay::replay_island;
use mk_engine::regional::society::{
    ExternalSocietyCommand, GatewayReconciliationImport, NativeSocietyCommand,
    ReconciledCitizenBalance, ReconciledJobContract, ReconciledParcelClaim, SocietyAction,
    SocietyError, PARCEL_CLAIM_FEE_CENTS,
};
use mk_engine::resource_economy::RecipeId;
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

fn external_request(
    account_id: &str,
    name: &str,
    sex: BiologicalSex,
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
            age_years: 26.0,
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

fn admit_external(
    life: &mut IslandLife,
    account_id: &str,
    name: &str,
    sex: BiologicalSex,
    cell: (usize, usize),
) -> String {
    let applied = life
        .apply_command(IslandCommand::AdmitExternalAccount(Box::new(
            external_request(
                account_id,
                name,
                sex,
                CreateLocation::IslandCell {
                    row: cell.0,
                    col: cell.1,
                },
            ),
        )))
        .expect("external inhabitant admitted");
    match applied {
        Applied::ExternalAdmitted(admitted) => admitted.created.agent_id,
        other => panic!("unexpected Applied variant: {other:?}"),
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
fn native_external_trade_and_construction_conserve_materials_and_money() {
    let mut life = island();
    let build_cell = find_unowned_buildable_cell(&life);
    let forest_cell = find_forested_cell(&life);
    let aria_id = admit_external(
        &mut life,
        "acct-aria",
        "Aria",
        BiologicalSex::Female,
        build_cell,
    );

    // Move Gem-D to forest and harvest wood so we have real canonical wood.
    move_actor_to_cell(&mut life, "Gem-D", forest_cell);
    life.apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
        inhabitant_id: "Gem-D".to_string(),
        request: TimedActionRequest::HarvestForest { kg_wanted: 60.0 },
    }))
    .expect("Gem-D starts harvesting");
    advance_until_idle(&mut life, "Gem-D", 12_000);

    let harvested = life.available_material_for("Gem-D", Material::Wood);
    assert!(
        harvested >= 50.0,
        "Gem-D should own harvested wood (got {harvested})"
    );

    // Fund Aria via canonical money transfer from Gem-D.
    let aria_open = life
        .money
        .as_ref()
        .unwrap()
        .ledger
        .balance(&Holder::Person(aria_id.clone()));
    assert_eq!(aria_open, 0);

    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::TransferMoney {
            to_inhabitant_id: aria_id.clone(),
            cents: 50_000,
            memo: "seed-capital".to_string(),
        },
    }))
    .expect("transfer succeeds");

    // Gem-D lists 45 kg of wood; Aria buys it.
    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::ListMaterialOffer {
            offer_id: "offer-wood-1".to_string(),
            material: Material::Wood,
            kg: 45.0,
            price_cents: 12_000,
        },
    }))
    .expect("material offer listed");

    // While listed, Gem-D cannot double-spend the escrowed wood.
    let remaining_gem_d = life.available_material_for("Gem-D", Material::Wood);
    assert!(
        remaining_gem_d < harvested - 44.9,
        "listed wood must be escrowed"
    );

    life.apply_command(IslandCommand::ExternalSocietyAction(
        ExternalSocietyCommand {
            account_id: "acct-aria".to_string(),
            command_id: "cmd-buy-wood-1".to_string(),
            action: SocietyAction::AcceptMaterialOffer {
                offer_id: "offer-wood-1".to_string(),
            },
        },
    ))
    .expect("Aria accepts material offer");

    assert!(
        (life.available_material_for(&aria_id, Material::Wood) - 45.0).abs() < 1e-6,
        "Aria owns purchased wood"
    );

    // Aria claims the buildable parcel where she stands and constructs a WoodenShelter.
    life.apply_command(IslandCommand::ExternalSocietyAction(
        ExternalSocietyCommand {
            account_id: "acct-aria".to_string(),
            command_id: "cmd-claim-parcel-1".to_string(),
            action: SocietyAction::ClaimLandParcel {
                row: build_cell.0,
                col: build_cell.1,
            },
        },
    ))
    .expect("Aria claims build parcel");

    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-aria".to_string(),
            command_id: "cmd-build-shelter-1".to_string(),
            request: TimedActionRequest::ConstructStructure {
                recipe: RecipeId::WoodenShelter,
                row: build_cell.0,
                col: build_cell.1,
                wood_kg: 40.0,
            },
        },
    ))
    .expect("Aria starts building shelter");
    advance_until_idle(&mut life, &aria_id, 12_000);

    let parcel = life
        .society
        .parcels
        .get(&build_cell)
        .expect("parcel exists");
    assert_eq!(parcel.owner_id, aria_id);
    assert!(
        !parcel.structure_ids.is_empty(),
        "constructed structure id recorded on owned parcel"
    );
    life.audit_society().expect("society audit passes");
}

#[test]
fn escrowed_jobs_land_parcels_and_enterprise_payroll_work_across_providers() {
    let mut life = island();
    let cell = find_unowned_buildable_cell(&life);
    let aria_id = admit_external(&mut life, "acct-aria", "Aria", BiologicalSex::Female, cell);

    // Gem-D stands at `cell`, claims it, and lists it for sale to Aria.
    move_actor_to_cell(&mut life, "Gem-D", cell);
    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::ClaimLandParcel {
            row: cell.0,
            col: cell.1,
        },
    }))
    .expect("Gem-D claims parcel");

    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::ListLandParcel {
            offer_id: "land-1".to_string(),
            row: cell.0,
            col: cell.1,
            price_cents: 15_000,
        },
    }))
    .expect("Gem-D lists parcel");

    // Fund Aria first so she can buy the parcel.
    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::TransferMoney {
            to_inhabitant_id: aria_id.clone(),
            cents: 100_000,
            memo: "grant".to_string(),
        },
    }))
    .expect("transfer succeeds");

    life.apply_command(IslandCommand::ExternalSocietyAction(
        ExternalSocietyCommand {
            account_id: "acct-aria".to_string(),
            command_id: "buy-land-1".to_string(),
            action: SocietyAction::BuyLandParcel {
                offer_id: "land-1".to_string(),
            },
        },
    ))
    .expect("Aria buys parcel");
    assert_eq!(life.society.parcels[&cell].owner_id, aria_id);

    // Another inhabitant (Gem-K) cannot construct on Aria's private parcel.
    move_actor_to_cell(&mut life, "Gem-K", cell);
    let err = life
        .apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
            inhabitant_id: "Gem-K".to_string(),
            request: TimedActionRequest::ConstructStructure {
                recipe: RecipeId::WoodenShelter,
                row: cell.0,
                col: cell.1,
                wood_kg: 10.0,
            },
        }))
        .expect_err("non-owner cannot build on Aria's parcel");
    assert!(matches!(
        err,
        CommandError::TimedAction(TimedActionError::ParcelOwnedByAnother { .. })
    ));

    // Escrowed job lifecycle: post -> claim -> settle.
    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::PostJobContract {
            job_id: "job-1".to_string(),
            reward_cents: 8_000,
            description: "clear-brush".to_string(),
        },
    }))
    .expect("job posted");
    assert_eq!(
        life.money
            .as_ref()
            .unwrap()
            .ledger
            .balance(&Holder::Escrow("job:job-1".to_string())),
        8_000
    );

    life.apply_command(IslandCommand::ExternalSocietyAction(
        ExternalSocietyCommand {
            account_id: "acct-aria".to_string(),
            command_id: "claim-job-1".to_string(),
            action: SocietyAction::ClaimJobContract {
                job_id: "job-1".to_string(),
            },
        },
    ))
    .expect("Aria claims job");

    let aria_before_settle = life
        .money
        .as_ref()
        .unwrap()
        .ledger
        .balance(&Holder::Person(aria_id.clone()));
    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::SettleJobContract {
            job_id: "job-1".to_string(),
        },
    }))
    .expect("Gem-D settles job");
    assert_eq!(
        life.money
            .as_ref()
            .unwrap()
            .ledger
            .balance(&Holder::Person(aria_id.clone())),
        aria_before_settle + 8_000
    );
    assert_eq!(
        life.money
            .as_ref()
            .unwrap()
            .ledger
            .balance(&Holder::Escrow("job:job-1".to_string())),
        0
    );

    // Enterprise registration, employment offer/acceptance, shift work, and payroll.
    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::RegisterEnterprise {
            name: "AriaCo".to_string(),
            initial_capital_cents: 40_000,
        },
    }))
    .expect("enterprise registered");

    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::OfferEmployment {
            offer_id: "emp-1".to_string(),
            enterprise: "AriaCo".to_string(),
            candidate_id: aria_id.clone(),
            hourly_cents: 2_500,
            admin: false,
        },
    }))
    .expect("employment offered");

    life.apply_command(IslandCommand::ExternalSocietyAction(
        ExternalSocietyCommand {
            account_id: "acct-aria".to_string(),
            command_id: "accept-emp-1".to_string(),
            action: SocietyAction::AcceptEmployment {
                offer_id: "emp-1".to_string(),
            },
        },
    ))
    .expect("Aria accepts employment");

    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-aria".to_string(),
            command_id: "shift-1".to_string(),
            request: TimedActionRequest::WorkEnterpriseShift {
                enterprise: "AriaCo".to_string(),
                hours: 4.0,
            },
        },
    ))
    .expect("Aria starts enterprise shift");
    advance_until_idle(&mut life, &aria_id, 600);

    let aria_before_payroll = life
        .money
        .as_ref()
        .unwrap()
        .ledger
        .balance(&Holder::Person(aria_id.clone()));
    let payroll_applied = life
        .apply_command(IslandCommand::RunEnterprisePayroll)
        .expect("payroll runs");
    // The town's own staff may have worked too, so others can be due with it.
    assert!(matches!(payroll_applied, Applied::PaydayCalled { businesses } if businesses >= 1));
    let business = life.money.as_ref().unwrap().enterprise("AriaCo").unwrap();
    assert!(business.payroll_due_s.is_some());
    // The owner processes the pay: it is their work, and takes time.
    for _ in 0..4_320 {
        let business = life.money.as_ref().unwrap().enterprise("AriaCo").unwrap();
        if business.payroll_due_s.is_none() {
            break;
        }
        life.advance(STEP).expect("advance succeeds");
    }
    assert!(
        life.money
            .as_ref()
            .unwrap()
            .ledger
            .balance(&Holder::Person(aria_id))
            > aria_before_payroll
    );
    life.audit_society().expect("society audit passes");
    let _ = PARCEL_CLAIM_FEE_CENTS;
}

#[test]
fn gateway_reconciliation_death_estate_freeze_replay_and_native_digest_invariance() {
    // 1. Native-only island without Gate 3/4 activity keeps unchanged digest across snapshot/replay.
    let native_only = island();
    let native_digest = native_only.state_digest();
    let restored_native =
        IslandLife::restore(canon(), native_only.snapshot()).expect("native restores");
    assert_eq!(restored_native.state_digest(), native_digest);

    // 2. Recorded log with GatewayReconciliation + job settlement replays deterministically.
    let mut life = island();
    let parcel_cell = find_unowned_buildable_cell(&life);
    let aria_id = admit_external(
        &mut life,
        "acct-aria",
        "Aria",
        BiologicalSex::Female,
        parcel_cell,
    );

    let c_reconcile =
        IslandCommand::ReconcileGatewayLedger(Box::new(GatewayReconciliationImport {
            reconciliation_id: "rec-gate4-replay".to_string(),
            citizens: vec![ReconciledCitizenBalance {
                account_id: "acct-aria".to_string(),
                inhabitant_id: aria_id.clone(),
                balance_cents: 85_000,
            }],
            open_jobs: vec![ReconciledJobContract {
                job_id: "job-recon-1".to_string(),
                employer_inhabitant_id: "Gem-D".to_string(),
                worker_inhabitant_id: Some(aria_id.clone()),
                reward_cents: 15_000,
            }],
            parcels: vec![ReconciledParcelClaim {
                row: parcel_cell.0,
                col: parcel_cell.1,
                owner_inhabitant_id: aria_id.clone(),
            }],
        }));
    life.apply_command(c_reconcile.clone()).unwrap();

    // Duplicate reconciliation_id is rejected atomically.
    assert!(matches!(
        life.apply_command(c_reconcile),
        Err(CommandError::Society(
            SocietyError::DuplicateReconciliation(_)
        ))
    ));

    life.apply_command(IslandCommand::NativeSocietyAction(NativeSocietyCommand {
        inhabitant_id: "Gem-D".to_string(),
        action: SocietyAction::SettleJobContract {
            job_id: "job-recon-1".to_string(),
        },
    }))
    .unwrap();

    assert_eq!(
        life.money
            .as_ref()
            .unwrap()
            .ledger
            .balance(&Holder::Person(aria_id.clone())),
        100_000
    );
    assert_eq!(life.society.parcels[&parcel_cell].owner_id, aria_id);

    // Replay on a fresh IslandLife reproduces exact state_digest().
    let replayed =
        replay_island(canon(), scenario(), life.replay_log(), life.tick).expect("replay succeeds");
    assert_eq!(replayed.state_digest(), life.state_digest());

    // Snapshot round-trip preserves society state and digest.
    let restored = IslandLife::restore(canon(), life.snapshot()).expect("snapshot restores");
    assert_eq!(restored.state_digest(), life.state_digest());

    // 3. Death freezes Aria's estate cleanly through advance -> bury_the_dead and marks embodiment deceased.
    {
        let aria = life
            .humans
            .registry
            .get_human_mut(&aria_id)
            .expect("Aria in registry");
        aria.profile.status = HumanStatus::Dead;
        aria.death_reason = Some("natural".to_string());
    }
    life.advance(STEP).expect("burial step succeeds");

    let estate = life
        .society
        .estates
        .get(&aria_id)
        .expect("estate frozen on death");
    assert_eq!(estate.frozen_balance_cents, 100_000);
    assert_eq!(estate.frozen_parcels, vec![parcel_cell]);
    assert!(
        life.embodiments
            .binding_by_account("acct-aria")
            .is_some_and(|b| matches!(b.state, EmbodimentState::Deceased { .. })),
        "deceased embodiment marked Deceased"
    );
}

/// People go home to bed, and eat, wash and do their duties from there. Out
/// on the island they used to be counted, for a step, as still in the room
/// they had left, so wherever they had walked to became "home".
#[test]
fn where_somebody_has_walked_to_does_not_become_their_home() {
    let mut life = island();
    life.advance(STEP).expect("advance succeeds");
    let home = |life: &IslandLife| life.humans.registry.get_human("Gem-D").unwrap().home;
    let bed = home(&life).expect("they start in their own bedroom");
    let away = find_forested_cell(&life);
    assert_ne!((bed.row as usize, bed.col as usize), away);
    move_actor_to_cell(&mut life, "Gem-D", away);
    life.advance(STEP).expect("advance succeeds");
    assert_eq!(home(&life), Some(bed));
}
