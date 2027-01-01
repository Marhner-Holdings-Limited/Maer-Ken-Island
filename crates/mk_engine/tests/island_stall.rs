//! The town's potato stall: what is on it was grown by paid work, what is
//! bought is paid for and carried home, and wages feed a household.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::flux::Reservoir;
use mk_core::human::BiologicalSex;
use mk_engine::regional::commands::{Applied, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, DisconnectFallbackPolicy, ExternalActionIntent,
    ExternalIntentionCommand,
};
use mk_engine::regional::industry::farm::Crop;
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::materials::{composition, Material};
use mk_engine::regional::stall::StallModels;
use mk_engine::regional::town::{household_of, ESTATE_FARM};
use mk_engine::validation::{default_reference_dir, ReferenceLibrary};
use mk_island::{IslandProfile, IslandScenario};

const STEP: u64 = 60;
const HOUR: u64 = 3_600;
const DAY: u64 = 86_400;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"))
}

fn snapshot() -> IslandLifeSnapshot {
    static BOOTSTRAPPED: OnceLock<IslandLifeSnapshot> = OnceLock::new();
    BOOTSTRAPPED
        .get_or_init(|| {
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
        })
        .clone()
}

fn island() -> IslandLife {
    IslandLife::restore(canon(), snapshot()).expect("test island restores")
}

/// Hours on the books of everyone who works on the farm.
fn farm_hours(life: &IslandLife) -> f64 {
    let farm = life.money.as_ref().unwrap().enterprise(ESTATE_FARM);
    let staff = &farm.expect("the farm").staff;
    staff.iter().map(|s| s.hours_unpaid).sum()
}

fn balance(life: &IslandLife, holder: Holder) -> i64 {
    life.money.as_ref().unwrap().ledger.balance(&holder)
}

/// A week's work done on the farm at once, and the hour it is brought in.
fn stock_the_stall(life: &mut IslandLife) {
    let garden = &mut life.stall.as_mut().expect("a garden").garden;
    garden.behind_s = 7.0 * DAY as f64;
    garden.record_work(23.0);
    life.advance(HOUR).unwrap();
    assert!(life.stall_kg() > 100.0, "{}", life.stall_kg());
}

/// No wild food anywhere.
fn strip_the_island_of_food(life: &mut IslandLife) {
    let edible = life.ecology.edible.as_mut().expect("the edible layer");
    edible.kgc_m2.fill(0.0);
    edible.share.fill(0.0);
}

/// Somebody from a household of several, hungry, awake and in the town.
fn hungry_townsperson(life: &mut IslandLife) -> String {
    let town = life.town_cell.unwrap();
    let homes = &life.housing.as_ref().unwrap().homes;
    let id = homes
        .iter()
        .filter(|h| !h.on_estate)
        .map(|h| &h.tenancy.tenant)
        .find(|id| {
            let home = household_of(id);
            life.townsfolk
                .iter()
                .filter(|t| household_of(t) == home)
                .count()
                > 1
        })
        .expect("a household of several in the town")
        .clone();
    let human = life.humans.registry.get_human_mut(&id).unwrap();
    human.needs.glucose = 0.2;
    human.needs.hunger = 0.9;
    human.position.row = town.0 as i32;
    human.position.col = town.1 as i32;
    id
}

fn give_money(life: &mut IslandLife, id: &str, cents: i64) {
    let now = life.sim_time_s;
    let money = life.money.as_mut().unwrap();
    let founder = Holder::Person("Gem-D".to_string());
    money
        .ledger
        .transfer(now, &founder, &Holder::Person(id.into()), cents, "gift")
        .expect("the founder can spare it");
}

fn advance_until(
    life: &mut IslandLife,
    limit: u64,
    mut done: impl FnMut(&IslandLife) -> bool,
) -> u64 {
    let mut s = 0;
    while !done(life) {
        assert!(s < limit, "it had not happened after {limit} s");
        life.advance(STEP).unwrap();
        s += STEP;
    }
    s
}

