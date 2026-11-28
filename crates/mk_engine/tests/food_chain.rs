//! The food chain from the estate's farms (Phase 4b Task 7b): a year's
//! produce is the land's cited yield, however finely the year is stepped.

use mk_engine::regional::industry::farm::{Crop, Farm, FarmModel, CROPS};
use mk_engine::regional::industry::fishery::Resilience;
use mk_engine::regional::industry::food_processing::{ProcessingModel, Product};
use mk_engine::regional::industry::food_timber_estate::{
    EnterpriseModels, EstateError, FoodTimberEstate, MinimalStartConfig, YEAR_S,
};

#[test]
fn a_year_of_farming_in_daily_steps_yields_the_cited_year() {
    let model = FarmModel::load_default().expect("the agriculture pack loads");
    let farm = Farm {
        dairy_ha: 150.0,
        crops_ha: CROPS.iter().map(|&c| (c, 4.0)).collect(),
    };

    let whole = farm.produce(&model, 1.0);
    let (mut milk, mut crops) = (0.0, vec![0.0; CROPS.len()]);
    for _ in 0..365 {
        let day = farm.produce(&model, 1.0 / 365.0);
        milk += day.milksolids_kg;
        for (sum, (_, kg)) in crops.iter_mut().zip(&day.crops_kg) {
            *sum += kg;
        }
    }

    assert!((milk - whole.milksolids_kg).abs() < 1e-6 * whole.milksolids_kg);
    for ((crop, kg), sum) in whole.crops_kg.iter().zip(&crops) {
        assert!((kg - 4.0 * model.crop_kg_per_ha(*crop)).abs() < 1e-9 * kg);
        assert!((sum - kg).abs() < 1e-6 * kg, "{crop:?}");
    }
    assert!(whole.crops_kg.iter().any(|(c, _)| *c == Crop::Potatoes));
    assert_eq!(farm.area_ha(), 150.0 + 4.0 * CROPS.len() as f64);
}

#[test]
fn the_farm_s_wheat_and_milk_become_flour_and_butter_at_fao_s_rates() {
    let farm_model = FarmModel::load_default().expect("the agriculture pack loads");
    let mills = ProcessingModel::load_default().expect("the processing pack loads");
    let farm = Farm {
        dairy_ha: 100.0,
        crops_ha: vec![(Crop::Wheat, 10.0)],
    };
    let year = farm.produce(&farm_model, 1.0);

    let wheat = year.crops_kg[0].1;
    let milled = mills.mill(Crop::Wheat, wheat);
    let flour = milled
        .iter()
        .find(|p| p.0 == Product::WheatFlour)
        .unwrap()
        .1;
    assert!((flour - 0.78 * wheat).abs() < 1e-6 * wheat);
    assert!((milled.iter().map(|p| p.1).sum::<f64>() - wheat).abs() < 1e-6 * wheat);

    assert!((year.milk_kg - 276.0 * 4_593.0).abs() < 1e-6 * year.milk_kg);
    let butter = mills.dairy(Product::Butter, year.milk_kg);
    assert!((butter - 0.061 * year.milk_kg).abs() < 1e-6 * butter);
}

#[test]
fn minimal_start_food_and_fishery_chain_steps_deterministically_and_conserves_mass() {
    let models = EnterpriseModels::load_default().expect("all industry packs load");
    let config = MinimalStartConfig {
        fishery: Some((Resilience::Medium, 200.0)),
        ..MinimalStartConfig::default()
    };

    let mut estate_a =
        FoodTimberEstate::minimal_start(&models, config.clone()).expect("valid start");
    let mut estate_b = FoodTimberEstate::minimal_start(&models, config).expect("valid start");
    // Unexploited stock at carrying capacity has zero surplus growth; set
    // biomass to 0.5 * K (MSY) to exercise sustainable fishery harvest.
    estate_a.fishery.as_mut().unwrap().biomass_t = 100.0;
    estate_b.fishery.as_mut().unwrap().biomass_t = 100.0;

    // Minimal start: 1 ha dairy, 1 ha wheat, 2 breeding head each.
    assert_eq!(estate_a.farm.dairy_ha, 1.0);
    assert_eq!(estate_a.livestock.ewes, 2.0);
    assert_eq!(estate_a.livestock.cows, 2.0);
    assert_eq!(estate_a.livestock.sows, 2.0);

    // Step 3 years in quarterly increments so calves reach finishing age,
    // requesting more fish than MSY so the fishery caps catch at sustainable surplus.
    let quarter_s = YEAR_S / 4.0;
    for _ in 0..12 {
        let step_a = estate_a.step(&models, quarter_s, 100.0).expect("step ok");
        let step_b = estate_b.step(&models, quarter_s, 100.0).expect("step ok");
        assert_eq!(step_a, step_b);
    }
    assert_eq!(estate_a, estate_b);

    // Serde round-trip preserves exact state.
    let json = serde_json::to_string(&estate_a).expect("serialize");
    let decoded: FoodTimberEstate = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, estate_a);

    let report = estate_a.verify_conservation(&models).expect("conserved");
    assert!(report.food_input_kg > 0.0);
    assert!(report.food_residual_kg < 1e-7 * report.food_input_kg);
    assert!(estate_a.meat_store.lamb_kg > 0.0);
    assert!(estate_a.meat_store.beef_kg > 0.0);
    assert!(estate_a.meat_store.pork_kg > 0.0);
    assert!(estate_a.fish_landed_t > 0.0);
}

#[test]
fn expanding_farm_and_livestock_increases_output_and_preserves_conservation() {
    let models = EnterpriseModels::load_default().expect("all industry packs load");
    let mut estate = FoodTimberEstate::minimal_start(&models, MinimalStartConfig::default())
        .expect("valid start");

    let base_step = estate.step(&models, YEAR_S, 0.0).expect("year 1 ok");

    // Negative expansion is rejected.
    assert!(matches!(
        estate.expand_farm(-1.0, &[]),
        Err(EstateError::InvalidInput(_))
    ));
    assert!(matches!(
        estate.expand_livestock(0.0, -1.0, 0.0),
        Err(EstateError::InvalidInput(_))
    ));

    estate
        .expand_farm(9.0, &[(Crop::Oats, 5.0), (Crop::Potatoes, 2.0)])
        .expect("expand farm");
    estate
        .expand_livestock(18.0, 8.0, 8.0)
        .expect("expand livestock");

    let expanded_step = estate.step(&models, YEAR_S, 0.0).expect("year 2 ok");
    assert!(
        (expanded_step.milk_kg - 10.0 * base_step.milk_kg).abs() < 1e-6 * expanded_step.milk_kg
    );
    assert!(
        estate
            .processed_food_kg
            .get(&Product::RolledOats)
            .copied()
            .unwrap_or(0.0)
            > 0.0
    );
    assert!(
        estate
            .grain_store_kg
            .get(&Crop::Potatoes)
            .copied()
            .unwrap_or(0.0)
            > 0.0
    );

    // Step another year so the expanded calf cohort finishes (20 months).
    estate.step(&models, YEAR_S, 0.0).expect("year 3 ok");
    let report = estate.verify_conservation(&models).expect("conserved");
    assert!(report.food_residual_kg < 1e-7 * report.food_input_kg);
}
