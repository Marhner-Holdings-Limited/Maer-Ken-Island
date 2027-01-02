//! The town's homes: the plant that powers them, the rent and power bills,
//! food kept back before either is paid, and nobody put out unless a person
//! chooses it.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mk_core::canon::CanonLocked;
use mk_engine::humans::emotion::Feeling;
use mk_engine::regional::actions::{
    ActiveTimedActionKind, NativeTimedActionCommand, TimedActionRequest,
};
use mk_engine::regional::economy::enterprise::Payslip;
use mk_engine::regional::economy::money::{Holder, Movement, Transaction};
use mk_engine::regional::life::{IslandLife, IslandLifeSnapshot};
use mk_engine::regional::materials::Material;
use mk_engine::regional::town::{HOMES, POWER};
use mk_island::{IslandProfile, IslandScenario};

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

fn balance(life: &IslandLife, holder: Holder) -> i64 {
    life.money.as_ref().unwrap().ledger.balance(&holder)
}

fn give_money(life: &mut IslandLife, id: &str, cents: i64) {
    let now = life.sim_time_s;
    life.money
        .as_mut()
        .unwrap()
        .ledger
        .transfer(
            now,
            &Holder::Person("Gem-D".into()),
            &Holder::Person(id.into()),
            cents,
            "gift",
        )
        .expect("the founder can spare it");
}

/// The first home and the person it is let to.
fn first_home(life: &IslandLife) -> (String, String) {
    let tenancy = &life.housing.as_ref().unwrap().homes[0].tenancy;
    (tenancy.house_label.clone(), tenancy.tenant.clone())
}

/// The housing manager, who puts tenants out for the founders.
fn manager(life: &IslandLife) -> String {
    let managers = life.housing_managers();
    assert_eq!(managers.len(), 1, "{managers:?}");
    managers[0].clone()
}

/// Bring the end of the month forward to the next step.
fn end_the_month(life: &mut IslandLife) {
    let now = life.sim_time_s;
    life.money.as_mut().unwrap().next_month_s = now + 1;
    life.advance(60).unwrap();
}

/// A payslip saying `id` was paid `cents` just now.
fn payslip(life: &mut IslandLife, id: &str, cents: i64) {
    let at_s = life.sim_time_s + 1;
    let business = &mut life.money.as_mut().unwrap().enterprises[0];
    business.payslips.push(Payslip {
        person: id.to_string(),
        enterprise: business.name.clone(),
        period_end_s: at_s,
        hours_worked: 1.0,
        leave_hours_taken: 0.0,
        hourly_cents: cents,
        gross: cents,
        kiwisaver_employer: 0,
        paid: cents,
        kiwisaver_paid: 0,
        owed: 0,
        leave_balance_hours: 0.0,
        processed_by: None,
    });
}

/// Leave the first home's rent owing for longer than a month.
fn fall_behind(life: &mut IslandLife) {
    let long_ago = life.sim_time_s;
    let month_s = life.money.as_ref().unwrap().month_s;
    let home = &mut life.housing.as_mut().unwrap().homes[0];
    home.tenancy.rent_billing.bill(long_ago, 100_000);
    // The debt is as old as it needs to be: books are kept in island time.
    // Whole days, so that what is done by the clock still falls due.
    life.sim_time_s += (month_s / DAY + 1) * DAY;
    life.money.as_mut().unwrap().next_month_s = life.sim_time_s + month_s;
}

#[test]
fn every_founding_household_has_a_home_and_nobody_shares_the_founders_house() {
    let life = island();
    let housing = life.housing.as_ref().expect("a town with homes");
    let households: std::collections::BTreeSet<_> = life
        .townsfolk
        .iter()
        .filter_map(|id| mk_engine::regional::town::household_of(id))
        .collect();
    assert_eq!(housing.homes.len(), households.len());
    assert!(housing
        .homes
        .iter()
        .all(|h| households.contains(h.household.as_str()) && h.tenancy.tenant != "Gem-D"));
}

