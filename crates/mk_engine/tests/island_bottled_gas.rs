//! The refinery's petrol and the gas plant's bottles: made from the island's
//! own oil, bought by people who decided to, and burned for their carbon.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_engine::humans::ActionKind;
use mk_engine::regional::actions::{NativeTimedActionCommand, TimedActionRequest};
use mk_engine::regional::bottled_gas::BottledGasModels;
use mk_engine::regional::economy::island::PETROLEUM;
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::energy::FuelKind;
use mk_engine::regional::industry::chain::ChainModels;
use mk_engine::regional::industry::petroleum::PetroleumField;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::materials::Material;
use mk_engine::validation::ReferenceLibrary;
use mk_island::{IslandProfile, IslandScenario};

const HOUR: u64 = 3_600;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"))
}

fn island() -> IslandLife {
    static BOOTSTRAPPED: OnceLock<IslandLifeSnapshot> = OnceLock::new();
    let snapshot = BOOTSTRAPPED.get_or_init(|| {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.profile = IslandProfile::test_small();
        scenario.seed = [0; 32];
        scenario.seed[0] = 16;
        scenario.canon_path = repo("fixtures/island/canon.json");
        scenario.spin_up_years = 0;
        scenario.estate_patch.tree_cap = 50;
        IslandLife::bootstrap(scenario, canon())
            .expect("test island bootstraps")
            .snapshot()
    });
    let mut life = IslandLife::restore(canon(), snapshot.clone()).expect("test island restores");
    // This small island has no petroleum; give it a field the size of the
    // packs' first New Zealand analogue.
    let chain = life.industry.as_mut().expect("the chain is installed");
    if chain.fields.is_empty() {
        let analogue = &ChainModels::load_default().unwrap().petroleum.analogues[0];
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
        let money = life.money.as_mut().expect("the island has books");
        money.register_enterprise(PETROLEUM);
    }
    life
}

fn models() -> BottledGasModels {
    let library = ReferenceLibrary::load(&repo("fixtures/reference")).expect("packs");
    BottledGasModels::from_reference(&library).expect("bottle prices")
}

fn balance(life: &IslandLife, holder: Holder) -> i64 {
    life.money.as_ref().unwrap().ledger.balance(&holder)
}

/// A tenant awake in the town, their mind on something other than food.
fn tenant(life: &mut IslandLife) -> String {
    let town = life.town_cell.unwrap();
    let id = life.housing.as_ref().unwrap().homes[0]
        .tenancy
        .tenant
        .clone();
    let human = life.humans.registry.get_human_mut(&id).unwrap();
    human.position.row = town.0 as i32;
    human.position.col = town.1 as i32;
    human.circadian.asleep = false;
    human.economy_action.kind = ActionKind::Explore;
    id
}

fn give(life: &mut IslandLife, id: &str, cents: i64) {
    let now = life.sim_time_s;
    let ledger = &mut life.money.as_mut().unwrap().ledger;
    let founder = Holder::Person("Gem-D".into());
    ledger
        .transfer(now, &founder, &Holder::Person(id.into()), cents, "gift")
        .unwrap();
}

/// Run until the depot holds a few bottles.
fn fill_the_depot(life: &mut IslandLife) {
    for _ in 0..24 {
        if life.industry.as_ref().unwrap().gas.lpg_t >= 0.2 {
            return;
        }
        life.advance(HOUR).unwrap();
    }
    panic!("the gas plant made no LPG in a day");
}

#[test]
fn a_bottle_is_cheaper_than_the_grid_at_the_cited_prices() {
    let m = models();
    // 45 kg at 47.3 MJ/kg is 591 kWh, 7.9 months of cooking.
    assert!(
        (m.cents_per_kwh() - 38.3).abs() < 0.2,
        "{}",
        m.cents_per_kwh()
    );
}

/// Somebody takes all the firewood from every home.
fn no_firewood(life: &mut IslandLife) {
    let homes: Vec<String> = life
        .housing
        .as_ref()
        .unwrap()
        .homes
        .iter()
        .map(|h| h.household.clone())
        .collect();
    for home in homes {
        let wood = life.home_firewood_kg(&home);
        life.society
            .debit_holding(&home, Material::Wood, wood)
            .unwrap();
    }
}