/// The island starts late in March: the last of the crop is still to be dug.
#[test]
fn potatoes_are_only_dug_by_whoever_works_the_farm() {
    const LEFT_KG: f64 = 5_000.0;
    let with_some_in_the_ground = || {
        let mut life = island();
        let garden = &mut life.stall.as_mut().unwrap().garden;
        let potatoes = garden.seasons.get_mut(&Crop::Potatoes).expect("a season");
        assert_eq!(potatoes.in_the_ground_kg, 0.0, "the harvest is in store");
        potatoes.in_the_ground_kg = LEFT_KG;
        life
    };
    let (mut worked, mut idle) = (with_some_in_the_ground(), with_some_in_the_ground());
    let farm = idle.money.as_mut().unwrap();
    farm.register_enterprise(ESTATE_FARM).staff.clear();
    std::thread::scope(|s| {
        s.spawn(|| idle.advance(3 * DAY).unwrap());
        s.spawn(|| worked.advance(3 * DAY).unwrap());
    });
    let garden = |l: &IslandLife| l.stall.as_ref().unwrap().garden.clone();
    assert_eq!(garden(&idle).total_harvested_crop_kg, 0.0, "nobody dug");
    let dug = garden(&worked).total_harvested_crop_kg;
    let left = garden(&worked).seasons[&Crop::Potatoes].in_the_ground_kg;
    assert!(dug > 0.0, "the growers never dug");
    assert!((dug + left - LEFT_KG).abs() < 1e-6, "{dug} and {left} kg");

    // Nobody is paid for more than three days of the farm want.
    let hours = farm_hours(&worked);
    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let models = StallModels::from_reference(&library).unwrap();
    let year_h = garden(&worked).hours_per_year(&models.garden);
    assert!(hours <= 3.0 * year_h / 365.25 + 1e-6, "{hours} h");
    worked.audit_society().unwrap();
}

/// With nothing to dig until December, the island opens with enough in store
/// to last until then, for what goes bad and for everybody on it.
#[test]
fn the_last_harvest_lasts_until_the_next() {
    let life = island();
    let year_days = canon().orbital_period_s / DAY as f64;
    // From late March to the start of December.
    let days = 8.4 / 12.0 * year_days;
    let people = life.humans.registry.iter().count() as f64;
    // 2,000 kcal a day each, at the ledger's 0.0957 kg C for 1,000 of them.
    let eaten_kg = people * days * 2.0 * 0.0957 / composition(Material::PlantFood).carbon_per_kg;
    let kept = 0.9_f64.powf(0.5 * days / (4.0 * 365.25 / 12.0));
    println!("{} kg in store for {eaten_kg}", life.stall_kg());
    assert!(life.stall_kg() * kept > eaten_kg);
}

#[test]
fn potatoes_go_bad_wherever_they_are_kept() {
    let mut life = island();
    stock_the_stall(&mut life);
    let id = life.townsfolk.iter().next().unwrap().clone();
    // Half of the stall's goes to somebody's larder.
    let half = life.stall_kg() / 2.0;
    life.society
        .debit_holding(ESTATE_FARM, Material::PlantFood, half)
        .unwrap();
    life.society.credit_holding(&id, Material::PlantFood, half);
    let before = life.materials.stock_kg(Material::PlantFood);
    let carbon = life.materials.stock_of(Reservoir::MaterialCarbon);

    // 10% in four months (FAO): an hour's part of that, from all of it.
    let hours = 4.0 * 365.25 / 12.0 * 24.0;
    let left = 0.9_f64.powf(1.0 / hours);
    let gone = life.potatoes_gone_bad(1).unwrap();
    assert!((gone - before * (1.0 - left)).abs() < 1e-9, "{gone}");
    assert!((life.stall_kg() - half * left).abs() < 1e-9);
    let larder = life.society.holding(&id, Material::PlantFood);
    assert!((larder - half * left).abs() < 1e-9);
    let stock = life.materials.stock_kg(Material::PlantFood);
    assert!((stock - (before - gone)).abs() < 1e-9);
    // What went bad took its carbon with it.
    let lost = carbon - life.materials.stock_of(Reservoir::MaterialCarbon);
    assert!((lost - gone * composition(Material::PlantFood).carbon_per_kg).abs() < 1e-6);
}

