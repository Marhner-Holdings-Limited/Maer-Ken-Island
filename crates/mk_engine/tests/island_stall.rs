//! The town's potato stall: what is on it was grown by paid work, what is
//! bought is paid for and carried home, and wages feed a household.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_core::human::BiologicalSex;
use mk_engine::regional::commands::{Applied, IslandCommand};
use mk_engine::regional::create_human::{CreateLocation, IslandCreateHuman};
use mk_engine::regional::economy::enterprise::Employee;
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::embodiment::{
    AdmitExternalAccountRequest, DisconnectFallbackPolicy, ExternalActionIntent,
    ExternalIntentionCommand,
};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::materials::Material;
use mk_engine::regional::town::{household_of, ESTATE_FARM};
use mk_island::{IslandProfile, IslandScenario};

const STEP: u64 = 60;
const HOUR: u64 = 3_600;
const DAY: u64 = 86_400;
/// Table 1 of the smallholders' study: yield less seed, over the hours.
const KG_PER_HOUR: f64 = (10_730.0 - 1_592.1) / (154.19 * 8.0);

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

fn grower(life: &IslandLife) -> String {
    let farm = life.money.as_ref().unwrap().enterprise(ESTATE_FARM);
    farm.expect("the farm").staff[0].person.clone()
}

fn balance(life: &IslandLife, holder: Holder) -> i64 {
    life.money.as_ref().unwrap().ledger.balance(&holder)
}

/// A week's work done in the garden at once, and the hour it is brought in.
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
    let id = grower(life);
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

fn advance_until(life: &mut IslandLife, limit: u64, done: impl Fn(&IslandLife) -> bool) -> u64 {
    let mut s = 0;
    while !done(life) {
        assert!(s < limit, "it had not happened after {limit} s");
        life.advance(STEP).unwrap();
        s += STEP;
    }
    s
}

#[test]
fn the_garden_yields_only_what_it_was_worked_for() {
    let mut worked = island();
    assert_eq!(worked.stall_kg(), 0.0, "a new stall has nothing on it");
    let id = grower(&worked);
    let mut idle = island();
    // Nobody has the job, and nobody may be given it: the farm has sacked
    // the whole town.
    let town: Vec<String> = idle.townsfolk.iter().cloned().collect();
    let farm = idle.money.as_mut().unwrap();
    let farm = farm.register_enterprise(ESTATE_FARM);
    let grower = farm.staff.pop().unwrap();
    farm.sacked = town
        .into_iter()
        .map(|person| Employee {
            person,
            ..grower.clone()
        })
        .collect();
    std::thread::scope(|s| {
        s.spawn(|| idle.advance(3 * DAY).unwrap());
        s.spawn(|| worked.advance(3 * DAY).unwrap());
    });
    assert_eq!(idle.stall_kg(), 0.0, "potatoes nobody grew");
    let hours: f64 = worked
        .money
        .as_ref()
        .unwrap()
        .enterprise(ESTATE_FARM)
        .unwrap()
        .staff
        .iter()
        .filter(|s| s.person == id)
        .map(|s| s.hours_unpaid)
        .sum();
    let garden = &worked.stall.as_ref().unwrap().garden;
    let used = hours - garden.hours_worked;
    assert!(used > 0.0, "the grower never worked");
    let grown = garden.total_harvested_crop_kg;
    assert!(
        grown > 0.0 && grown <= used * KG_PER_HOUR * (1.0 + 1e-9),
        "{grown} kg from {used} h"
    );
    // Three days want ten hours and a bit; nobody is paid for more.
    assert!(hours <= 3.0 * 154.19 * 8.0 / 365.25 + 1e-6, "{hours} h");
    worked.audit_society().unwrap();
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
    assert!(life.stall_kg() >= before, "food left the stall unpaid");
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
    assert_eq!(balance(&life, farm) - till, paid);
    let bought = life.society.holding(&id, Material::PlantFood);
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
    life.advance(HOUR).unwrap();
    assert_eq!(life.stall_kg(), 0.0);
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
