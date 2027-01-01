//! The oil chain runs on the island (WORK_REMAINING.md §4b-4c, D16, D58):
//! the fields produce, the refinery distils their crude, and the depot
//! tops the estate's diesel up from the refinery's distillate. Every step
//! is audited with the island's materials, and the chain is saved and
//! restored with the island.

use std::path::PathBuf;
use std::sync::Arc;

use mk_core::canon::CanonLocked;
use mk_engine::regional::energy::FuelKind;
use mk_engine::regional::industry::petroleum::{PetroleumField, PetroleumModel};
use mk_engine::regional::life::IslandLife;
use mk_island::IslandScenario;

fn repo(p: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(p)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap())
}

fn small_island() -> IslandLife {
    let mut scenario =
        IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
    scenario.estate_patch.tree_cap = 50;
    scenario.profile = mk_island::IslandProfile::test_small();
    let mut seed = [0u8; 32];
    seed[..4].copy_from_slice(&16u32.to_le_bytes());
    scenario.seed = seed;
    scenario.canon_path = repo("fixtures/island/canon.json");
    scenario.spin_up_years = 0;
    IslandLife::bootstrap(scenario, canon()).unwrap()
}

/// The small test island may have no petroleum; give it a field the size
/// of the packs' first New Zealand analogue so the chain has crude to run.
fn with_a_field(life: &mut IslandLife) {
    let chain = life.industry.as_mut().expect("the chain is installed");
    if !chain.fields.is_empty() {
        return;
    }
    let model = PetroleumModel::load_default().unwrap();
    let analogue = &model.analogues[0];
    chain.fields.push(PetroleumField {
        deposit_id: 9_999,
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
    });
}

#[test]
fn the_chain_refines_and_the_depot_tops_the_estate_diesel_up_with_audited_books() {
    let mut life = small_island();
    with_a_field(&mut life);
    let full = life.scenario.estate_energy.diesel_litres;
    // Most of the estate's diesel has been used.
    for store in &mut life.energy.fuel_stores {
        if store.fuel == FuelKind::Diesel {
            store.litres = 0.25 * full;
        }
    }
    let audits = life.audits_closed;
    for _ in 0..48 {
        life.advance(3_600).unwrap();
    }
    assert!(
        life.audits_closed > audits,
        "the chain's steps were audited"
    );
    let chain = life.industry.as_ref().unwrap();
    assert!(chain.refined_m3 > 0.0, "crude was refined");
    let diesel = life
        .energy
        .fuel_stores
        .iter()
        .find(|s| s.fuel == FuelKind::Diesel)
        .unwrap();
    // The depot fills the store back to the scenario's starting fill; the
    // generator may since have burned a little of it.
    assert!(
        diesel.litres <= full + 1e-6,
        "{} of {full} L",
        diesel.litres
    );
    assert!(diesel.litres > 0.9 * full, "{} of {full} L", diesel.litres);
    assert!(diesel.island.litres > 0.0 && diesel.island.litres <= diesel.litres);
    assert!(diesel.island.kgc > 0.0);
    // Island diesel carries close to diesel's carbon per litre: the
    // refinery's IPCC gas-oil carbon against the estate's C12H23.
    let per_litre = diesel.island.kgc / diesel.island.litres;
    let bought = FuelKind::Diesel.carbon_kg_per_litre();
    assert!(
        (per_litre / bought - 1.0).abs() < 0.1,
        "{per_litre} kg C/L against {bought}"
    );
}

#[test]
fn the_chain_is_saved_and_restored_with_the_island() {
    let mut life = small_island();
    with_a_field(&mut life);
    for _ in 0..6 {
        life.advance(3_600).unwrap();
    }
    let digest = life.state_digest();
    let json = serde_json::to_string(&life.snapshot()).unwrap();
    let restored = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(restored.industry, life.industry);
    assert_eq!(restored.state_digest(), digest);
}

#[test]
fn an_island_saved_before_the_chain_ran_surveys_it_on_restore() {
    let life = small_island();
    let mut snapshot = life.snapshot();
    snapshot.industry = None;
    let mut json = serde_json::to_value(&snapshot).unwrap();
    json.as_object_mut().unwrap().remove("industry");
    let restored = IslandLife::restore(canon(), serde_json::from_value(json).unwrap()).unwrap();
    assert_eq!(restored.industry, life.industry);
}

