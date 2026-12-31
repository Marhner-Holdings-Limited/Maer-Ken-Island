//! A local year of the town's money (Phase 4b Task 7): the founders' power
//! and water company bills households from their meters every month, pays
//! its staff every 14 roster days and pays half of each month's profit to
//! Gem-D and Gem-K; a villager borrows from the bank; a household that stops
//! paying is cut off. Money is conserved at every step.

use std::path::PathBuf;

use mk_core::canon::CanonLocked;
use mk_engine::regional::economy::enterprise::{Enterprise, PayReference, PAY_PERIOD_S};
use mk_engine::regional::economy::market::{Meters, Tariffs};
use mk_engine::regional::economy::money::{
    founders_shares, BillingAccount, FinanceReference, Holder, MoneyLedger, PAYOUT_SHARE,
};
use mk_engine::validation::{default_reference_dir, ReferenceLibrary};

fn local_year_s() -> u64 {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/island/canon.json");
    CanonLocked::load(&path)
        .expect("island canon loads")
        .orbital_period_s
        .round() as u64
}

struct Household {
    payer: Holder,
    meters: Meters,
    power: BillingAccount,
    water: BillingAccount,
    /// Whether the household pays its bills.
    pays: bool,
}

#[test]
fn island_economy_runs_fortnightly_payroll_and_bills_household_utilities() {
    use mk_engine::regional::economy::island::IslandEconomy;
    use mk_engine::regional::town;

    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let finance = FinanceReference::from_reference(&library).unwrap();
    let pay = PayReference::from_reference(&library).unwrap();
    let tariffs = Tariffs::from_reference(&library).unwrap();
    let year_s = local_year_s();

    let mut economy =
        IslandEconomy::open(&finance, year_s, 0, &[town::POWER, town::STORE]).unwrap();
    economy.enable_payroll(0);
    economy
        .fund_capital_expansion(0, town::POWER, 5_000_000, "power float")
        .unwrap();

    let rate = pay
        .industry_rate("Electricity, Gas, Water and Waste Services")
        .unwrap();
    let power = economy.register_enterprise(town::POWER);
    power.hire(&pay, "worker-1", rate).unwrap();
    power.record_hours(&pay, "worker-1", 40.0).unwrap();

    // Advance one fortnightly pay period: worker-1 is paid and receives a payslip.
    economy.call_scheduled_paydays(PAY_PERIOD_S - 1);
    let waiting = |e: &IslandEconomy| e.enterprise(town::POWER).unwrap().payroll_due_s;
    assert_eq!(waiting(&economy), None);
    economy.call_scheduled_paydays(PAY_PERIOD_S);
    assert_eq!(waiting(&economy), Some(PAY_PERIOD_S));
    let slips = economy
        .pay_staff_of(town::POWER, &pay, PAY_PERIOD_S, "Gem-D")
        .unwrap();
    assert_eq!(waiting(&economy), None);
    assert_eq!(slips[0].processed_by.as_deref(), Some("Gem-D"));
    assert_eq!(slips.len(), 1);
    assert!(slips[0].paid > 0);
    assert!(economy.ledger.balance(&Holder::Person("worker-1".into())) > 0);

    // Household utility billing: partial payments keep supply on, stopping cuts off.
    let mut meters = Meters::default();
    let mut power_acct = BillingAccount::new();
    let mut water_acct = BillingAccount::new();
    meters.record_electricity(500.0);
    meters.record_water(10.0);

    let s1 = economy
        .settle_household_utility_bill(
            economy.month_s,
            "worker-1",
            &mut meters,
            &tariffs,
            &mut power_acct,
            &mut water_acct,
            town::POWER,
            town::POWER,
            Some(1_000),
        )
        .unwrap();
    assert!(s1.power_connected && s1.water_connected);

    let s2 = economy
        .settle_household_utility_bill(
            2 * economy.month_s + 1,
            "worker-1",
            &mut meters,
            &tariffs,
            &mut power_acct,
            &mut water_acct,
            town::POWER,
            town::POWER,
            Some(0),
        )
        .unwrap();
    assert!(!s2.power_connected && !s2.water_connected);
    economy.ledger.audit().unwrap();
}