#[test]
fn meters_turn_only_for_power_the_plant_delivered() {
    let mut life = island();
    life.advance(DAY).unwrap();
    let housing = life.housing.as_ref().unwrap();
    let power = housing.power.as_ref().expect("the town's plant");
    let metered: f64 = housing.homes.iter().map(|h| h.meters.kwh_total).sum();
    assert!(metered > 0.0, "the homes used power");
    assert!((metered - power.sold_kwh).abs() < 1e-6 * metered);
    let used = power.sold_kwh + power.line_loss_kwh + power.ballast_kwh;
    assert!((power.generated_kwh - used).abs() < 1e-6 * power.generated_kwh);
}

#[test]
fn a_home_that_is_cut_off_uses_no_power() {
    let mut life = island();
    life.housing.as_mut().unwrap().homes[0].power_bill.connected = false;
    // The river runs from the first hydrology step, six hours in.
    life.advance(DAY).unwrap();
    let homes = &life.housing.as_ref().unwrap().homes;
    assert_eq!(homes[0].meters.kwh_total, 0.0);
    assert!(homes[1..].iter().all(|h| h.meters.kwh_total > 0.0));
}

#[test]
fn a_household_that_can_pays_its_rent_and_power_in_full() {
    let mut life = island();
    let (_, tenant) = first_home(&life);
    give_money(&mut life, &tenant, 5_000_000);
    payslip(&mut life, &tenant, 400_000);
    life.advance(DAY).unwrap();
    let before = [HOMES, POWER].map(|e| balance(&life, Holder::Enterprise(e.into())));
    end_the_month(&mut life);
    let home = &life.housing.as_ref().unwrap().homes[0];
    assert_eq!(home.tenancy.rent_billing.owed, 0);
    assert_eq!(home.power_bill.owed, 0);
    // Half of a month's profit goes to the owners, so the rest is there.
    let after = [HOMES, POWER].map(|e| balance(&life, Holder::Enterprise(e.into())));
    assert!(after[0] > before[0] && after[1] > before[1], "{after:?}");
    life.money.as_ref().unwrap().ledger.audit().unwrap();
}

/// The cottages are provided with the job, and so are their power and water:
/// a family there with no money keeps its lights, and Gem-D pays.
#[test]
fn gem_d_pays_for_the_power_and_water_of_the_estates_cottages() {
    let mut life = island();
    let homes = &mut life.housing.as_mut().unwrap().homes;
    let i = homes.iter().position(|h| h.on_estate).expect("a cottage");
    homes[i].meters.record_electricity(500.0);
    homes[i].meters.record_water(20.0);
    let household = homes[i].household.clone();
    let members = life.town_households()[&household].clone();
    let held = |life: &IslandLife| -> i64 {
        let of = |id: &String| balance(life, Holder::Person(id.clone()));
        members.iter().map(of).sum()
    };
    let gem_d = Holder::Person("Gem-D".into());
    let family = held(&life);
    end_the_month(&mut life);
    let home = &life.housing.as_ref().unwrap().homes[i];
    assert!(home.power_bill.last_payment_s.is_some());
    assert!(home.water_bill.last_payment_s.is_some());
    assert_eq!((home.power_bill.owed, home.water_bill.owed), (0, 0));
    assert!(home.power_bill.connected && home.water_bill.connected);
    assert_eq!(held(&life), family, "the family pays nothing");
    let ledger = &life.money.as_ref().unwrap().ledger;
    let from = Movement::Paid { from: gem_d };
    for supplier in [HOMES, POWER] {
        let to = Holder::Enterprise(supplier.into());
        let paid = |t: &&Transaction| t.to == to && t.movement == from && t.memo == "bill";
        assert!(ledger.log().iter().any(|t| paid(&t)), "{supplier}");
    }
    ledger.audit().unwrap();
}