#[test]
fn refinery_campaigns_pause_when_tanks_are_full_and_expand_from_minimal_capacity() {
    use mk_core::flux::Ledger;
    use mk_engine::regional::industry::chain::{ChainModels, DEFAULT_REFINERY_BBL_PER_DAY};
    use mk_engine::regional::industry::refinery::Product;

    let mut life = small_island();
    with_a_field(&mut life);
    let models = ChainModels::load_default().unwrap();

    // Start tiny (50 bbl/day) with tight product tank caps.
    {
        let chain = life.industry.as_mut().unwrap();
        chain.nameplate_bbl_per_day = Some(50.0);
        chain.max_store_t = Some([1.0, 2.0, 2.0, 2.0]);
        assert_eq!(chain.effective_nameplate_bbl_per_day(&models), 50.0);
    }

    let mut paused_once = false;
    for _ in 0..72 {
        life.advance(3_600).unwrap();
        if life.industry.as_ref().unwrap().tanks_full() {
            paused_once = true;
            break;
        }
    }
    assert!(paused_once, "tanks should fill at small cap");
    let refined_at_pause = life.industry.as_ref().unwrap().refined_m3;
    // Stepping while tanks are full refines nothing.
    let mut ledger = Ledger::new();
    let paused_step = life
        .industry
        .as_mut()
        .unwrap()
        .step(3_600.0, &models, &mut ledger);
    assert_eq!(paused_step.refined_m3, 0.0);
    assert_eq!(life.industry.as_ref().unwrap().refined_m3, refined_at_pause);

    // Draw down the full tanks and expand nameplate at founders' expense.
    {
        let chain = life.industry.as_mut().unwrap();
        for p in [
            Product::RefineryGas,
            Product::Naphtha,
            Product::Distillate,
            Product::Residue,
        ] {
            let _ = chain.take(p, 100.0);
        }
        assert!(!chain.tanks_full());
        let expanded = chain.expand_nameplate(100.0, DEFAULT_REFINERY_BBL_PER_DAY);
        assert_eq!(expanded, 150.0);
    }
    if let Some(economy) = life.money.as_mut() {
        economy.register_enterprise(mk_engine::regional::economy::island::PETROLEUM);
        economy
            .fund_capital_expansion(
                0,
                mk_engine::regional::economy::island::PETROLEUM,
                50_000,
                "refinery expansion",
            )
            .unwrap();
        economy.ledger.audit().unwrap();
    }
    life.advance(3_600).unwrap();
    assert!(
        life.industry.as_ref().unwrap().refined_m3 > refined_at_pause,
        "refining resumes once tanks are drawn down"
    );
}

#[test]
fn food_timber_estate_steps_and_restores_inside_island_life_without_changing_disabled_digest() {
    use mk_engine::regional::industry::food_timber_estate::MinimalStartConfig;

    let baseline = small_island();
    let baseline_digest = baseline.state_digest();

    let mut enabled = small_island();
    assert!(enabled.food_timber.is_none());
    assert_eq!(enabled.state_digest(), baseline_digest);

    enabled
        .enable_food_timber_estate(MinimalStartConfig::default())
        .unwrap();
    assert_ne!(enabled.state_digest(), baseline_digest);

    enabled.advance(3_600).unwrap();
    let unworked = enabled.food_timber.as_ref().unwrap();
    assert_eq!(unworked.processed_food_kg.values().sum::<f64>(), 0.0);
    for _ in 0..24 {
        enabled.food_timber.as_mut().unwrap().record_work(1.0);
        enabled.advance(3_600).unwrap();
    }
    let estate_before = enabled.food_timber.as_ref().unwrap();
    assert!(
        estate_before.processed_food_kg.values().sum::<f64>() > 0.0
            || estate_before.raw_logs_m3 > 0.0
    );

    let digest = enabled.state_digest();
    let json = serde_json::to_string(&enabled.snapshot()).unwrap();
    let mut restored = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(restored.state_digest(), digest);

    restored.advance(3_600).unwrap();
    assert_ne!(restored.state_digest(), digest);
}