#[test]
fn founders_can_sell_homes_and_enterprises_with_optional_mortgages() {
    use mk_engine::regional::economy::island::{IslandEconomy, FOUNDERS};
    use mk_engine::regional::town;

    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let finance = FinanceReference::from_reference(&library).unwrap();
    let pay = PayReference::from_reference(&library).unwrap();
    let year_s = local_year_s();

    let mut economy = IslandEconomy::open(&finance, year_s, 0, &[town::STORE]).unwrap();
    economy
        .ledger
        .issue(0, Holder::Person("villager-1".into()), 200_000, "savings")
        .unwrap();

    // Cash sale of a home fails if villager lacks funds without a mortgage.
    assert!(economy
        .sell_home_to_villager(10, "villager-1", 500_000, None, &finance, "Town House 0")
        .is_err());
    assert_eq!(
        economy.ledger.balance(&Holder::Person("villager-1".into())),
        200_000
    );

    // Mortgage-backed home sale lends the 300,000-cent shortfall and pays founders 50/50.
    let d_before = economy.ledger.balance(&Holder::Person(FOUNDERS[0].into()));
    economy
        .sell_home_to_villager(
            10,
            "villager-1",
            500_000,
            Some(120),
            &finance,
            "Town House 0",
        )
        .unwrap();
    assert_eq!(
        economy.ledger.balance(&Holder::Person("villager-1".into())),
        0
    );
    assert_eq!(
        economy.ledger.balance(&Holder::Person(FOUNDERS[0].into())),
        d_before + 250_000
    );

    // Sale of an enterprise transfers 100% of future monthly dividends to the buyer.
    economy
        .ledger
        .issue(
            20,
            Holder::Person("villager-2".into()),
            1_000_000,
            "capital",
        )
        .unwrap();
    economy
        .sell_enterprise_to_villager(20, town::STORE, "villager-2", 600_000, None, &finance)
        .unwrap();
    let store_holder = economy.enterprise(town::STORE).unwrap().holder();
    economy
        .ledger
        .issue(30, store_holder, 10_000, "sales")
        .unwrap();
    economy
        .enterprises
        .iter_mut()
        .find(|e| e.name == town::STORE)
        .unwrap()
        .book_income(10_000);
    let closes = economy.advance(economy.month_s, &pay).unwrap();
    let store_close = closes.iter().find(|c| c.enterprise == town::STORE).unwrap();
    assert_eq!(
        store_close.dividends,
        vec![(Holder::Person("villager-2".into()), 5_000)]
    );
    economy.ledger.audit().unwrap();
}

