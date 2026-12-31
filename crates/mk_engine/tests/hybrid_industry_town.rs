//! Phase 4b industry and founding town integration tests (`ECON-03`, `ECON-04`, `ECON-05`):
//! - `ECON-03`: Petroleum, refinery, and gas plant sales-gas/LPG delivery closure
//!   across carbon, oxygen, energy, and `IslandEconomy` with zero invented fuel.
//! - `ECON-04`: `FoodTimberEstate` + `SoilNutrientState` conservation closure and
//!   atomic settlement into `MaterialLedger` and `IslandEconomy`.
//! - `ECON-05`: Founding town payroll, enterprises, dividends, home/enterprise sales,
//!   and delinquency/eviction across both `Native` and `External` inhabitants.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::biomes::BiomeType;
use mk_core::canon::CanonLocked;
use mk_core::flux::{FluxKind, Ledger, Reservoir};
use mk_core::human::BiologicalSex;
use mk_engine::conservation::O2_PER_CARBON;
use mk_engine::regional::actions::{
    ExternalTimedActionCommand, NativeTimedActionCommand, TimedActionRequest,
};
use mk_engine::regional::commands::{Applied, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::ecology::RegionalEcologyState;
use mk_engine::regional::economy::enterprise::PayReference;
use mk_engine::regional::economy::island::{IslandEconomy, Tenancy, PETROLEUM};
use mk_engine::regional::economy::market::{Meters, Tariffs};
use mk_engine::regional::economy::money::{
    BillingAccount, FinanceReference, Holder, MoneyError, Movement,
};
use mk_engine::regional::embodiment::{AdmitExternalAccountRequest, DisconnectFallbackPolicy};
use mk_engine::regional::geophysics::is_buildable_cell;
use mk_engine::regional::industry::chain::{ChainModels, IndustryChain};
use mk_engine::regional::industry::food_timber_estate::{
    EnterpriseModels, EstateError, EstateLand, EstateMarketSettlement, FoodTimberEstate,
    MinimalStartConfig, YEAR_S,
};
use mk_engine::regional::industry::petroleum::{PetroleumField, PetroleumModel};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::materials::{Material, MaterialLedger};
use mk_engine::regional::replay::replay_island;
use mk_engine::regional::society::{ExternalSocietyCommand, SocietyAction};
use mk_engine::regional::soil::{SoilInputs, SoilNutrientState};
use mk_engine::validation::{default_reference_dir, ReferenceLibrary};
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
    scenario.canon_path = repo("fixtures/island/canon.json");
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

fn find_buildable_cell(life: &IslandLife) -> (usize, usize) {
    let mask = &life.physical.geophysics.land_mask;
    let elev = &life.physical.geophysics.elevation_m;
    let cell_m = life.domain.cell_size_m(DomainLevel::Medium);
    for r in 0..mask.nlat() {
        for c in 0..mask.nlon() {
            if is_buildable_cell(elev, mask, cell_m, r, c)
                && (r.abs_diff(life.placed.location.0) > 2
                    || c.abs_diff(life.placed.location.1) > 2)
                && life.town_cell != Some((r, c))
            {
                return (r, c);
            }
        }
    }
    panic!("expected at least one buildable land cell");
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
                    location: CreateLocation::IslandCell {
                        row: cell.0,
                        col: cell.1,
                    },
                    birthplace_here: true,
                    birth_latitude: 0.0,
                    birth_longitude: 0.0,
                },
            },
        )))
        .expect("external inhabitant admitted");
    match applied {
        Applied::ExternalAdmitted(admitted) => admitted.created.agent_id,
        other => panic!("unexpected Applied variant: {other:?}"),
    }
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

fn net_flux(ledger: &Ledger, reservoir: Reservoir, kind: FluxKind) -> f64 {
    ledger
        .entries
        .iter()
        .filter(|e| e.kind == kind)
        .map(|e| {
            let into = if e.sink == reservoir { e.amount } else { 0.0 };
            let out = if e.source == reservoir { e.amount } else { 0.0 };
            into - out
        })
        .sum()
}