#[test]
fn slice_9_hot_water_soil_nutrients_economy_and_job_choice_preserve_disabled_digest() {
    use mk_engine::regional::choice::{EnterpriseJob, JobDecision, Work};
    use mk_engine::regional::economy::market::Meters;
    use mk_engine::regional::economy::money::{BillingAccount, Holder};
    use mk_engine::regional::town;
    use mk_engine::regional::wood_burner::HotWaterCylinder;

    let baseline = small_island();
    let baseline_digest = baseline.state_digest();

    let mut life = small_island();
    assert!(life.hot_water.is_none());
    assert!(life.soil_nutrients.is_some(), "on every island");
    assert_eq!(life.state_digest(), baseline_digest);

    life.enable_hot_water_cylinder(
        HotWaterCylinder::new(180.0, 20.0, 15.0, 85.0, 18.0, 1.5).unwrap(),
    );
    life.enable_soil_nutrients(0.1).unwrap();
    assert_ne!(life.state_digest(), baseline_digest);

    // Register power & water enterprises, fund buyer, settle utility bill & home sale.
    let buyer = life
        .humans
        .registry
        .iter()
        .next()
        .unwrap()
        .agent_id()
        .to_string();
    {
        let money = life.money.as_mut().unwrap();
        money.register_enterprise(town::POWER);
        money.register_enterprise("water");
        if buyer != "gem-d" {
            money
                .ledger
                .issue(0, Holder::Person(buyer.clone()), 100_000, "initial balance")
                .unwrap();
        }
    }
    let mut meters = Meters::default();
    meters.record_electricity(10.0);
    meters.record_water(2.0);
    let mut power_bill = BillingAccount::new();
    let mut water_bill = BillingAccount::new();
    let settlement = life
        .settle_household_utility_bill(
            &buyer,
            &mut meters,
            &mut power_bill,
            &mut water_bill,
            town::POWER,
            "water",
            None,
        )
        .unwrap();
    assert!(settlement.electricity_paid + settlement.water_paid > 0);
    life.sell_home_to_villager(&buyer, 10_000, None, "cottage purchase")
        .unwrap();

    // Advance one hour so hot water is exercised, then evaluate a job choice
    // by somebody whose will was made as the island makes one: at first use.
    life.advance(3_600).unwrap();
    let worker = "Gem-K".to_string();
    let seed = life.scenario.seed;
    life.wills.of(&seed, &worker, 0.5);
    let decision = life.choose_enterprise_job_for(
        &worker,
        &[EnterpriseJob {
            id: "power-op".into(),
            work: Work::ServeTown,
            wage_need: 0.8,
            effort: 0.2,
            is_current: false,
        }],
        -10.0,
    );
    assert!(matches!(decision, Some(JobDecision::Take(_))));

    let digest = life.state_digest();
    let json = serde_json::to_string(&life.snapshot()).unwrap();
    let restored = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(restored.state_digest(), digest);
}

#[test]
fn slice_10_hydro_states_staff_cottages_and_soil_nutrient_npp_preserve_disabled_digest() {
    use mk_engine::regional::estate_layout::StaffCottageSpec;

    let baseline = small_island();
    let baseline_digest = baseline.state_digest();

    let mut life = small_island();
    assert!(
        !life.staff_cottages.is_empty(),
        "the estate houses its staff"
    );
    // Every plant's hours are counted, and none has run yet.
    assert_eq!(life.hydro_plant_states.len(), life.energy.hydro.len());
    assert!(life.hydro_plant_states.iter().all(|s| s.wear == 0.0));
    assert_eq!(life.state_digest(), baseline_digest);

    life.enable_soil_nutrients(0.1).unwrap();
    life.enable_hydro_plant_states(10_000.0, 50.0, 0.25);
    let cottages = life.staff_cottages.len();
    life.place_staff_cottages(
        &[StaffCottageSpec {
            label: "Cottage 1".into(),
            bedrooms: 2,
            occupant_ids: vec!["worker-1".into()],
        }],
        None,
    )
    .unwrap();
    assert_eq!(life.staff_cottages.len(), cottages + 1);
    assert_eq!(life.hydro_plant_states.len(), life.energy.hydro.len());
    assert_ne!(life.state_digest(), baseline_digest);

    // Advance 6 hours so both hourly hydro state stepping and 6-hourly
    // soil-nutrient NPP coupling execute.
    life.advance(21_600).unwrap();

    let digest = life.state_digest();
    let json = serde_json::to_string(&life.snapshot()).unwrap();
    let restored = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(restored.state_digest(), digest);
}