#[test]
fn a_year_of_the_town_s_money_is_conserved_and_pays_out_by_the_owner_s_rules() {
    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let finance = FinanceReference::from_reference(&library).unwrap();
    let pay = PayReference::from_reference(&library).unwrap();
    let tariffs = Tariffs::from_reference(&library).unwrap();
    let month_s = local_year_s() / 12;
    assert!(month_s > PAY_PERIOD_S, "a local month spans a pay period");

    let mut ledger = MoneyLedger::default();
    for founder in ["Gem-D", "Gem-K"] {
        ledger
            .issue(
                0,
                Holder::Person(founder.into()),
                finance.founder_opening_cents,
                "opening net worth",
            )
            .unwrap();
    }

    // The founders capitalise the utility out of their own deposits.
    let mut utility = Enterprise::new("Gem Utilities", founders_shares());
    for founder in ["Gem-D", "Gem-K"] {
        ledger
            .transfer(
                0,
                &Holder::Person(founder.into()),
                &utility.holder(),
                20_000_000,
                "capital",
            )
            .unwrap();
    }
    let lines_rate = pay
        .industry_rate("Electricity, Gas, Water and Waste Services")
        .unwrap();
    utility.hire(&pay, "worker", lines_rate).unwrap();

    // The worker borrows to buy a house from the founders.
    let worker = Holder::Person("worker".into());
    ledger
        .lend(0, worker.clone(), 30_000_000, finance.lending_rate, 360)
        .unwrap();
    ledger
        .transfer(
            0,
            &worker,
            &Holder::Person("Gem-D".into()),
            30_000_000,
            "house",
        )
        .unwrap();

    let mut households = vec![
        Household {
            payer: worker.clone(),
            meters: Meters::default(),
            power: BillingAccount::new(),
            water: BillingAccount::new(),
            pays: true,
        },
        Household {
            payer: Holder::Person("stopped".into()),
            meters: Meters::default(),
            power: BillingAccount::new(),
            water: BillingAccount::new(),
            pays: false,
        },
    ];
    ledger
        .issue(0, households[1].payer.clone(), 10_000, "savings")
        .unwrap();

    let year_s = 12 * month_s;
    let mut t = 0;
    let mut next_pay = PAY_PERIOD_S;
    let mut next_month = month_s;
    let mut payslips = 0;
    let mut founder_dividends = 0;
    let step_s = 86_400;
    while t < year_s {
        t += step_s;
        // A working day and a day of the model household's use.
        utility.record_hours(&pay, "worker", 8.0).unwrap();
        for h in &mut households {
            if h.power.connected {
                h.meters.record_electricity(8_000.0 / 365.0);
            }
            if h.water.connected {
                h.meters.record_water(0.5);
            }
        }

        if t >= next_pay {
            next_pay += PAY_PERIOD_S;
            let slips = utility.run_payroll(&mut ledger, &pay, t).unwrap();
            for slip in &slips {
                assert_eq!(slip.owed, 0, "the utility can always pay");
                assert_eq!(
                    slip.kiwisaver_employer,
                    (slip.gross as f64 * pay.kiwisaver_employer_rate).round() as i64
                );
            }
            payslips += slips.len();
        }

        if t >= next_month {
            next_month += month_s;
            for h in &mut households {
                let bill = h.meters.read(&tariffs);
                h.power.bill(t, bill.electricity);
                h.water.bill(t, bill.water);
                if h.pays {
                    let paid_power = h
                        .power
                        .pay(&mut ledger, t, &h.payer, &utility.holder(), h.power.owed)
                        .unwrap();
                    let paid_water = h
                        .water
                        .pay(&mut ledger, t, &h.payer, &utility.holder(), h.water.owed)
                        .unwrap();
                    utility.book_income(paid_power + paid_water);
                }
                h.power.review(t, month_s);
                h.water.review(t, month_s);
            }
            ledger.service_loans(t);

            let gem_d = Holder::Person("Gem-D".into());
            let before = ledger.balance(&gem_d);
            let close = utility.close_month(&mut ledger, &pay, t).unwrap();
            let paid_d = ledger.balance(&gem_d) - before;
            if close.profit > 0 {
                let expected = ((close.profit as f64 * PAYOUT_SHARE).floor() * 0.5).floor() as i64;
                assert_eq!(paid_d, expected, "dividend = profit x payout x share");
            } else {
                assert_eq!(paid_d, 0, "a loss pays nothing");
            }
            founder_dividends += paid_d;
        }
        ledger.audit().unwrap();
    }

    // Paid every 14 roster days through the year.
    let periods = (year_s / PAY_PERIOD_S) as usize;
    assert_eq!(payslips, periods);
    // The household that stopped paying lost power and water; the one that
    // pays kept them.
    assert!(!households[1].power.connected && !households[1].water.connected);
    assert!(households[0].power.connected && households[0].water.connected);
    // The worker kept up the mortgage from their wages.
    assert_eq!(ledger.loans()[0].missed, 0);
    assert!(
        ledger.balance(&Holder::Bank) > 0,
        "the bank earned interest"
    );
    assert!(ledger.balance(&Holder::KiwiSaver("worker".into())) > 0);
    // The utility sold power and water to one paying house and paid a
    // lines worker's wages: it makes a loss, and pays no dividends.
    assert_eq!(founder_dividends, 0);
}