fn synthetic_field(model: &PetroleumModel) -> PetroleumField {
    let analogue = &model.analogues[0];
    PetroleumField {
        deposit_id: 4_201,
        cell: (0, 0),
        analogue: analogue.name.clone(),
        ultimate_oil_m3: analogue.ultimate_oil_m3,
        ultimate_gas_gj: analogue.ultimate_gas_gj,
        produced_oil_m3: 0.0,
        produced_gas_gj: 0.0,
        tank_oil_m3: 0.0,
        tank_gas_gj: 0.0,
        leaked_kgc: 0.0,
        wells: 0,
        blowout_expectation: 0.0,
        blowouts: 0,
        produced_water_m3: 0.0,
        water_cut_depletion_slope: 0.0,
        blowout_spill_m3_per_event: 0.0,
        spill_oil_m3: 0.0,
    }
}

#[test]
fn petroleum_refinery_gas_plant_delivery_closes_carbon_oxygen_energy_and_money() {
    let models = ChainModels::load_default().expect("chain models load");
    let library = ReferenceLibrary::load(&default_reference_dir()).expect("reference library");
    let finance = FinanceReference::from_reference(&library).expect("finance");

    let mut chain = IndustryChain {
        fields: vec![synthetic_field(&models.petroleum)],
        ..IndustryChain::default()
    };
    let mut production_ledger = Ledger::new();
    let step = chain.step(86_400.0, &models, &mut production_ledger);
    assert!(step.refined_m3 > 0.0);
    assert!(step.sales_gas_gj > 0.0 && step.lpg_t > 0.0);
    assert!(chain.gas.sales_gj > 0.0 && chain.gas.lpg_t > 0.0);

    let mut economy =
        IslandEconomy::open(&finance, 288 * 36 * 3_600, 0, &[PETROLEUM]).expect("economy opens");
    economy
        .ledger
        .issue(0, Holder::Person("ext-buyer".into()), 500_000, "wallet")
        .expect("buyer funded");

    let kgc_before = chain.material_kgc(&models);
    let energy_before = chain.gas.energy_gj(&models.gas_plant);
    let mut delivery_ledger = Ledger::new();
    let wanted_sales = (chain.gas.sales_gj * 0.4).max(1e-3);
    let wanted_lpg = (chain.gas.lpg_t * 0.4).max(1e-6);
    let report = chain
        .settle_gas_delivery(
            &models,
            &mut economy,
            3_600,
            Some("ext-buyer"),
            wanted_sales,
            wanted_lpg,
            1_500.0,
            &mut delivery_ledger,
        )
        .expect("gas delivery settles");

    assert!(report.settled);
    assert!(report.total_cents > 0);
    assert!(report.delivery.energy_gj > 0.0);
    assert!(
        (chain.material_kgc(&models) - (kgc_before - report.delivery.total_kgc())).abs() < 1e-9
    );
    assert!(
        (chain.gas.energy_gj(&models.gas_plant) - (energy_before - report.delivery.energy_gj))
            .abs()
            < 1e-9
    );
    assert!(
        (net_flux(
            &delivery_ledger,
            Reservoir::MaterialCarbon,
            FluxKind::Carbon
        ) + report.delivery.total_kgc())
        .abs()
            < 1e-9
    );
    assert!(
        (net_flux(&delivery_ledger, Reservoir::AtmosCO2, FluxKind::Carbon)
            - report.delivery.total_kgc())
        .abs()
            < 1e-9
    );
    assert!(
        (net_flux(&delivery_ledger, Reservoir::AtmosO2, FluxKind::Oxygen)
            + report.delivery.total_kgc() * O2_PER_CARBON)
            .abs()
            < 1e-9
    );
    assert_eq!(
        economy.enterprise(PETROLEUM).expect("petro").month_income,
        report.total_cents
    );
    economy.ledger.audit().expect("money audit closes");

    // Exhausting remaining gas store never invents fuel; subsequent requests deliver 0.
    let mut exhaust_ledger = Ledger::new();
    let remaining_energy = chain.gas.energy_gj(&models.gas_plant);
    let drained = chain.deliver_gas_to_town_use(&models, 1.0e12, 1.0e12, &mut exhaust_ledger);
    assert!((drained.energy_gj - remaining_energy).abs() < 1e-9);
    assert_eq!(chain.gas.sales_gj, 0.0);
    assert_eq!(chain.gas.lpg_t, 0.0);
    assert_eq!(chain.gas.kgc(), 0.0);

    let zero_report = chain
        .settle_gas_delivery(
            &models,
            &mut economy,
            7_200,
            None,
            10.0,
            1.0,
            1_500.0,
            &mut exhaust_ledger,
        )
        .expect("empty gas store settles 0 cleanly");
    assert!(!zero_report.settled);
    assert_eq!(zero_report.total_cents, 0);
    assert_eq!(zero_report.delivery.energy_gj, 0.0);
}

