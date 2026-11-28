//! The timber chain from plantation to house (Phase 4b Task 7b): harvest
//! never exceeds regrowth, and every tonne of carbon felled is in a mill
//! residue, the builder's stock or a house's frame.

use mk_engine::regional::industry::construction::{Builder, HouseModel};
use mk_engine::regional::industry::food_timber_estate::{
    EnterpriseModels, EstateError, FoodTimberEstate, MinimalStartConfig, YEAR_S,
};
use mk_engine::regional::industry::forestry::{Plantation, PlantationModel};
use mk_engine::regional::industry::sawmill::SawmillModel;

#[test]
fn a_century_of_forest_mill_and_builder_loses_no_carbon_and_overcuts_nothing() {
    let forest_model = PlantationModel::load_default().expect("the forestry pack loads");
    let mill = SawmillModel::load_default().expect("the construction pack loads");
    let house = HouseModel::load_default().expect("the construction pack loads");
    let mut forest = Plantation::even_aged_classes(&forest_model, 500.0);
    let mut builder = Builder::default();
    let mut residues_c = 0.0;

    let years = 100;
    let (mut logs_m3, mut sawn_m3, mut felled_c, mut products_c) = (0.0, 0.0, 0.0, 0.0);
    for year in 1..=years {
        let cut = forest.clearfell(&forest_model, year as f64);
        let carbon = cut * forest_model.carbon_t_per_m3();
        let out = mill.saw(cut);
        logs_m3 += cut;
        sawn_m3 += out[0];
        felled_c += carbon;
        let products = mill.carbon(carbon);
        products_c += products.iter().sum::<f64>();
        residues_c += products[1..].iter().sum::<f64>();
        builder.receive(out[0], products[0]);
        builder.build(&house);
    }

    let grown = forest.area_ha() * forest_model.mean_annual_increment() * years as f64;
    println!("{logs_m3:.0} m³ of logs, {sawn_m3:.0} m³ sawn, {felled_c:.0} t C");
    assert!(logs_m3 > 0.0 && logs_m3 <= grown);
    assert!((sawn_m3 * mill.roundwood_per_sawnwood - logs_m3).abs() < 1e-6 * logs_m3);
    assert!((products_c - felled_c).abs() < 1e-9 * felled_c);
    println!("{} houses framed", builder.houses);
    assert!(builder.houses > 0);
    let held = residues_c + builder.timber_carbon_t + builder.houses_carbon_t;
    assert!((held - felled_c).abs() < 1e-9 * felled_c);
}

#[test]
fn minimal_start_timber_chain_steps_deterministically_and_conserves_carbon() {
    let models = EnterpriseModels::load_default().expect("all industry packs load");
    let config = MinimalStartConfig {
        plantation_ha: 29.0,
        sawmill_capacity_m3_per_year: 200.0,
        ..MinimalStartConfig::default()
    };

    let mut estate_a =
        FoodTimberEstate::minimal_start(&models, config.clone()).expect("valid start");
    let mut estate_b = FoodTimberEstate::minimal_start(&models, config).expect("valid start");

    for _ in 0..10 {
        let step_a = estate_a.step(&models, YEAR_S, 0.0).expect("step ok");
        let step_b = estate_b.step(&models, YEAR_S, 0.0).expect("step ok");
        assert_eq!(step_a, step_b);
    }
    assert_eq!(estate_a, estate_b);
    // 29 ha * 486/29 ~ 486 m³/yr felled vs 200 m³/yr sawmill cap -> raw log backlog.
    assert!(estate_a.raw_logs_m3 > 0.0);
    assert!(estate_a.total_felled_m3 > 0.0);

    let report = estate_a.verify_conservation(&models).expect("conserved");
    assert!(report.timber_volume_residual_m3 < 1e-7 * report.timber_felled_m3);
    assert!(report.timber_carbon_residual_t < 1e-7 * report.timber_felled_carbon_t);
}

#[test]
fn expanding_sawmill_and_plantation_clears_backlog_and_conserves_carbon() {
    let models = EnterpriseModels::load_default().expect("all industry packs load");
    let config = MinimalStartConfig {
        plantation_ha: 29.0,
        sawmill_capacity_m3_per_year: 200.0,
        ..MinimalStartConfig::default()
    };
    let mut estate = FoodTimberEstate::minimal_start(&models, config).expect("valid start");

    for _ in 0..5 {
        estate.step(&models, YEAR_S, 0.0).expect("step ok");
    }
    assert!(estate.raw_logs_m3 > 0.0);

    assert!(matches!(
        estate.expand_sawmill(-10.0),
        Err(EstateError::InvalidInput(_))
    ));
    assert!(matches!(
        estate.expand_plantation(-5.0),
        Err(EstateError::InvalidInput(_))
    ));

    estate.expand_sawmill(2_000.0).expect("expand sawmill");
    estate.expand_plantation(20.0).expect("expand plantation");

    // Step one year: expanded sawmill clears the backlog and builds houses.
    let step = estate.step(&models, YEAR_S, 0.0).expect("step ok");
    assert!(step.logs_sawn_m3 > 200.0);
    assert_eq!(estate.raw_logs_m3, 0.0);
    assert!(estate.builder.houses > 0);

    let report = estate.verify_conservation(&models).expect("conserved");
    assert!(report.timber_volume_residual_m3 < 1e-7 * report.timber_felled_m3);
    assert!(report.timber_carbon_residual_t < 1e-7 * report.timber_felled_carbon_t);
}