#[test]
fn nobody_buys_without_money() {
    let mut life = island();
    stock_the_stall(&mut life);
    strip_the_island_of_food(&mut life);
    let id = hungry_townsperson(&mut life);
    let everyone: Vec<String> = life.townsfolk.iter().cloned().collect();
    for person in &everyone {
        let cents = balance(&life, Holder::Person(person.clone()));
        if cents > 0 {
            let now = life.sim_time_s;
            let ledger = &mut life.money.as_mut().unwrap().ledger;
            let to = Holder::Person("Gem-D".into());
            let from = Holder::Person(person.clone());
            ledger.transfer(now, &from, &to, cents, "gift").unwrap();
        }
    }
    let before = life.stall_kg();
    life.advance(6 * HOUR).unwrap();
    // What goes bad is all that leaves it: under a hundredth in six hours.
    assert!(
        life.stall_kg() > 0.99 * before,
        "food left the stall unpaid"
    );
    for person in &everyone {
        let larder = life.society.holding(person, Material::PlantFood);
        assert_eq!(larder, 0.0, "{person} has food they never paid for");
    }
    assert_eq!(life.society.holding(&id, Material::PlantFood), 0.0);
    // The founders have money, and may go shopping.
    assert!(!life
        .foraging
        .iter()
        .any(|(id, t)| t.buying && everyone.contains(id)));
}

#[test]
fn a_wage_buys_food_that_the_household_eats() {
    let mut life = island();
    stock_the_stall(&mut life);
    strip_the_island_of_food(&mut life);
    let id = hungry_townsperson(&mut life);
    give_money(&mut life, &id, 5_000);
    let farm = Holder::Enterprise(ESTATE_FARM.into());
    advance_until(&mut life, DAY, |l| {
        l.foraging.get(&id).is_some_and(|t| t.buying)
    });
    let (cash, till) = (
        balance(&life, Holder::Person(id.clone())),
        balance(&life, farm.clone()),
    );
    let purses = |l: &IslandLife| -> i64 {
        let people = l.humans.registry.iter();
        people
            .map(|h| balance(l, Holder::Person(h.agent_id().to_string())))
            .sum()
    };
    let had = purses(&life);
    let stock = life.materials.stock_kg(Material::PlantFood);
    let pantry_and_stall = life.stall_kg();

    // Saved in the middle of the shopping, it comes back the same.
    let mut twin = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(twin.state_digest(), life.state_digest());

    let took = advance_until(&mut life, 6 * HOUR, |l| !l.foraging.contains_key(&id));
    twin.advance(took).unwrap();
    assert_eq!(twin.state_digest(), life.state_digest());
    assert!(took >= 41 * 60, "shopping took {took} s");

    let paid = cash - balance(&life, Holder::Person(id.clone()));
    assert!(paid > 0, "nothing was paid");
    // Others shopped there meanwhile, and the till has what everybody paid.
    assert_eq!(balance(&life, farm) - till, had - purses(&life));
    let bought = life.society.holding(&id, Material::PlantFood);
    let milk = life.society.holding(&id, Material::Milk);
    assert_eq!(milk, 0.0, "the cows have not been milked yet");
    assert!(
        (bought * 288.0 - paid as f64).abs() <= 1.0,
        "{bought} kg for {paid} cents"
    );
    assert!(life.stall_kg() < pantry_and_stall);
    assert!(stock > bought);
    life.audit_society().unwrap();

    // Someone else in the household is hungry and has no money.
    let home = household_of(&id).unwrap().to_string();
    let other = life
        .townsfolk
        .iter()
        .find(|p| {
            **p != id
                && household_of(p) == Some(home.as_str())
                && life
                    .humans
                    .registry
                    .get_human(p)
                    .unwrap()
                    .development
                    .age_years
                    >= 5.0
        })
        .cloned();
    let hunger = |l: &IslandLife, id: &str| l.humans.registry.get_human(id).unwrap().needs.hunger;
    let was = hunger(&life, &id);
    let mut eaters = vec![id.clone()];
    if let Some(other) = other {
        let town = life.town_cell.unwrap();
        let human = life.humans.registry.get_human_mut(&other).unwrap();
        human.needs.glucose = 0.2;
        human.needs.hunger = 0.9;
        human.position.row = town.0 as i32;
        human.position.col = town.1 as i32;
        eaters.push(other);
    }
    for eater in &eaters {
        advance_until(&mut life, DAY, |l| hunger(l, eater) < was.min(0.5));
    }
    assert!(life.society.holding(&id, Material::PlantFood) < bought);
    life.audit_society().unwrap();
}