#[test]
fn food_timber_estate_and_soil_nutrients_settle_into_material_ledger_and_economy() {
    let library = ReferenceLibrary::load(&default_reference_dir()).expect("reference library");
    let models = EnterpriseModels::from_reference(&library).expect("estate models");
    let finance = FinanceReference::from_reference(&library).expect("finance");

    // Derive a depleted soil nutrient modifier (< 1.0) from SoilNutrientState.
    let mut life = island();
    let area_m2 = life.domain.cell_area_m2(DomainLevel::Medium);
    let cols = life.domain.cols(DomainLevel::Medium);
    let mut soil = life.ecology.soil.clone().expect("island has soil");
    let biomes = life.ecology.biome_grid.data().to_vec();
    let cell = biomes
        .iter()
        .enumerate()
        .find(|(i, b)| {
            matches!(b, BiomeType::TemperateForest | BiomeType::Grassland) && soil.total(*i) > 0.0
        })
        .map(|(i, _)| i)
        .expect("vegetated cell");
    let nutrients = SoilNutrientState::with_min_modifier(&soil, 0.2);
    assert!((nutrients.npp_nutrient_modifier(&soil, cell) - 1.0).abs() < 1e-12);

    let zero_inputs = vec![SoilInputs::default(); biomes.len()];
    let bare = vec![false; biomes.len()];
    for _ in 0..8 {
        soil.step(1.0, &biomes, &zero_inputs, &bare);
    }
    let depleted_modifier = nutrients.npp_nutrient_modifier(&soil, cell);
    assert!((0.2..1.0).contains(&depleted_modifier));

    let config = MinimalStartConfig {
        fishery: Some((
            mk_engine::regional::industry::fishery::Resilience::Medium,
            1_000.0,
        )),
        ..MinimalStartConfig::default()
    };
    let mut healthy_estate =
        FoodTimberEstate::minimal_start(&models, config.clone()).expect("healthy estate");
    let mut depleted_estate =
        FoodTimberEstate::minimal_start(&models, config).expect("depleted estate");
    // Position fishery biomass at MSY (0.5 * k_t) so Schaefer surplus production is active.
    if let Some(fish) = healthy_estate.fishery.as_mut() {
        fish.biomass_t = 0.5 * fish.k_t;
    }
    if let Some(fish) = depleted_estate.fishery.as_mut() {
        fish.biomass_t = 0.5 * fish.k_t;
    }

    // Hands enough for the year's work.
    healthy_estate.record_work(1.0e4);
    depleted_estate.record_work(1.0e4);
    let at = (cell / cols, cell % cols);
    fn land(ecology: &mut RegionalEcologyState, cell: (usize, usize), area: f64) -> EstateLand<'_> {
        EstateLand {
            ecology,
            cell,
            cell_area_m2: area,
        }
    }

    let mut healthy_materials = MaterialLedger::new();
    let mut healthy_ledger = Ledger::new();
    let mut economy = IslandEconomy::open(&finance, YEAR_S as u64, 0, &["food_timber_estate"])
        .expect("economy opens");
    let market = EstateMarketSettlement {
        enterprise_name: "food_timber_estate".to_string(),
        buyer_id: None,
        plant_food_cents_per_kg: 120.0,
        meat_cents_per_kg: 500.0,
        wood_cents_per_kg: 30.0,
    };

    let healthy_report = healthy_estate
        .step_and_settle(
            &models,
            YEAR_S,
            10.0,
            1.0,
            land(&mut life.ecology, at, area_m2),
            &mut healthy_materials,
            &mut healthy_ledger,
            Some((&mut economy, 100, &market)),
        )
        .expect("healthy settlement succeeds");
    assert!(healthy_report.plant_food_settled_kg > 0.0);
    assert!(healthy_report.fish_settled_kg > 0.0);
    assert!(healthy_report.wood_settled_kg > 0.0);
    assert!(healthy_report.revenue_cents > 0);
    assert!(
        (healthy_materials.stock_kg(Material::PlantFood) - healthy_report.plant_food_settled_kg)
            .abs()
            < 1e-9
    );
    assert!(
        (healthy_materials.stock_kg(Material::Meat) - healthy_report.meat_settled_kg).abs() < 1e-9
    );
    assert!(
        (healthy_materials.stock_kg(Material::Wood) - healthy_report.wood_settled_kg).abs() < 1e-9
    );
    assert!(
        (healthy_materials.stock_of(Reservoir::MaterialCarbon)
            - net_flux(&healthy_ledger, Reservoir::MaterialCarbon, FluxKind::Carbon))
        .abs()
            < 1e-9
    );
    assert_eq!(
        economy
            .enterprise("food_timber_estate")
            .expect("enterprise")
            .month_income,
        healthy_report.revenue_cents
    );
    economy.ledger.audit().expect("money audit closes");
    healthy_estate
        .verify_conservation(&models)
        .expect("healthy estate conserved");

    let mut depleted_materials = MaterialLedger::new();
    let mut depleted_ledger = Ledger::new();
    let depleted_report = depleted_estate
        .step_and_settle(
            &models,
            YEAR_S,
            10.0,
            depleted_modifier,
            land(&mut life.ecology, at, area_m2),
            &mut depleted_materials,
            &mut depleted_ledger,
            None,
        )
        .expect("depleted settlement succeeds");
    assert!(depleted_report.plant_food_settled_kg < healthy_report.plant_food_settled_kg);
    depleted_estate
        .verify_conservation(&models)
        .expect("depleted estate conserved");

    // Insufficient buyer funds fail atomically without mutating estate, materials, or ledger.
    let broke_market = EstateMarketSettlement {
        enterprise_name: "food_timber_estate".to_string(),
        buyer_id: Some("penniless-buyer".to_string()),
        plant_food_cents_per_kg: 120.0,
        meat_cents_per_kg: 500.0,
        wood_cents_per_kg: 30.0,
    };
    let estate_snap = depleted_estate.clone();
    let materials_snap = depleted_materials.clone();
    let ledger_len = depleted_ledger.entries.len();
    let err = depleted_estate.step_and_settle(
        &models,
        YEAR_S / 4.0,
        1.0,
        1.0,
        land(&mut life.ecology, at, area_m2),
        &mut depleted_materials,
        &mut depleted_ledger,
        Some((&mut economy, 200, &broke_market)),
    );
    assert!(matches!(
        err,
        Err(EstateError::Economy(
            mk_engine::regional::economy::island::IslandEconomyError::Money(
                MoneyError::Insufficient { .. }
            )
        ))
    ));
    assert_eq!(depleted_estate, estate_snap);
    assert_eq!(depleted_materials, materials_snap);
    assert_eq!(depleted_ledger.entries.len(), ledger_len);
}