#[test]
fn slice_13_diurnal_wind_and_energy_ledger_preserve_disabled_digest() {
    use mk_engine::regional::energy::EnergyStep;
    use mk_engine::regional::weather::DiurnalWindConfig;

    let baseline = small_island();
    let baseline_digest = baseline.state_digest();

    let mut life = small_island();
    assert!(life.diurnal_wind.is_none());
    assert_eq!(life.state_digest(), baseline_digest);

    life.enable_diurnal_winds(DiurnalWindConfig::default());
    assert_ne!(life.state_digest(), baseline_digest);

    life.advance(3_600).unwrap();
    let digest = life.state_digest();
    let json = serde_json::to_string(&life.snapshot()).unwrap();
    let restored = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(restored.state_digest(), digest);

    let step = EnergyStep {
        demand_kwh: 5.0,
        hydro_used_kwh: 3.0,
        hydro_dumped_kwh: 1.0,
        line_loss_kwh: 0.2,
        solar_used_kwh: 2.0,
        solar_curtailed_kwh: 0.5,
        battery_discharged_kwh: 0.0,
        generator_kwh: 0.0,
        fuel_burned_litres: 0.0,
        unmet_kwh: 0.0,
    };
    let ledger = life.audit_energy_step(2.5, &step, 3_600.0).unwrap();
    assert!(ledger.total_residual_j().abs() < 1e-6);
}

#[test]
fn a_refinery_stopped_by_residue_nobody_buys_starts_again_when_the_diesel_runs_low() {
    use mk_engine::regional::industry::chain::ChainModels;
    use mk_engine::regional::industry::refinery::Product;

    let models = ChainModels::load_default().unwrap();
    let mut life = small_island();
    with_a_field(&mut life);
    life.industry.as_mut().unwrap().max_store_t = Some([1.0e9, 100.0, 100.0, 50.0]);
    while !life.industry.as_ref().unwrap().tanks_full() {
        life.advance(3_600).unwrap();
    }
    // PRODUCTS order: refinery gas, naphtha, distillate, residue.
    let held = life.industry.as_ref().unwrap().store_t;
    println!("stopped holding {held:?} t");
    assert!(held[3] >= 50.0, "the residue is what fills");
    assert!(held[2] > 10.0, "with diesel in hand");
    let refined = life.industry.as_ref().unwrap().refined_m3;

    // With diesel still in hand it stays stopped and keeps its residue.
    for _ in 0..24 {
        life.advance(3_600).unwrap();
    }
    let chain = life.industry.as_ref().unwrap();
    assert_eq!(chain.refined_m3, refined);
    assert_eq!((chain.returned_t, chain.store_t[3]), (0.0, held[3]));

    // Everybody's diesel runs down, burned through the island's own books.
    let mut ledger = mk_core::flux::Ledger::new();
    let chain = life.industry.as_mut().unwrap();
    let (_, sold_kgc) = chain.take(Product::Distillate, 1.0e9);
    let before = chain.material_kgc(&models);
    let made = chain.step(3_600.0, &models, &mut ledger);
    assert!(sold_kgc > 0.0 && made.returned_kgc > 0.0);
    assert!(made.refined_m3 > 0.0, "it starts again");
    assert_eq!(chain.returned_t, held[3]);
    // What left the tanks went into the crust, to the kilogram.
    let into = |r: mk_core::flux::Reservoir| -> f64 {
        ledger
            .entries()
            .iter()
            .filter(|e| e.kind == mk_core::flux::FluxKind::Carbon)
            .map(|e| {
                f64::from(u8::from(e.sink == r)) * e.amount
                    - f64::from(u8::from(e.source == r)) * e.amount
            })
            .sum()
    };
    let change = chain.material_kgc(&models) - before;
    assert!((change - into(mk_core::flux::Reservoir::MaterialCarbon)).abs() < 1.0e-3);

    // It carries on inside the island, whose audits close every step.
    let mut life = small_island();
    with_a_field(&mut life);
    life.industry.as_mut().unwrap().max_store_t = Some([1.0e9, 50.0, 1.0e4, 50.0]);
    for _ in 0..24 * 10 {
        life.advance(3_600).unwrap();
    }
    let chain = life.industry.as_ref().unwrap();
    println!("returned {} t in ten days", chain.returned_t);
    assert!(chain.returned_t > 50.0, "it is stopped more than once");
}
