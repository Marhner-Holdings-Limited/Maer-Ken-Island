//! What the owner decided, looked for on a freshly started island. A part
//! that is written and tested but never put on the island fails here.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::flux::Ledger;
use mk_core::human::BiologicalSex;
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::energy::FuelKind;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::materials::{composition, Material};
use mk_engine::regional::property::estate_block;
use mk_engine::regional::town::{
    household_of, is_on_the_estate, BANK, ESTATE_FARM, ESTATE_HOUSE, FORESTRY, HOMES, POWER,
};
use mk_island::{DomainLevel, IslandProfile, IslandScenario};

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"))
}

/// The island everybody is given, but for the years its weather is spun up.
fn started() -> IslandLife {
    static STARTED: OnceLock<IslandLifeSnapshot> = OnceLock::new();
    let snapshot = STARTED.get_or_init(|| {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.profile = IslandProfile::test_small();
        scenario.seed = [0; 32];
        scenario.seed[0] = 16;
        scenario.canon_path = repo("fixtures/island/canon.json");
        scenario.spin_up_years = 0;
        scenario.estate_patch.tree_cap = 50;
        IslandLife::bootstrap(scenario, canon())
            .expect("the island starts")
            .snapshot()
    });
    IslandLife::restore(canon(), snapshot.clone()).expect("the island restores")
}

fn stands(life: &IslandLife, id: &str) -> (usize, usize) {
    let at = life.humans.registry.get_human(id).expect("alive").position;
    (at.row as usize, at.col as usize)
}

/// The households of the estate's staff.
fn staff_households(life: &IslandLife) -> BTreeSet<String> {
    let businesses = &life.money.as_ref().unwrap().enterprises;
    businesses
        .iter()
        .filter(|e| is_on_the_estate(&e.name))
        .flat_map(|e| &e.staff)
        .map(|s| household_of(&s.person).expect("a household").to_string())
        .collect()
}

#[test]
fn the_estate_is_as_big_as_pukekohe_and_the_town_starts_at_its_edge() {
    let life = started();
    let land: BTreeSet<_> = life.placed.land.iter().copied().collect();
    assert_eq!(land.len(), life.placed.land.len(), "no cell twice");
    for cell in estate_block(life.placed.location) {
        assert!(land.contains(&cell), "the house stands on it");
    }
    let km2 = land.len() as f64 * life.domain.cell_area_m2(DomainLevel::Medium) / 1.0e6;
    let cell_km2 = life.domain.cell_area_m2(DomainLevel::Medium) / 1.0e6;
    assert!((km2 - 31.028).abs() <= 0.5 * cell_km2, "{km2} km2");
    let town = life.town_cell.expect("a town");
    assert!(!land.contains(&town));
    assert!(
        land.iter()
            .any(|c| c.0.abs_diff(town.0) + c.1.abs_diff(town.1) == 1),
        "the town borders the estate"
    );
}

#[test]
fn the_estates_staff_live_in_their_own_cottages_on_the_estate_rent_free() {
    let life = started();
    let farm = life.farm_cell().expect("a farm");
    assert!(estate_block(life.placed.location).contains(&farm));
    let staff = staff_households(&life);
    assert_eq!(life.staff_cottages.len(), staff.len(), "one each");
    let house = life.placed.layout.buildings.iter().map(|b| b.rect_m);
    let house: Vec<_> = house.collect();
    for (i, cottage) in life.staff_cottages.iter().enumerate() {
        assert!((2..=3).contains(&cottage.bedrooms));
        let apart = |r: &mk_engine::regional::estate_layout::Rect| !r.intersects(&cottage.rect_m);
        assert!(house.iter().all(apart), "clear of the founders' buildings");
        assert!(life.staff_cottages[i + 1..]
            .iter()
            .all(|c| apart(&c.rect_m)));
    }
    let housing = life.housing.as_ref().expect("homes");
    for (household, members) in life.town_households() {
        let home = housing.homes.iter().find(|h| h.household == household);
        let home = home.expect("a home");
        assert_eq!(home.on_estate, staff.contains(&household), "{household}");
        assert_eq!(home.tenancy.rent_cents_per_month, 0);
        let lives = if home.on_estate {
            farm
        } else {
            life.town_cell.unwrap()
        };
        for id in members {
            assert_eq!(stands(&life, &id), lives, "{id}");
        }
    }
}