#[test]
fn a_household_buys_food_before_it_pays_rent() {
    let mut life = island();
    let (_, tenant) = first_home(&life);
    // A few dollars: nowhere near a month's food.
    give_money(&mut life, &tenant, 500);
    payslip(&mut life, &tenant, 400);
    end_the_month(&mut life);
    let home = &life.housing.as_ref().unwrap().homes[0];
    assert_eq!(home.tenancy.rent_cents_per_month, 100);
    assert_eq!(
        home.tenancy.rent_billing.owed,
        home.tenancy.rent_cents_per_month
    );
    assert_eq!(balance(&life, Holder::Person(tenant)), 500);
}

#[test]
fn rent_is_a_quarter_of_what_a_household_was_paid_and_no_more_than_the_market() {
    let rent_after = |cents: i64| {
        let mut life = island();
        let (_, tenant) = first_home(&life);
        payslip(&mut life, &tenant, cents);
        end_the_month(&mut life);
        let home = &life.housing.as_ref().unwrap().homes[0];
        assert_eq!(
            home.tenancy.rent_billing.owed,
            home.tenancy.rent_cents_per_month
        );
        home.tenancy.rent_cents_per_month
    };
    assert_eq!(rent_after(0), 0, "nobody was paid, so there is no rent");
    assert_eq!(rent_after(200_000), 50_000);
    let market = rent_after(100_000_000);
    // $599 a week, for a month of the island's own year.
    let month_s = island().money.as_ref().unwrap().month_s;
    let weeks = month_s as f64 / (7 * DAY) as f64;
    assert_eq!(market, (59_900.0 * weeks).round() as i64);
    assert_eq!(rent_after(200_000_000), market);
}

#[test]
fn overdue_rent_is_written_up_by_a_person_and_the_world_evicts_nobody() {
    let mut life = island();
    fall_behind(&mut life);
    life.advance(2 * DAY).unwrap();
    let home = &life.housing.as_ref().unwrap().homes[0];
    let notice = home
        .tenancy
        .arrears_notice
        .as_ref()
        .expect("somebody wrote it up");
    // The accountant keeps the books, and writes up what is not paid.
    assert_eq!(
        life.payroll_processors(HOMES),
        std::slice::from_ref(&notice.documented_by)
    );
    assert_ne!(notice.documented_by, manager(&life));
    assert!(!home.tenancy.evicted, "nobody chose to put them out");
}

#[test]
fn an_eviction_needs_a_write_up_and_the_landlords_choice() {
    let mut life = island();
    let (house_label, tenant) = first_home(&life);
    let manager = manager(&life);
    let evict = |who: &str| NativeTimedActionCommand {
        inhabitant_id: who.to_string(),
        request: TimedActionRequest::EvictTenant {
            house_label: house_label.clone(),
        },
    };
    assert!(
        life.submit_native_timed_action(evict(&manager)).is_err(),
        "nothing is owed"
    );
    fall_behind(&mut life);
    life.advance(2 * DAY).unwrap();
    assert!(
        life.submit_native_timed_action(evict(&tenant)).is_err(),
        "a tenant is not the landlord"
    );
    assert!(
        life.submit_native_timed_action(evict("Gem-K")).is_err(),
        "that is their manager's job"
    );
    life.submit_native_timed_action(evict(&manager))
        .expect("the manager may");
    assert!(
        !life.housing.as_ref().unwrap().homes[0].tenancy.evicted,
        "it takes time"
    );
    for _ in 0..2 * 24 {
        life.advance(HOUR).unwrap();
        if life.housing.as_ref().unwrap().homes[0].tenancy.evicted {
            break;
        }
    }
    let tenancy = &life.housing.as_ref().unwrap().homes[0].tenancy;
    assert!(tenancy.evicted);
    assert_eq!(tenancy.evicted_by.as_deref(), Some(manager.as_str()));
    let person = life.humans.registry.get_human(&tenant).unwrap();
    assert!(
        person.grudge_against(&manager) > 0.2,
        "they know who did it"
    );
    assert!(person.emotion.stirred(Feeling::Despair) > 0.3);
}