#[test]
fn nobody_is_sent_gas_and_whoever_fetches_it_pays() {
    let mut life = island();
    fill_the_depot(&mut life);
    // Nobody has the money, so nobody has gas, though there is plenty.
    let homes = &life.housing.as_ref().unwrap().homes;
    assert!(homes.iter().all(|h| h.gas.kg == 0.0));

    let id = tenant(&mut life);
    let buy = || NativeTimedActionCommand {
        inhabitant_id: id.clone(),
        request: TimedActionRequest::BuyGas,
    };
    assert!(life.submit_native_timed_action(buy()).is_err(), "no money");
    give(&mut life, &id, 1_000_000);
    let seller = Holder::Enterprise(PETROLEUM.into());
    let till = balance(&life, seller.clone());
    life.submit_native_timed_action(buy()).unwrap();
    let mut s = 0;
    while life.housing.as_ref().unwrap().homes[0].gas.kg == 0.0 {
        assert!(s < 6 * HOUR, "never came back with it");
        life.advance(60).unwrap();
        s += 60;
    }
    assert!(s >= 41 * 60, "{s} s");
    assert!(balance(&life, seller) - till >= models().bottle_cents);
    let gas = life.housing.as_ref().unwrap().homes[0].gas;
    assert!(gas.kg > 44.0 && gas.kg <= 45.0, "{gas:?}");

    // It cooks, and the log burner has that much less to do.
    life.advance(6 * HOUR).unwrap();
    let homes = &life.housing.as_ref().unwrap().homes;
    assert!(homes[0].gas.kg < gas.kg);

    let twin = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(twin.state_digest(), life.state_digest());
}

/// Gas costs money and the firewood goes with the home, so it is when the
/// wood has run out that somebody goes for a bottle.
#[test]
fn a_household_with_no_firewood_buys_gas_if_it_can_pay() {
    let mut life = island();
    fill_the_depot(&mut life);
    let id = tenant(&mut life);
    give(&mut life, &id, 1_000_000);
    life.advance(HOUR).unwrap();
    let gas = |life: &IslandLife| life.housing.as_ref().unwrap().homes[0].gas.kg;
    let mut stocked = IslandLife::restore(canon(), life.snapshot()).unwrap();
    for _ in 0..36 {
        // The forester brings more as soon as they can.
        no_firewood(&mut life);
        life.advance(HOUR).unwrap();
        stocked.advance(HOUR).unwrap();
        if gas(&life) > 0.0 {
            break;
        }
    }
    assert!(gas(&life) > 0.0, "nobody went");
    assert_eq!(gas(&stocked), 0.0, "they had wood to cook on");
}

#[test]
fn the_estates_petrol_comes_from_the_islands_naphtha_and_is_paid_for() {
    let mut life = island();
    fill_the_depot(&mut life);
    let full = life.scenario.estate_energy.petrol_litres;
    let kgc = life.energy.island_fuel_kgc();
    let mut snapshot = life.snapshot();
    let store = snapshot
        .energy
        .fuel_stores
        .iter_mut()
        .find(|s| s.fuel == FuelKind::Petrol)
        .expect("the estate keeps petrol");
    store.litres = 0.5 * full;
    let mut life = IslandLife::restore(canon(), snapshot).unwrap();
    let seller = Holder::Enterprise(PETROLEUM.into());
    let till = balance(&life, seller.clone());
    life.advance(HOUR).unwrap();
    assert!((life.energy.stored_litres(FuelKind::Petrol) - full).abs() < 1.0);
    assert!(life.energy.island_fuel_kgc() > kgc);
    let paid = balance(&life, seller) - till;
    let price = 0.5 * full * 357.9;
    assert!(paid as f64 >= 0.99 * price, "{paid} cents for {price}");
}

#[test]
fn the_refinery_stops_when_its_tanks_are_full() {
    let mut life = island();
    let models = ChainModels::load_default().unwrap();
    let chain = life.industry.as_mut().unwrap();
    let mut ledger = mk_core::flux::Ledger::new();
    assert!(!chain.tanks_full(), "empty tanks are not full");
    for _ in 0..40 {
        chain.step(86_400.0, &models, &mut ledger);
    }
    assert!(chain.tanks_full());
    assert!(chain.refined_m3 > 0.0, "it ran until then");
    let refined = chain.refined_m3;
    chain.step(86_400.0, &models, &mut ledger);
    assert_eq!(chain.refined_m3, refined);
}