/// Gem-D owns every business and, since nobody has bought one yet, every home,
/// and starts with twenty million dollars.
#[test]
fn gem_d_owns_every_business_and_every_home_and_has_twenty_million() {
    let life = started();
    let money = life.money.as_ref().unwrap();
    assert!(!money.enterprises.is_empty());
    let gem_d = [(Holder::Person("Gem-D".into()), 1.0)];
    for business in &money.enterprises {
        assert_eq!(business.shareholders, gem_d, "{}", business.name);
    }
    assert_eq!(money.owners, gem_d);
    assert_eq!(money.ledger.issued(), 2_000_000_000);
    assert_eq!(money.ledger.balance(&gem_d[0].0), 2_000_000_000);
    let homes = &life.housing.as_ref().expect("homes").homes;
    assert!(homes.iter().all(|h| h.owner.is_none()));
}

/// Only the founders and their children live in the founders' house: everybody
/// else has a home in the town or a cottage of their own.
#[test]
fn nobody_but_the_founders_lives_in_their_house() {
    let life = started();
    let households = life.town_households();
    let housed: BTreeSet<&String> = households.values().flatten().collect();
    let in_the_house: BTreeSet<String> = life
        .humans
        .registry
        .iter()
        .map(|h| h.agent_id().to_string())
        .filter(|id| !housed.contains(id))
        .collect();
    assert_eq!(in_the_house, ["Gem-D", "Gem-K"].map(String::from).into());
}

#[test]
fn a_supervisor_and_his_wife_run_the_farm() {
    let life = started();
    let farm = life.money.as_ref().unwrap().enterprise(ESTATE_FARM);
    let best_paid = farm.unwrap().staff.iter().max_by_key(|s| s.hourly_cents);
    let supervisor = &best_paid.expect("staff").person;
    let person = |id: &str| life.humans.registry.get_human(id).expect("alive");
    assert_eq!(*person(supervisor).biological_sex(), BiologicalSex::Male);
    let wife = format!("{}-1", household_of(supervisor).unwrap());
    assert_eq!(*person(&wife).biological_sex(), BiologicalSex::Female);
}

/// The farm's yield, if its staff do the work, against what everybody burns.
#[test]
fn the_farm_is_laid_out_to_feed_everybody_on_the_island() {
    let life = started();
    let farm = life.stall.as_ref().expect("a farm");
    let hectares: f64 = farm.garden.farm.crops_ha.iter().map(|(_, ha)| ha).sum();
    let grown_kgc =
        hectares * (10_730.0 - 1_592.1) * composition(Material::PlantFood).carbon_per_kg;
    // 2,000 kcal a day each, children included, at the ledger's 0.0957 kg C
    // for 1,000 kcal of what a body burns.
    let people = life.humans.registry.iter().count() as f64;
    // One crop has to last the island's own year.
    let days = canon().orbital_period_s / 86_400.0;
    let eaten_kgc = people * days * 2.0 * 0.0957;
    eprintln!(
        "{people} people, {hectares} ha of potatoes: {grown_kgc:.0} kg C grown, {eaten_kgc:.0} eaten"
    );
    assert!(grown_kgc > eaten_kgc, "{grown_kgc} against {eaten_kgc}");
}