#[test]
fn multi_enterprise_local_year_conserves_money_food_timber_and_hydro() {
    use mk_engine::regional::economy::island::{IslandEconomy, PETROLEUM};
    use mk_engine::regional::industry::food_timber_estate::{
        EnterpriseModels, FoodTimberEstate, MinimalStartConfig,
    };
    use mk_engine::regional::industry::hydro::{design_hydro, HydroPlantState};
    use mk_engine::regional::town;

    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let finance = FinanceReference::from_reference(&library).unwrap();
    let pay = PayReference::from_reference(&library).unwrap();
    let tariffs = Tariffs::from_reference(&library).unwrap();
    let estate_models = EnterpriseModels::from_reference(&library).unwrap();
    let year_s = local_year_s();

    let mut economy = IslandEconomy::open(
        &finance,
        year_s,
        0,
        &[
            PETROLEUM,
            town::POWER,
            town::STORE,
            town::HEALTH,
            town::SCHOOL,
        ],
    )
    .unwrap();
    economy.enable_payroll(0);
    for ent_name in [
        PETROLEUM,
        town::POWER,
        town::STORE,
        town::HEALTH,
        town::SCHOOL,
    ] {
        economy
            .fund_capital_expansion(0, ent_name, 2_000_000, "working capital")
            .unwrap();
    }

    let power_rate = pay
        .industry_rate("Electricity, Gas, Water and Waste Services")
        .unwrap();
    economy
        .register_enterprise(town::POWER)
        .hire(&pay, "power-worker", power_rate)
        .unwrap();
    let farm_rate = pay.industry_rate("Total All Industries").unwrap();
    economy
        .register_enterprise("food_farm")
        .hire(&pay, "farm-worker", farm_rate)
        .unwrap();

    let mut estate =
        FoodTimberEstate::minimal_start(&estate_models, MinimalStartConfig::default()).unwrap();
    let hydro_design = design_hydro(30.0, 40.0, 400.0, &[2.0], 0.3).unwrap();
    let mut hydro_state = HydroPlantState::new(10_000.0, 20.0, 0.2);

    let mut meters = Meters::default();
    let mut power_acct = BillingAccount::new();
    let mut water_acct = BillingAccount::new();

    let steps = 26_usize;
    let dt_s = year_s as f64 / steps as f64;
    for step in 1..=steps {
        let t = ((step as f64) * dt_s).round() as u64;
        economy
            .register_enterprise(town::POWER)
            .record_hours(&pay, "power-worker", 40.0)
            .unwrap();
        economy
            .register_enterprise("food_farm")
            .record_hours(&pay, "farm-worker", 40.0)
            .unwrap();

        let kw = hydro_state.step(dt_s / 3_600.0, 2.0, &hydro_design, 0.3);
        assert!(kw > 0.0);
        estate.step(&estate_models, dt_s, 0.0).unwrap();

        meters.record_electricity(120.0);
        meters.record_water(3.0);
        let _ = economy
            .settle_household_utility_bill(
                t,
                "power-worker",
                &mut meters,
                &tariffs,
                &mut power_acct,
                &mut water_acct,
                town::POWER,
                town::POWER,
                None,
            )
            .unwrap();
        economy.call_scheduled_paydays(t);
        economy.run_all_payrolls(&pay, t).unwrap();
        economy.advance(t, &pay).unwrap();
    }

    economy.ledger.audit().unwrap();
    estate.verify_conservation(&estate_models).unwrap();
    assert!(hydro_state.operating_hours > 0.0 && hydro_state.wear > 0.0);
    hydro_state.overhaul();
    assert_eq!(hydro_state.wear, 0.0);
}