#[test]
fn a_town_founded_before_the_stall_still_loads() {
    let mut old = serde_json::to_value(snapshot()).unwrap();
    assert!(old.as_object_mut().unwrap().remove("stall").is_some());
    let old: IslandLifeSnapshot = serde_json::from_value(old).unwrap();
    let mut life = IslandLife::restore(canon(), old).unwrap();
    assert!(life.stall.is_none());
    let stored = life.stall_kg();
    life.advance(HOUR).unwrap();
    assert!(life.stall_kg() <= stored, "nobody grows anything");
}

fn newcomer(life: &IslandLife, name: &str, age_years: f64) -> IslandCreateHuman {
    let space = life.placed.layout.spaces_outside_house().next().unwrap().id;
    IslandCreateHuman {
        name: name.to_string(),
        biological_sex: BiologicalSex::Female,
        birth_timestamp: "1990-01-01T00:00:00Z".to_string(),
        age_years,
        height_cm: 168.0,
        build: "average".to_string(),
        hair_color: "black".to_string(),
        eye_color: "brown".to_string(),
        skin_tone: "medium".to_string(),
        location: CreateLocation::EstateSpace(space),
        birthplace_here: true,
        birth_latitude: 0.0,
        birth_longitude: 0.0,
    }
}

#[test]
fn nobody_under_age_spends_and_an_agents_money_waits_for_its_word() {
    let mut life = island();
    stock_the_stall(&mut life);
    strip_the_island_of_food(&mut life);
    let minor = newcomer(&life, "Minor", 16.0);
    let minor = match life.apply_command(IslandCommand::CreateHuman(Box::new(minor))) {
        Ok(Applied::Created(c)) => c.agent_id,
        other => panic!("{other:?}"),
    };
    let human = newcomer(&life, "Guest", 30.0);
    let request = AdmitExternalAccountRequest {
        account_id: "acct-guest".to_string(),
        provider_kind: "external.llm-v1".to_string(),
        fallback_policy: DisconnectFallbackPolicy::SafeSurvival,
        minor_parent_placement: None,
        human,
    };
    let guest = match life.apply_command(IslandCommand::AdmitExternalAccount(Box::new(request))) {
        Ok(Applied::ExternalAdmitted(a)) => a.created.agent_id,
        other => panic!("{other:?}"),
    };
    for id in [&minor, &guest] {
        give_money(&mut life, id, 2_000);
        let needs = &mut life.humans.registry.get_human_mut(id).unwrap().needs;
        needs.glucose = 0.2;
        needs.hunger = 0.9;
    }
    let cash = |l: &IslandLife, id: &str| balance(l, Holder::Person(id.to_string()));
    let had = (cash(&life, &minor), cash(&life, &guest));
    let choose = |life: &mut IslandLife, n: u64, intent| {
        life.apply_command(IslandCommand::ExternalIntention(ExternalIntentionCommand {
            account_id: "acct-guest".to_string(),
            command_id: format!("choice-{n}"),
            intent,
            intensity: 1.0,
        }))
        .unwrap();
        life.advance(STEP).unwrap();
    };
    for n in 0..90 {
        choose(&mut life, n, ExternalActionIntent::SeekFood);
        for id in [&minor, &guest] {
            let trip = life.foraging.get(id);
            assert!(!trip.is_some_and(|t| t.buying), "{id} went shopping");
        }
    }
    assert_eq!((cash(&life, &minor), cash(&life, &guest)), had);

    life.foraging.remove(&guest);
    choose(&mut life, 90, ExternalActionIntent::Buy);
    assert!(life.foraging.get(&guest).is_some_and(|t| t.buying));
    advance_until(&mut life, DAY, |l| !l.foraging.contains_key(&guest));
    assert!(cash(&life, &guest) < had.1, "the agent said buy");
    assert_eq!(cash(&life, &minor), had.0);
    life.audit_society().unwrap();
}