/// One maid and two kitchen staff, who really do the house's work.
#[test]
fn the_founders_house_has_a_maid_and_kitchen_staff_who_cook_and_clean() {
    let mut life = started();
    let house = life.money.as_ref().unwrap().enterprise(ESTATE_HOUSE);
    let staff: Vec<String> = house
        .expect("the house's staff")
        .staff
        .iter()
        .map(|s| s.person.clone())
        .collect();
    assert_eq!(staff.len(), 3);
    let cooked = |life: &IslandLife| {
        let burner = life.wood_burner.as_ref().unwrap();
        burner.kitchen.cooked_kg > 0.0 || burner.kitchen.on_the_stove.is_some()
    };
    // Logs from the estate's own trees, not split, and food in the pantry.
    let cell = life.placed.location;
    let area = life.domain.cell_area_m2(DomainLevel::Medium);
    for (material, kg) in [(Material::Wood, 200.0), (Material::PlantFood, 50.0)] {
        life.materials
            .gather_biotic(
                material,
                kg,
                &mut life.ecology,
                cell,
                area,
                &mut Ledger::new(),
            )
            .expect("the estate has trees");
    }
    let worked = |life: &IslandLife| -> f64 {
        let house = life.money.as_ref().unwrap().enterprise(ESTATE_HOUSE);
        house.unwrap().staff.iter().map(|s| s.hours_unpaid).sum()
    };
    let (mut cleaned, mut meals) = (false, false);
    let mut waiting = 0.0;
    for _ in 0..3 * 24 * 60 {
        life.advance(60).expect("the island runs");
        let now = life.housing.as_ref().unwrap().founders_housework_s();
        cleaned |= now < waiting;
        waiting = now;
        meals |= cooked(&life);
    }
    assert!(worked(&life) > 8.0, "{} h in three days", worked(&life));
    assert!(cleaned, "somebody cleaned");
    assert!(life.split_wood_kg > 0.0, "somebody split firewood");
    assert!(meals, "somebody cooked");
}

/// Beef, dairy, sheep and pigs, with herds that keep themselves going.
#[test]
fn the_farm_has_cattle_pigs_and_sheep_and_sells_their_milk_and_meat() {
    let mut life = started();
    let stock = &life.stall.as_ref().unwrap().garden.livestock;
    let milked = life.stall.as_ref().unwrap().garden.farm.dairy_ha * 2.76;
    assert!(milked >= 2.0 - 1e-9, "{milked} cows milked");
    assert!((stock.cows + milked - 34.0).abs() < 1e-9);
    assert_eq!((stock.bulls, stock.boars, stock.rams), (20.0, 20.0, 20.0));
    assert_eq!((stock.sows, stock.ewes), (34.0, 34.0));
    let farm = life
        .money
        .as_ref()
        .unwrap()
        .enterprise(ESTATE_FARM)
        .unwrap();
    println!("{} on the farm", farm.staff.len());
    let diesel = life.energy.stored_litres(FuelKind::Diesel);
    let feed_kg = life.stall.as_ref().unwrap().feed_kg;
    let vegetables_kg = life.stall_vegetables_kg();
    assert!(vegetables_kg > 1_000.0, "{vegetables_kg} kg of vegetables");
    let (mut ate_milk, mut bought_vegetables) = (false, false);
    for _ in 0..21 * 24 {
        life.advance(3_600).expect("the island runs");
        let has = |food| {
            let mut town = life.townsfolk.iter();
            town.any(|id| life.society.holding(id, food) > 0.0)
        };
        ate_milk |= has(Material::Milk);
        bought_vegetables |= has(Material::Vegetables);
    }
    let stall = life.stall.as_ref().unwrap();
    println!(
        "after three weeks: milk {:.1} kg, meat {:.1} kg, feed {:.0} of {feed_kg:.0} kg, {:.0} ha of barley, diesel {:.0} of {diesel:.0} L",
        life.stall_milk_kg(),
        life.stall_meat_kg(),
        stall.feed_kg,
        stall.garden.feed_ha,
        life.energy.stored_litres(FuelKind::Diesel),
    );
    assert!(stall.garden.fresh_milk_kg > 0.0, "cows were milked");
    assert!(stall.garden.meat_store.pork_kg > 0.0, "a pig was killed");
    assert!(ate_milk, "somebody bought milk");
    assert!(bought_vegetables, "somebody bought vegetables");
    println!(
        "vegetables {:.0} of {vegetables_kg:.0} kg",
        life.stall_vegetables_kg()
    );
    assert!(stall.feed_kg > 0.8 * feed_kg, "the barley keeps up");
}