#[test]
fn nonpaying_tenant_is_evicted_while_paying_tenant_keeps_house() {
    use mk_engine::regional::economy::island::{IslandEconomy, Tenancy};
    use mk_engine::regional::town;

    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let finance = FinanceReference::from_reference(&library).unwrap();
    let tariffs = Tariffs::from_reference(&library).unwrap();
    let year_s = local_year_s();

    let mut economy = IslandEconomy::open(&finance, year_s, 0, &[town::POWER]).unwrap();
    economy.register_enterprise("housing");
    economy
        .ledger
        .issue(0, Holder::Person("paying".into()), 200_000, "savings")
        .unwrap();
    economy
        .ledger
        .issue(0, Holder::Person("nonpaying".into()), 1, "pin")
        .unwrap();

    let mut paying_tenancy = Tenancy::new("House 1", "paying", 20_000);
    let mut nonpaying_tenancy = Tenancy::new("House 2", "nonpaying", 20_000);
    let mut meters_a = Meters::default();
    let mut meters_b = Meters::default();
    let (mut p_a, mut w_a) = (BillingAccount::new(), BillingAccount::new());
    let (mut p_b, mut w_b) = (BillingAccount::new(), BillingAccount::new());

    meters_a.record_electricity(50.0);
    meters_b.record_electricity(50.0);

    // Month 1: paying tenant pays rent & utilities; nonpaying tenant pays 0.
    let r_a1 = economy
        .settle_household_rent_and_bills(
            economy.month_s,
            &mut paying_tenancy,
            &mut meters_a,
            &tariffs,
            &mut p_a,
            &mut w_a,
            "housing",
            town::POWER,
            town::POWER,
            None,
        )
        .unwrap();
    assert!(!r_a1.evicted && r_a1.rent_paid == 20_000);

    let r_b1 = economy
        .settle_household_rent_and_bills(
            economy.month_s,
            &mut nonpaying_tenancy,
            &mut meters_b,
            &tariffs,
            &mut p_b,
            &mut w_b,
            "housing",
            town::POWER,
            town::POWER,
            Some(0),
        )
        .unwrap();
    assert!(!r_b1.evicted);

    // Month 2: nonpaying tenant has gone over a month without paying, yet the
    // world itself does NOT auto-evict — an accountant must document it and a
    // housing manager must execute the eviction.
    let r_b2 = economy
        .settle_household_rent_and_bills(
            2 * economy.month_s + 1,
            &mut nonpaying_tenancy,
            &mut meters_b,
            &tariffs,
            &mut p_b,
            &mut w_b,
            "housing",
            town::POWER,
            town::POWER,
            Some(0),
        )
        .unwrap();
    assert!(!r_b2.evicted && !nonpaying_tenancy.evicted);
    assert!(!r_b2.power_connected && !r_b2.water_connected);

    assert!(economy
        .document_delinquency(
            2 * economy.month_s + 1,
            "accountant-1",
            &paying_tenancy,
            &p_a,
            &w_a,
        )
        .is_none());
    let notice = economy
        .document_delinquency(
            2 * economy.month_s + 1,
            "accountant-1",
            &nonpaying_tenancy,
            &p_b,
            &w_b,
        )
        .expect("accountant documents unpaid bills");
    assert_eq!(notice.documented_by, "accountant-1");
    assert!(economy.execute_eviction("housing-mgr-1", &notice, &mut nonpaying_tenancy));
    assert!(nonpaying_tenancy.evicted);
    assert_eq!(
        nonpaying_tenancy.evicted_by.as_deref(),
        Some("housing-mgr-1")
    );
    assert!(!paying_tenancy.evicted);
    economy.ledger.audit().unwrap();
}