#[test]
fn losing_the_power_hurts_and_getting_it_back_is_a_relief() {
    let mut life = island();
    let (_, tenant) = first_home(&life);
    let feels = |life: &IslandLife, feeling| {
        let person = life.humans.registry.get_human(&tenant).unwrap();
        person.emotion.stirred(feeling)
    };
    let power = |life: &IslandLife| life.housing.as_ref().unwrap().homes[0].power_bill.connected;
    let long_ago = life.sim_time_s;
    let month_s = life.money.as_ref().unwrap().month_s;
    life.housing.as_mut().unwrap().homes[0]
        .power_bill
        .bill(long_ago, 10_000);
    life.sim_time_s += (month_s / DAY + 1) * DAY;
    end_the_month(&mut life);
    assert!(!power(&life), "nothing paid for a month");
    assert!(feels(&life, Feeling::Humiliation) > 0.05);
    let before = feels(&life, Feeling::Relief);
    give_money(&mut life, &tenant, 5_000_000);
    end_the_month(&mut life);
    assert!(power(&life));
    assert!(feels(&life, Feeling::Relief) > before + 0.1);
}

#[test]
fn homes_and_bills_survive_a_save() {
    let mut life = island();
    life.advance(6 * HOUR).unwrap();
    let json = serde_json::to_string(&life.snapshot()).unwrap();
    let mut restored = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(restored.housing, life.housing);
    assert_eq!(restored.state_digest(), life.state_digest());
    life.advance(2 * HOUR).unwrap();
    restored.advance(2 * HOUR).unwrap();
    assert_eq!(restored.state_digest(), life.state_digest());
}

#[test]
fn a_town_saved_before_it_had_homes_is_given_them() {
    let mut old = snapshot();
    // No homes, so no home has firewood.
    for home in old.housing.take().unwrap().homes {
        let wood = old.society.holding(&home.household, Material::Wood);
        old.society
            .debit_holding(&home.household, Material::Wood, wood)
            .unwrap();
    }
    let life = IslandLife::restore(canon(), old).expect("an old save loads");
    assert!(!life.housing.as_ref().unwrap().homes.is_empty());
}

/// Give `who` a payslip for a year's gross pay.
fn earned(life: &mut IslandLife, who: &str, gross: i64) {
    let now = life.sim_time_s;
    let money = life.money.as_mut().unwrap();
    let business = money.enterprises.iter_mut().next().unwrap();
    let name = business.name.clone();
    business
        .payslips
        .push(mk_engine::regional::economy::enterprise::Payslip {
            person: who.into(),
            enterprise: name,
            period_end_s: now,
            hours_worked: 1_800.0,
            leave_hours_taken: 0.0,
            hourly_cents: gross / 1_800,
            gross,
            kiwisaver_employer: 0,
            paid: gross,
            kiwisaver_paid: 0,
            owed: 0,
            leave_balance_hours: 0.0,
            processed_by: None,
        });
}

fn buy(who: &str) -> NativeTimedActionCommand {
    NativeTimedActionCommand {
        inhabitant_id: who.to_string(),
        request: TimedActionRequest::BuyHome,
    }
}

#[test]
fn the_bank_wants_a_deposit_and_an_income() {
    let mut life = island();
    let (_, tenant) = first_home(&life);
    assert!(
        life.submit_native_timed_action(buy(&tenant)).is_err(),
        "no savings and no pay"
    );
    // Enough for the deposit, but nothing to repay the rest from.
    give_money(&mut life, &tenant, 25_000_000);
    assert!(life.submit_native_timed_action(buy(&tenant)).is_err());
    assert!(
        life.submit_native_timed_action(buy("Gem-D")).is_err(),
        "the founders rent nothing"
    );
}