/// Somebody runs the power and oil plants, lets the homes, keeps the books
/// and works the woods, and each does it from the first days.
#[test]
fn the_towns_utilities_and_homes_have_people_who_run_them() {
    let mut life = started();
    let business = |life: &IslandLife, name: &str| {
        let money = life.money.as_ref().unwrap();
        money.enterprise(name).expect("a business").clone()
    };
    for name in [POWER, HOMES, BANK, FORESTRY] {
        assert_eq!(business(&life, name).staff.len(), 1, "{name}");
    }
    let accountant = business(&life, BANK).staff[0].person.clone();
    for name in [HOMES, POWER, ESTATE_FARM] {
        assert_eq!(
            life.payroll_processors(name),
            std::slice::from_ref(&accountant)
        );
    }
    let manager = business(&life, HOMES).staff[0].person.clone();
    assert_eq!(life.housing_managers(), [manager]);
    for _ in 0..6 * 24 * 60 {
        life.advance(60).expect("the island runs");
    }
    for name in [POWER, HOMES, BANK, FORESTRY] {
        let hours = business(&life, name).staff[0].hours_unpaid;
        println!("{name}: {hours:.1} h in six days");
        assert!(hours > 0.0, "nobody has worked at {name}");
        assert!(!life.is_neglected(name));
    }
}

/// The sea round a new island holds the fish of a surveyed New Zealand shelf,
/// enough to fish and not so many that they cannot be fished out.
#[test]
fn there_are_fish_in_the_sea_to_be_caught() {
    let life = started();
    let stock = &life.actions.fishery.as_ref().expect("fish").stock;
    let sea_km2 = life
        .physical
        .geophysics
        .land_mask
        .data()
        .iter()
        .filter(|land| !**land)
        .count() as f64
        * life.domain.cell_area_m2(DomainLevel::Medium)
        / 1.0e6;
    let t_per_km2 = stock.biomass_t / sea_km2;
    println!("{} t of fish in {sea_km2} km2 of sea", stock.biomass_t);
    // 27,325 t over 23,339 km2, and only where the sea is as deep as there.
    assert!(t_per_km2 > 0.0 && t_per_km2 <= 27_325.0 / 23_339.0);
    assert_eq!(stock.landed_t, 0.0);
}

/// Homes start with a log burner and wetback, and gas only for whoever buys
/// it (owner, 2026-10-23).
#[test]
fn every_home_starts_with_a_log_burner_and_firewood_and_no_gas() {
    let mut life = started();
    let homes = life.housing.as_ref().expect("homes").homes.clone();
    assert!(homes.iter().any(|h| h.on_estate) && homes.iter().any(|h| !h.on_estate));
    let stacked = |life: &IslandLife, i: usize| life.home_firewood_kg(&homes[i].household);
    let before: Vec<f64> = (0..homes.len()).map(|i| stacked(&life, i)).collect();
    for (home, kg) in homes.iter().zip(&before) {
        assert!(*kg > 50.0, "{}: {kg} kg", home.tenancy.house_label);
        assert_eq!(home.gas.kg, 0.0);
    }
    life.advance(12 * 3_600).expect("half a day");
    for (i, home) in life.housing.as_ref().unwrap().homes.iter().enumerate() {
        let burned = home.fire.burned_kg;
        assert!(burned > 0.0, "{} never lit", home.tenancy.house_label);
        assert!(stacked(&life, i) < before[i] || burned < 50.0);
    }
    life.audit_society().unwrap();
}

/// Everything is Gem-D's, and a couple keep house together: Gem-K eats out
/// of Gem-D's purse (owner, 2027-01-01).
#[test]
fn gem_k_has_no_money_of_their_own_and_shares_gem_ds_purse() {
    let life = started();
    let ledger = &life.money.as_ref().unwrap().ledger;
    assert_eq!(ledger.balance(&Holder::Person("Gem-K".into())), 0);
    assert_eq!(life.purse_of("Gem-K"), "Gem-D");
    assert_eq!(life.purse_of("Gem-D"), "Gem-D");
}

/// The utilities start tiny, just big enough for the town (owner,
/// 2026-11-28).
#[test]
fn the_power_plant_is_just_big_enough_for_the_town() {
    let life = started();
    let housing = life.housing.as_ref().expect("homes");
    let supply = &housing.power.as_ref().expect("a plant").supply;
    let kw = supply.site.design.rated_kw;
    let per_home = kw / housing.homes.len() as f64;
    println!("{kw:.1} kW for {} homes", housing.homes.len());
    // A home draws 0.85 kW on average (MBIE 2024), 45% of it for lights and
    // appliances (HEEP): the log burner does the rest.
    assert!((0.38..0.68).contains(&per_home), "{per_home} kW a home");
}