/// AGENTS.md: no invented stock and no instant work. The farm yields nothing
/// unworked, its yield is in proportion to the work, and the carbon in it
/// leaves the land it grew on.
#[test]
fn the_farm_yields_only_what_is_worked_and_only_from_its_land() {
    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let models = EnterpriseModels::from_reference(&library).unwrap();
    let life = island();
    let cell = find_buildable_cell(&life);
    let cell_area_m2 = life.domain.cell_area_m2(DomainLevel::Medium);
    let config = MinimalStartConfig {
        plantation_ha: 0.0,
        ..MinimalStartConfig::default()
    };
    let start = FoodTimberEstate::minimal_start(&models, config).unwrap();
    // 1 ha of dairy at 2.76 cows, 1 ha of wheat, two each of ewes, cows, sows.
    let year_hours = start.hours_per_year(&models);
    let expected = 2.76 * 42.0 + 19.0 + 2.0 * (4.0 + 12.12 + 24.0);
    assert!((year_hours - expected).abs() < 1e-9, "{year_hours}");

    let day = 86_400.0;
    let run = |hours: f64, bare: bool| {
        let mut estate = start.clone();
        estate.record_work(hours);
        let mut ecology = life.ecology.clone();
        if bare {
            *ecology.biomass_kgc_m2.get_mut(cell.0, cell.1) = 0.0;
        }
        let before = *ecology.biomass_kgc_m2.get(cell.0, cell.1);
        let (mut materials, mut ledger) = (MaterialLedger::new(), Ledger::new());
        let report = estate
            .step_and_settle(
                &models,
                day,
                0.0,
                1.0,
                EstateLand {
                    ecology: &mut ecology,
                    cell,
                    cell_area_m2,
                },
                &mut materials,
                &mut ledger,
                None,
            )
            .unwrap();
        let taken = (before - *ecology.biomass_kgc_m2.get(cell.0, cell.1)) * cell_area_m2;
        let made = materials.stock_of(Reservoir::MaterialCarbon);
        assert!((taken - made).abs() < 1e-6, "took {taken}, made {made}");
        assert!(ledger
            .entries
            .iter()
            .all(|e| e.source != Reservoir::OperatorIntervention));
        (report.plant_food_settled_kg, estate)
    };
    let day_hours = year_hours * day / YEAR_S;
    let (none, idle) = run(0.0, false);
    assert_eq!(none, 0.0, "nobody worked");
    assert_eq!(idle.behind_s, day);
    let (full, _) = run(day_hours, false);
    assert!(full > 0.0);
    let (half, _) = run(0.5 * day_hours, false);
    assert!((half - 0.5 * full).abs() < 1e-9 * full);
    let (over, _) = run(10.0 * day_hours, false);
    assert!(
        (over - full).abs() < 1e-9 * full,
        "no more than there is to do"
    );
    assert_eq!(run(day_hours, true).0, 0.0, "bare land yields nothing");
}