/// At the national price nobody here could ever buy, so what the founders
/// paid out in wages never came back to them.
#[test]
fn a_home_sells_for_what_people_here_can_pay() {
    let mut life = island();
    let market = life.home_price_cents().unwrap();
    assert_eq!(market, 78_697_700, "nobody has been paid yet");
    let (_, tenant) = first_home(&life);
    let heads: Vec<String> = life
        .town_households()
        .into_values()
        .map(|members| members[0].clone())
        .collect();
    life.sim_time_s += 366 * DAY;
    // A year's pay by the fortnight, the middle household on $50,000.
    for (n, who) in heads.iter().enumerate() {
        let yearly = match n % 3 {
            _ if *who == tenant => 5_000_000,
            0 => 3_000_000,
            1 => 5_000_000,
            _ => 9_000_000,
        };
        earned(&mut life, who, yearly);
    }
    let business = life.money.as_mut().unwrap().enterprises.iter_mut().next();
    business.unwrap().payslips[0].period_end_s -= 351 * DAY;
    let price = life.home_price_cents().unwrap();
    assert!((14_900_000..15_200_000).contains(&price), "{price}");

    give_money(&mut life, &tenant, 4_000_000);
    let founders = |life: &IslandLife| {
        balance(life, Holder::Person("Gem-D".into()))
            + balance(life, Holder::Person("Gem-K".into()))
    };
    let before = founders(&life);
    for _ in 0..48 {
        let bought = life.housing.as_ref().unwrap().homes[0].owner.is_some();
        if bought || life.submit_native_timed_action(buy(&tenant)).is_ok() {
            break;
        }
        life.advance(HOUR).unwrap();
    }
    life.advance(4 * HOUR).unwrap();
    let home = &life.housing.as_ref().unwrap().homes[0];
    assert_eq!(home.owner.as_deref(), Some(tenant.as_str()));
    assert!(
        founders(&life) > before + 10_000_000,
        "and the founders are paid"
    );
}

#[test]
fn a_household_that_buys_its_home_owes_the_bank_and_no_more_rent() {
    let mut life = island();
    let (_, tenant) = first_home(&life);
    life.advance(HOUR).unwrap();
    give_money(&mut life, &tenant, 25_000_000);
    earned(&mut life, &tenant, 15_000_000);
    // Townsfolk are at home and awake in the day.
    for _ in 0..48 {
        if life.submit_native_timed_action(buy(&tenant)).is_ok() {
            break;
        }
        if life.housing.as_ref().unwrap().homes[0].owner.is_some() {
            break;
        }
        life.advance(HOUR).unwrap();
    }
    life.advance(4 * HOUR).unwrap();
    let home = &life.housing.as_ref().unwrap().homes[0];
    assert_eq!(home.owner.as_deref(), Some(tenant.as_str()));
    let money = life.money.as_ref().unwrap();
    let lent: i64 = money.ledger.loans().iter().map(|l| l.outstanding).sum();
    assert!(lent > 0, "the bank lent the rest");
    assert!(balance(&life, Holder::Person(tenant.clone())) >= 0);
    money.ledger.audit().unwrap();

    end_the_month(&mut life);
    let home = &life.housing.as_ref().unwrap().homes[0];
    assert_eq!(home.tenancy.rent_billing.owed, 0, "an owner owes no rent");
    let json = serde_json::to_string(&life.snapshot()).unwrap();
    let restored = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(restored.housing, life.housing);
}