#[test]
fn the_flock_eats_the_farms_pasture_and_its_lambs_come_once_a_year() {
    let mut life = island();
    let farm = life.farm_cell().unwrap();
    let flock = &life.stall.as_ref().unwrap().garden.livestock;
    assert_eq!((flock.ewes, flock.rams), (34.0, 20.0));

    // Two islands alike but for the sheep: the difference is what they ate.
    let mut empty = island();
    let stock = &mut empty.stall.as_mut().unwrap().garden.livestock;
    (stock.ewes, stock.rams) = (0.0, 0.0);
    for l in [&mut life, &mut empty] {
        // Nobody farms, so nothing else is taken from the cell.
        let money = l.money.as_mut().unwrap();
        money.register_enterprise(ESTATE_FARM).staff.clear();
        l.advance(HOUR).unwrap();
    }
    let standing = |l: &IslandLife| *l.ecology.biomass_kgc_m2.get(farm.0, farm.1);
    let area = life.domain.cell_area_m2(mk_island::DomainLevel::Medium);
    let eaten = (standing(&empty) - standing(&life)) * area;
    let wanted = 54.0 * 1.3 * 0.45 / 24.0;
    assert!(
        (eaten - wanted).abs() < 0.05 * wanted,
        "{eaten} of {wanted} kg C"
    );
    assert_eq!(life.stall_meat_kg(), 0.0);

    // The cattle and pigs are left out of it.
    let herd = &mut life.stall.as_mut().unwrap().garden.livestock;
    herd.calves.clear();
    herd.piglets.clear();

    // The hour the worked year ends, the lambs not kept go on the stall.
    let garden = &mut life.stall.as_mut().unwrap().garden;
    garden.elapsed_s = garden.next_birth_s - 60.0;
    garden.behind_s = 7.0 * DAY as f64;
    garden.record_work(5.0);
    let pasture = standing(&life);
    life.advance(HOUR).unwrap();
    let lamb = 34.0 * (1.403 - 0.30) * 19.93;
    assert!(
        // A little goes off within the hour.
        (life.stall_meat_kg() - lamb).abs() < 1e-3 * lamb,
        "{}",
        life.stall_meat_kg()
    );
    assert!(standing(&life) < pasture);
    life.audit_society().unwrap();
}

#[test]
fn a_household_with_money_to_spare_buys_lamb_and_eats_it() {
    let mut life = island();
    stock_the_stall(&mut life);
    let garden = &mut life.stall.as_mut().unwrap().garden;
    garden.elapsed_s = garden.next_birth_s - 60.0;
    garden.behind_s = 7.0 * DAY as f64;
    garden.record_work(5.0);
    life.advance(HOUR).unwrap();
    strip_the_island_of_food(&mut life);
    let id = hungry_townsperson(&mut life);
    give_money(&mut life, &id, 1_000_000);
    let mut on_the_stall = life.stall_meat_kg();
    advance_until(&mut life, 2 * DAY, |l| {
        let has_bought = l.society.holding(&id, Material::Meat) > 0.0;
        if !has_bought {
            on_the_stall = l.stall_meat_kg();
        }
        has_bought
    });
    // What they have left the shop that minute, but for what goes off.
    let bought = life.society.holding(&id, Material::Meat);
    let gone = on_the_stall - life.stall_meat_kg() - bought;
    assert!(gone.abs() < 1e-3 * on_the_stall, "{gone} kg");
    assert!(
        life.society.holding(&id, Material::PlantFood) > 0.0,
        "mostly potatoes"
    );
    advance_until(&mut life, 2 * DAY, |l| {
        l.society.holding(&id, Material::Meat) < bought
    });
    life.audit_society().unwrap();
}