/// A company nobody has founded: the town's own Gem Power is there already.
const LINES: &str = "Town Lines";

#[test]
fn founding_town_payroll_enterprises_dividends_and_delinquency_work_for_native_and_external() {
    let mut life = island();
    let cell = find_buildable_cell(&life);
    let aria_id = admit_external(&mut life, "acct-aria", "Aria", BiologicalSex::Female, cell);

    // Enable soil nutrients & food-timber estate on IslandLife cleanly.
    life.enable_soil_nutrients(0.1).expect("soil nutrients");
    life.enable_food_timber_estate(MinimalStartConfig::default())
        .expect("food timber estate");

    // Register shared town/power enterprise and hire both a native and an external resident.
    life.apply_command(IslandCommand::NativeSocietyAction(
        mk_engine::regional::society::NativeSocietyCommand {
            inhabitant_id: "Gem-D".to_string(),
            action: SocietyAction::RegisterEnterprise {
                name: LINES.to_string(),
                initial_capital_cents: 100_000,
            },
        },
    ))
    .expect("Town Lines registered");

    // Native Gem-K and external Aria join Town Lines on equal minimum-or-higher wage terms.
    life.apply_command(IslandCommand::NativeSocietyAction(
        mk_engine::regional::society::NativeSocietyCommand {
            inhabitant_id: "Gem-D".to_string(),
            action: SocietyAction::OfferEmployment {
                offer_id: "power-offer-native".to_string(),
                enterprise: LINES.to_string(),
                candidate_id: "Gem-K".to_string(),
                hourly_cents: 3_500,
                admin: false,
            },
        },
    ))
    .expect("native offer");
    life.apply_command(IslandCommand::NativeSocietyAction(
        mk_engine::regional::society::NativeSocietyCommand {
            inhabitant_id: "Gem-K".to_string(),
            action: SocietyAction::AcceptEmployment {
                offer_id: "power-offer-native".to_string(),
            },
        },
    ))
    .expect("native accepts");

    life.apply_command(IslandCommand::NativeSocietyAction(
        mk_engine::regional::society::NativeSocietyCommand {
            inhabitant_id: "Gem-D".to_string(),
            action: SocietyAction::OfferEmployment {
                offer_id: "power-offer-ext".to_string(),
                enterprise: LINES.to_string(),
                candidate_id: aria_id.clone(),
                hourly_cents: 3_500,
                admin: false,
            },
        },
    ))
    .expect("external offer");
    life.apply_command(IslandCommand::ExternalSocietyAction(
        ExternalSocietyCommand {
            account_id: "acct-aria".to_string(),
            command_id: "accept-power-ext".to_string(),
            action: SocietyAction::AcceptEmployment {
                offer_id: "power-offer-ext".to_string(),
            },
        },
    ))
    .expect("external accepts");

    // Both native and external employees work timed shifts and earn KiwiSaver + wages.
    life.apply_command(IslandCommand::NativeTimedAction(NativeTimedActionCommand {
        inhabitant_id: "Gem-K".to_string(),
        request: TimedActionRequest::WorkEnterpriseShift {
            enterprise: LINES.to_string(),
            hours: 4.0,
        },
    }))
    .expect("Gem-K starts shift");
    life.apply_command(IslandCommand::ExternalTimedAction(
        ExternalTimedActionCommand {
            account_id: "acct-aria".to_string(),
            command_id: "aria-shift-1".to_string(),
            request: TimedActionRequest::WorkEnterpriseShift {
                enterprise: LINES.to_string(),
                hours: 4.0,
            },
        },
    ))
    .expect("Aria starts shift");
    advance_until_idle(&mut life, "Gem-K", 600);
    advance_until_idle(&mut life, &aria_id, 600);

    let aria_before = life
        .money
        .as_ref()
        .unwrap()
        .ledger
        .balance(&Holder::Person(aria_id.clone()));
    let lines_before = life.money.as_ref().unwrap().ledger.log().len();
    let gem_k_before = life
        .money
        .as_ref()
        .unwrap()
        .ledger
        .balance(&Holder::Person("Gem-K".to_string()));
    let payroll = life
        .apply_command(IslandCommand::RunEnterprisePayroll)
        .expect("payroll runs");
    // The town's own staff may have worked too, so others can be due with it.
    assert!(matches!(payroll, Applied::PaydayCalled { businesses } if businesses >= 1));
    let business = life.money.as_ref().unwrap().enterprise(LINES).unwrap();
    assert!(business.payroll_due_s.is_some());
    // The owner processes the pay: it is their work, and takes time.
    for _ in 0..4_320 {
        let business = life.money.as_ref().unwrap().enterprise(LINES).unwrap();
        if business.payroll_due_s.is_none() {
            break;
        }
        life.advance(STEP).expect("advance succeeds");
    }

    let money = life.money.as_ref().unwrap();
    assert_eq!(
        money.ledger.balance(&Holder::Person(aria_id.clone())),
        aria_before + 14_000
    );
    // On the same payday Gem-K, an owner, makes up what the clinic and the
    // school are short of (owner, 2026-12-28). They may also buy food while
    // the pay is processed, and nothing else.
    let gem_k = Holder::Person("Gem-K".to_string());
    let spent: i64 = money
        .ledger
        .log()
        .iter()
        .skip(lines_before)
        .filter(|t| {
            ["owners cover wages", "potatoes", "lamb"].contains(&t.memo.as_str())
                && matches!(&t.movement, Movement::Paid { from } if *from == gem_k)
        })
        .map(|t| t.cents)
        .sum();
    assert_eq!(money.ledger.balance(&gem_k), gem_k_before + 14_000 - spent);
    assert!(money.ledger.balance(&Holder::KiwiSaver(aria_id.clone())) > 0);
    assert!(money.ledger.balance(&Holder::KiwiSaver("Gem-K".into())) > 0);

    // Aria buys a town home via IslandLife::sell_home_to_villager and pays utility bills.
    life.sell_home_to_villager(&aria_id, 10_000, None, "town cottage")
        .expect("Aria buys home");
    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let tariffs = Tariffs::from_reference(&library).unwrap();
    let pay = PayReference::from_reference(&library).unwrap();

    // Revenue from utility bills generates monthly enterprise profit and dividends.
    {
        let economy = life.money.as_mut().unwrap();
        economy.register_enterprise("Gem Water");
        let mut meters = Meters::default();
        meters.record_electricity(1_000.0);
        meters.record_water(20.0);
        let mut p_acct = BillingAccount::new();
        let mut w_acct = BillingAccount::new();
        economy
            .settle_household_utility_bill(
                100_000,
                "Gem-D",
                &mut meters,
                &tariffs,
                &mut p_acct,
                &mut w_acct,
                LINES,
                "Gem Water",
                None,
            )
            .expect("utility bill settles");
        economy.enable_payroll(0);
        let month_end = economy.next_month_s;
        economy.call_scheduled_paydays(month_end);
        economy
            .run_all_payrolls(&pay, month_end)
            .expect("staff are paid");
        let closes = economy.advance(month_end, &pay).expect("month closes");
        assert!(!closes.is_empty());
        economy
            .ledger
            .audit()
            .expect("ledger closes after dividends");
    }

    // DelinquencyNotice + explicit housing manager eviction for unpaid tenancy.
    {
        let mut tenancy = Tenancy::new("Town Flat 1", &aria_id, 5_000);
        let mut meters = Meters::default();
        meters.record_electricity(50.0);
        let mut p_acct = BillingAccount::new();
        let mut w_acct = BillingAccount::new();
        let month_s = life.money.as_ref().unwrap().month_s;
        life.money
            .as_mut()
            .unwrap()
            .register_enterprise("Town Housing");
        life.settle_household_rent_and_bills(
            &mut tenancy,
            &mut meters,
            &mut p_acct,
            &mut w_acct,
            "Town Housing",
            LINES,
            "Gem Water",
            Some(0),
        )
        .expect("unpaid billing recorded");
        assert!(!tenancy.evicted, "world never auto-evicts");

        life.sim_time_s += month_s + 1;
        let notice = life
            .document_delinquency("Gem-D", &tenancy, &p_acct, &w_acct)
            .expect("accountant documents DelinquencyNotice");
        assert_eq!(notice.tenant, aria_id);
        assert!(life.execute_eviction("Gem-K", &notice, &mut tenancy));
        assert!(tenancy.evicted);
    }

    // Replay equivalence check on recorded commands.
    let mut replay_life = island();
    let aria_replay_id = admit_external(
        &mut replay_life,
        "acct-aria",
        "Aria",
        BiologicalSex::Female,
        cell,
    );
    assert_eq!(aria_replay_id, aria_id);
    replay_life
        .apply_command(IslandCommand::NativeSocietyAction(
            mk_engine::regional::society::NativeSocietyCommand {
                inhabitant_id: "Gem-D".to_string(),
                action: SocietyAction::RegisterEnterprise {
                    name: LINES.to_string(),
                    initial_capital_cents: 100_000,
                },
            },
        ))
        .unwrap();
    let replayed = replay_island(
        canon(),
        scenario(),
        replay_life.replay_log(),
        replay_life.tick,
    )
    .expect("replay succeeds");
    assert_eq!(replayed.state_digest(), replay_life.state_digest());
}