/// Whoever is put out builds a hut out of town, in their own time and out of
/// wood they cut, and it keeps the weather off them.
#[test]
fn whoever_is_put_out_builds_themselves_a_hut() {
    let mut life = island();
    let (house_label, tenant) = first_home(&life);
    let household = |life: &IslandLife| {
        life.townsfolk
            .iter()
            .filter(|id| {
                mk_engine::regional::town::household_of(id)
                    == mk_engine::regional::town::household_of(&tenant)
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    fall_behind(&mut life);
    life.advance(2 * DAY).unwrap();
    assert!(life.economy.structures.is_empty(), "everybody has a home");
    life.submit_native_timed_action(NativeTimedActionCommand {
        inhabitant_id: manager(&life),
        request: TimedActionRequest::EvictTenant { house_label },
    })
    .expect("the manager may");
    let mut hours = 0;
    while life.builders.is_empty() && hours < 21 * 24 {
        life.advance(HOUR).unwrap();
        hours += 1;
    }
    let (id, builder) = life.builders.iter().next().expect("a hut in three weeks");
    println!("{builder} had a hut after {hours} hours");
    assert!(household(&life).contains(builder));
    let hut = life
        .economy
        .structures
        .iter()
        .find(|s| s.id == *id)
        .unwrap();
    let cell = (hut.position.row as usize, hut.position.col as usize);
    assert_ne!(Some(cell), life.town_cell);
    let roofs = life.built_roofs();
    for id in household(&life) {
        assert!(roofs.over(&id, cell) >= 0.8, "{id} lives there too");
    }
    assert_eq!(roofs.over("Gem-D", cell), 0.0, "and nobody else does");

    // One hut does, and a save keeps whose it is.
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.builders, life.builders);
    assert_eq!(restored.state_digest(), life.state_digest());
    let builder = builder.clone();
    let mut nights = (0, 0);
    for _ in 0..5 * 36 {
        life.advance(HOUR).unwrap();
        let human = life.humans.registry.get_human(&builder).unwrap();
        if human.circadian.asleep {
            let there = (human.position.row as usize, human.position.col as usize) == cell;
            nights = (nights.0 + u32::from(there), nights.1 + 1);
        }
    }
    println!("asleep in it {} of {} hours", nights.0, nights.1);
    assert!(nights.0 * 2 > nights.1, "they live in it");
    assert_eq!(life.builders.len(), 1);
}

/// The debt follows whoever was put out. Clearing it is not enough: they
/// rent the home again once they are earning too.
#[test]
fn whoever_clears_the_rent_and_earns_again_goes_home() {
    let mut life = island();
    let (label, tenant) = first_home(&life);
    let long_ago = life.sim_time_s;
    let tenancy = |life: &IslandLife| {
        life.housing
            .as_ref()
            .unwrap()
            .home(&label)
            .unwrap()
            .tenancy
            .clone()
    };
    {
        let home = &mut life.housing.as_mut().unwrap().homes[0].tenancy;
        home.rent_billing.bill(long_ago, 100_000);
        home.evicted = true;
        home.evicted_by = Some("Gem-K".into());
    }
    for enterprise in &mut life.money.as_mut().unwrap().enterprises {
        enterprise.payslips.clear();
    }
    give_money(&mut life, &tenant, 5_000_000);
    let held = balance(&life, Holder::Person(tenant.clone()));
    end_the_month(&mut life);
    let now = tenancy(&life);
    assert_eq!(now.rent_billing.owed, 0, "they pay off what they owed");
    assert!(balance(&life, Holder::Person(tenant.clone())) <= held - 100_000);
    assert!(now.evicted, "but nobody has paid them for anything lately");

    payslip(&mut life, &tenant, 200_000);
    end_the_month(&mut life);
    let now = tenancy(&life);
    assert!(!now.evicted && now.evicted_by.is_none());
    let person = life.humans.registry.get_human(&tenant).unwrap();
    assert!(person.emotion.stirred(Feeling::Relief) > 0.3);
}

/// Somebody put out of their home whose close friend has one stays there,
/// rather than build a hut, until they have their own again.
#[test]
fn a_close_friend_takes_in_whoever_is_put_out() {
    let mut life = island();
    let (_, tenant) = first_home(&life);
    let household = |id: &str| {
        mk_engine::regional::town::household_of(id)
            .unwrap()
            .to_string()
    };
    let friend = life
        .housing
        .as_ref()
        .unwrap()
        .homes
        .iter()
        .map(|h| h.tenancy.tenant.clone())
        .find(|id| household(id) != household(&tenant))
        .expect("another home");
    let put_out = |life: &mut IslandLife, out: bool| {
        let homes = &mut life.housing.as_mut().unwrap().homes;
        homes[0].tenancy.evicted = out;
    };
    let guests = |life: &IslandLife| life.housing.as_ref().unwrap().guests.clone();
    put_out(&mut life, true);
    let mut strangers = IslandLife::restore(canon(), life.snapshot()).unwrap();
    strangers.advance(DAY).unwrap();
    assert!(guests(&strangers).is_empty(), "strangers do not");

    life.humans.spend_time_together(&tenant, &friend, 300.0);
    life.advance(DAY).unwrap();
    assert_eq!(guests(&life)[&household(&tenant)], household(&friend));
    let person = life.humans.registry.get_human(&tenant).unwrap();
    assert!(person.emotion.stirred(Feeling::Gratitude) > 0.1);
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.state_digest(), life.state_digest());
    life.advance(4 * DAY).unwrap();
    assert!(life.builders.is_empty(), "they have a roof");

    put_out(&mut life, false);
    life.advance(DAY).unwrap();
    assert!(guests(&life).is_empty(), "home again");
}

/// Two at a job get it done in half the time, each doing their own share of
/// the work, and both learn from it.
#[test]
fn two_people_build_faster_than_one() {
    use mk_engine::regional::actions::{NativeTimedActionCommand, TimedActionRequest};
    let start = |life: &mut IslandLife, id: &str, request: TimedActionRequest| {
        life.submit_native_timed_action(NativeTimedActionCommand {
            inhabitant_id: id.to_string(),
            request,
        })
    };
    let felled_in = |with_help: bool| {
        let mut life = island();
        let (_, tenant) = first_home(&life);
        let friend = life
            .townsfolk
            .iter()
            .find(|id| {
                let human = life.humans.registry.get_human(id).unwrap();
                **id != tenant && human.development.age_years >= 18.0
            })
            .unwrap()
            .clone();
        // Out where trees grow, rested and fed.
        let biomass = &life.ecology.biomass_kgc_m2;
        let cell = (0..500)
            .flat_map(|r| (0..500).map(move |c| (r, c)))
            .find(|(r, c)| biomass.get_safe(*r, *c).is_some_and(|kgc| *kgc > 5.0))
            .expect("a wood");
        let keep = |life: &mut IslandLife| {
            for id in [&tenant, &friend] {
                let human = life.humans.registry.get_human_mut(id).unwrap();
                human.position.row = cell.0 as i32;
                human.position.col = cell.1 as i32;
                human.needs.hunger = 0.0;
                human.needs.thirst = 0.0;
                human.needs.fatigue = 0.0;
                human.circadian.asleep = false;
            }
        };
        keep(&mut life);
        let help = TimedActionRequest::LendAHand { to: tenant.clone() };
        assert!(
            start(&mut life, &friend, help.clone()).is_err(),
            "nothing to help with yet"
        );
        let job = TimedActionRequest::HarvestForest { kg_wanted: 160.0 };
        let alone_s = start(&mut life, &tenant, job).unwrap().duration_s;
        if with_help {
            let started = start(&mut life, &friend, help).unwrap();
            assert!((started.duration_s - alone_s / 2.0).abs() < 60.0);
            let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
            assert_eq!(restored.state_digest(), life.state_digest());
        }
        let mut took_s = 0;
        while life.actions.has_active(&tenant) {
            assert!(took_s < DAY);
            life.advance(60).unwrap();
            keep(&mut life);
            took_s += 60;
        }
        life.advance(60).unwrap();
        assert!(!life.actions.has_active(&friend), "their job is over too");
        let wood =
            life.available_material_for(&tenant, mk_engine::regional::materials::Material::Wood);
        (took_s, wood)
    };
    let (alone_s, alone_kg) = felled_in(false);
    let (together_s, together_kg) = felled_in(true);
    assert!((alone_kg - together_kg).abs() < 1e-6, "the same wood");
    let ratio = together_s as f64 / alone_s as f64;
    assert!(
        (0.45..0.65).contains(&ratio),
        "{together_s} s for {alone_s} s"
    );
}

/// Friends who are not close enough to be asked to share their home still
/// come out and help build one, and it warms both sides.
#[test]
fn friends_come_and_help_somebody_build() {
    let mut life = island();
    let household = |id: &str| mk_engine::regional::town::household_of(id).map(str::to_string);
    // The biggest family in the town: somebody alone is soon done.
    let homes = &life.housing.as_ref().unwrap().homes;
    let people = |home: &str| {
        let lives_there = |id: &&String| household(id).as_deref() == Some(home);
        life.townsfolk.iter().filter(lives_there).count()
    };
    let home = (0..homes.len())
        .filter(|i| !homes[*i].on_estate)
        .max_by_key(|i| people(&homes[*i].household))
        .expect("homes in the town");
    let theirs = Some(homes[home].household.clone());
    let (family, others): (Vec<String>, Vec<String>) = life
        .townsfolk
        .iter()
        .cloned()
        .partition(|id| household(id) == theirs);
    for a in &family {
        for b in &others {
            life.humans.spend_time_together(a, b, 100.0);
        }
    }
    // Some of them live in the town, and some on the estate.
    let lived_at: std::collections::BTreeMap<String, (i32, i32)> = others
        .iter()
        .map(|id| {
            let at = &life.humans.registry.get_human(id).unwrap().position;
            (id.clone(), (at.row, at.col))
        })
        .collect();
    life.housing.as_mut().unwrap().homes[home].tenancy.evicted = true;
    let helping = |life: &IslandLife| {
        life.actions
            .active
            .iter()
            .find_map(|(id, a)| match &a.kind {
                ActiveTimedActionKind::LendAHand { to } if others.contains(id) => {
                    Some((id.clone(), to.clone()))
                }
                _ => None,
            })
    };
    let at_leisure: Vec<String> = others
        .iter()
        .filter(|id| {
            let human = life.humans.registry.get_human(id).unwrap();
            human.development.age_years >= 18.0
        })
        .take(2)
        .cloned()
        .collect();
    for business in &mut life.money.as_mut().unwrap().enterprises {
        business.staff.retain(|s| !at_leisure.contains(&s.person));
    }
    let mut minutes = 0;
    while helping(&life).is_none() {
        assert!(minutes < 21 * 24 * 60, "nobody came to help in three weeks");
        assert!(
            life.housing.as_ref().unwrap().guests.is_empty(),
            "friends, but not close ones"
        );
        // A hut is up in a day, when everybody may be at work or worn out:
        // two friends are rested, fed and out of work, and have not been
        // anywhere or seen anybody lately.
        for id in &at_leisure {
            let needs = &mut life.humans.registry.get_human_mut(id).unwrap().needs;
            (needs.fatigue, needs.hunger, needs.thirst) = (0.0, 0.0, 0.0);
            (needs.glucose, needs.hydration) = (1.0, 1.0);
            (needs.company, needs.outings) = (0.0, 0.0);
        }
        life.advance(60).unwrap();
        minutes += 1;
    }
    let (friend, builder) = helping(&life).unwrap();
    println!("{friend} was helping {builder} after {minutes} minutes");
    assert!(family.contains(&builder));
    let feels = |id: &str, feeling: Feeling| {
        let human = life.humans.registry.get_human(id).unwrap();
        human.emotion.stirred(feeling)
    };
    assert!(feels(&builder, Feeling::Gratitude) > 0.1);
    let restored = IslandLife::restore(canon(), life.snapshot()).unwrap();
    assert_eq!(restored.state_digest(), life.state_digest());

    // They go home again.
    for _ in 0..3 * 36 {
        life.advance(HOUR).unwrap();
    }
    let mut home = false;
    for _ in 0..36 {
        life.advance(HOUR).unwrap();
        let human = life.humans.registry.get_human(&friend).unwrap();
        home |= (human.position.row, human.position.col) == lived_at[&friend];
    }
    assert!(home, "{friend} never went home");
}