/// Food in the larder of a town home is cooked before it is eaten, by whoever
/// sits down first, unless there is nothing to cook with.
#[test]
fn a_town_household_cooks_before_it_eats() {
    let mut life = island();
    stock_the_stall(&mut life);
    strip_the_island_of_food(&mut life);
    let id = hungry_townsperson(&mut life);
    give_money(&mut life, &id, 5_000);
    advance_until(&mut life, 2 * DAY, |l| {
        l.society.holding(&id, Material::PlantFood) > 0.0
    });
    let larder = life.society.holding(&id, Material::PlantFood);
    let home = household_of(&id).unwrap().to_string();
    let at = life.housing.as_ref().unwrap();
    let at = at.homes.iter().position(|h| h.household == home).unwrap();
    let kitchen = |l: &IslandLife| l.housing.as_ref().unwrap().homes[at].kitchen.clone();

    // With no firewood and no gas, they eat it as it is.
    let mut cold = IslandLife::restore(canon(), life.snapshot()).unwrap();
    {
        let home = &mut cold.housing.as_mut().unwrap().homes[at];
        home.gas = Default::default();
    }
    let wood = cold.home_firewood_kg(&home);
    cold.society
        .debit_holding(&home, Material::Wood, wood)
        .unwrap();
    let raw_s = advance_until(&mut cold, DAY, |l| {
        l.society.holding(&id, Material::PlantFood) < larder
    });

    advance_until(&mut life, DAY, |l| kitchen(l).on_the_cooker.is_some());
    let dish = kitchen(&life).on_the_cooker.unwrap();
    assert!(dish.food_kgc > 0.0 && dish.left_s > 0.0);
    let mut twin = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(twin.state_digest(), life.state_digest());
    let cooked_s = advance_until(&mut life, DAY, |l| kitchen(l).cooked_kgc > 0.0);
    assert!(
        cooked_s as f64 >= dish.left_s && cooked_s as f64 >= raw_s as f64,
        "{cooked_s} s to do {} s of cooking",
        dish.left_s
    );
    // The others may start the minute it is ready. Nobody ate any raw: what
    // has left the larder came out of what was cooked.
    let eaten_kg = larder - life.society.holding(&id, Material::PlantFood);
    let served_kg = (dish.food_kgc - kitchen(&life).cooked_kgc)
        / composition(Material::PlantFood).carbon_per_kg;
    // An hour's part of 10% in four months goes bad meanwhile (FAO).
    let gone_bad_kg = larder * 1e-4 * (cooked_s / HOUR + 1) as f64;
    assert!(
        (-1e-9..gone_bad_kg).contains(&(eaten_kg - served_kg)),
        "{eaten_kg} kg gone, {served_kg} kg served"
    );
    twin.advance(cooked_s).unwrap();
    assert_eq!(twin.state_digest(), life.state_digest());
    let ready = kitchen(&life).cooked_kgc;
    let left = life.society.holding(&id, Material::PlantFood);
    advance_until(&mut life, DAY, |l| {
        l.society.holding(&id, Material::PlantFood) < left
    });
    assert!(kitchen(&life).cooked_kgc < ready);
    life.audit_society().unwrap();
}

/// Rounding leaves a speck of carbon in the pot that nobody can eat. It is
/// an empty pot: the household cooks again instead of sitting at the table
/// beside a full larder until they starve.
#[test]
fn a_speck_left_in_the_pot_is_not_a_meal() {
    let mut life = island();
    stock_the_stall(&mut life);
    strip_the_island_of_food(&mut life);
    let id = hungry_townsperson(&mut life);
    give_money(&mut life, &id, 5_000);
    advance_until(&mut life, 2 * DAY, |l| {
        l.society.holding(&id, Material::PlantFood) > 0.0
    });
    let home = household_of(&id).unwrap().to_string();
    let homes = &mut life.housing.as_mut().unwrap().homes;
    let at = homes.iter().position(|h| h.household == home).unwrap();
    homes[at].kitchen.cooked_kgc = 1.084_202_172_485_504_4e-19;
    homes[at].kitchen.on_the_cooker = None;
    advance_until(&mut life, DAY, |l| {
        let kitchen = &l.housing.as_ref().unwrap().homes[at].kitchen;
        kitchen.on_the_cooker.is_some() || kitchen.cooked_kgc > 1e-3
    });
}
