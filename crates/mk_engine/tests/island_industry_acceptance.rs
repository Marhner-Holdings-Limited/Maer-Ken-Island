//! Phase 4b Task 9's acceptance (slow tier): one local year of the island
//! with its oil chain and its money running. Every ledger closes as it
//! goes: carbon (with the chain's crude, products and leaked methane) and
//! material water inside every audited step, the island's water every hour,
//! and the money ledger at every month's close. Snapshotting the island
//! half way through the year and resuming from the snapshot ends the year
//! at the same state hash as running straight through.
//!
//! Run with `cargo test --release -p mk_engine --test island_industry_acceptance -- --ignored slow_`.

use std::path::PathBuf;
use std::sync::Arc;

use mk_core::canon::CanonLocked;
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::life::IslandLife;
use mk_engine::regional::town::HOMES;
use mk_island::IslandScenario;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn canon() -> Arc<CanonLocked> {
    Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"))
}

fn bootstrap_life() -> IslandLife {
    let scenario = IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
    IslandLife::bootstrap(scenario, canon()).expect("the island bootstraps")
}

fn hex(d: [u8; 32]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// Advance `life` by `seconds` a month at a time, checking the money after
/// each: what is held is what was issued or lent, and every month that has
/// ended has been closed.
fn run_months(life: &mut IslandLife, seconds: u64) {
    let month_s = life.money.as_ref().expect("the books are open").month_s;
    // advance carries fractional ticks into the next call. Counting only
    // completed ticks here would request those seconds a second time.
    let mut remaining = seconds;
    while remaining > 0 {
        let step = month_s.min(remaining);
        remaining -= step;
        life.advance(step)
            .unwrap_or_else(|e| panic!("at {} s: {e:?}", life.sim_time_s));
        let money = life.money.as_ref().unwrap();
        money
            .ledger
            .audit()
            .unwrap_or_else(|e| panic!("money at {} s: {e:?}", life.sim_time_s));
        assert!(
            money.next_month_s > life.sim_time_s,
            "a month ended at {} s without closing",
            money.next_month_s
        );
        let founders =
            ["Gem-D", "Gem-K"].map(|id| money.ledger.balance(&Holder::Person(id.into())) / 100);
        eprintln!(
            "day {}: founders ${founders:?}, in the shop {:.0} kg potatoes, {:.0} kg vegetables, \
             {:.0} kg milk, {:.0} kg meat, dead {:?}",
            life.sim_time_s / 86_400,
            life.stall_kg(),
            life.stall_vegetables_kg(),
            life.stall_milk_kg(),
            life.stall_meat_kg(),
            the_dead(life)
        );
        nobody_died_but_of_age(life);
    }
}

fn the_dead(life: &IslandLife) -> Vec<(String, Option<String>)> {
    life.humans
        .registry
        .iter()
        .filter(|h| h.profile.status != mk_core::human::HumanStatus::Alive)
        .map(|h| (h.agent_id().to_string(), h.death_reason.clone()))
        .collect()
}

/// Books that balance over a dead town are no success. Nobody may go hungry,
/// thirsty or cold, or die of anything the island did to them. People do die
/// of their age, of whom ninety or so lose one in some years
/// (`humans/lifecycle.rs`); more than two would need looking into.
fn nobody_died_but_of_age(life: &IslandLife) {
    let dead = the_dead(life);
    let of_age = dead
        .iter()
        .filter(|(_, why)| why.as_deref() == Some("natural_age"))
        .count();
    assert!(
        of_age == dead.len() && of_age <= 2,
        "died in the year: {dead:?}"
    );
}

#[test]
#[ignore = "slow: a local year of the island, about three hours in release"]
fn slow_a_year_of_industry_and_money_closes_every_ledger_and_resumes_exactly() {
    let mut life = bootstrap_life();
    assert!(life.industry.is_some(), "the oil chain is surveyed");
    assert!(life.money.is_some(), "the books are open");
    let year_s = life.canon.orbital_period_s.round() as u64;
    let start_s = life.sim_time_s;
    let issued_at_start = life.money.as_ref().unwrap().ledger.issued();

    let half_s = year_s / 2;
    run_months(&mut life, half_s);
    let snapshot = life.snapshot();
    let mut resumed = IslandLife::restore(canon(), snapshot).expect("the island restores");
    assert_eq!(
        hex(life.state_digest()),
        hex(resumed.state_digest()),
        "a restored island differs from the one it was taken from"
    );

    run_months(&mut life, year_s - half_s);
    run_months(&mut resumed, year_s - half_s);
    // An orbital year need not end on a human tick. Verify the exact
    // requested duration before completing the tick that closes month 12.
    for world in [&mut life, &mut resumed] {
        let remainder = world.scheduler.accumulators.remainder_s;
        assert_eq!(world.sim_time_s + remainder, start_s + year_s);
        let tick = world.scenario.cadences.human_seconds;
        if remainder > 0 {
            world.advance(tick - remainder).unwrap();
        }
        assert_eq!(world.sim_time_s, start_s + year_s.div_ceil(tick) * tick);
        assert_eq!(world.scheduler.accumulators.remainder_s, 0);
    }
    assert_eq!(
        hex(life.state_digest()),
        hex(resumed.state_digest()),
        "resuming from the mid-year snapshot changed the year"
    );

    // The year's audits all ran: one carbon audit an hour at the least, and
    // the first hour opens the water window and each later hour closes one (D29).
    let hours = (life.sim_time_s - start_s) / 3_600;
    assert!(
        life.audits_closed >= hours,
        "{} carbon audits in {hours} hours",
        life.audits_closed
    );
    assert_eq!(
        life.water_audits_closed,
        hours - 1,
        "{} water audits in {hours} hours",
        life.water_audits_closed
    );

    // Twelve months closed, and money was only ever issued at the opening:
    // what changed hands since was paid, not printed.
    let money = life.money.as_ref().unwrap();
    // The books opened at `start_s`; after twelve closes the next month
    // ends thirteen months on.
    assert!(money.next_month_s >= start_s + 13 * money.month_s);
    assert_eq!(money.ledger.issued(), issued_at_start);

    // The chain ran: where the island has petroleum it refined crude, and
    // its leaked methane stays a finite, non-negative stock in the air.
    let chain = life.industry.as_ref().unwrap();
    if !chain.fields.is_empty() {
        assert!(
            chain.refined_m3 > 0.0,
            "a year with oil fields refined nothing"
        );
    }
    assert!(chain.atmos_ch4_kgc.is_finite() && chain.atmos_ch4_kgc >= 0.0);
    assert!(chain
        .store_t
        .iter()
        .chain(&chain.store_kgc)
        .all(|v| v.is_finite() && *v >= 0.0));

    // The town ran for the whole year on the same books: the meters show
    // only power the plant delivered, and every lived-in home was billed.
    let housing = life.housing.as_ref().expect("a town with homes");
    let households = life.town_households();
    let metered: f64 = housing.homes.iter().map(|h| h.meters.kwh_total).sum();
    if let Some(power) = &housing.power {
        assert!((metered - power.sold_kwh).abs() <= 1e-6 * power.sold_kwh.max(1.0));
        let used = power.sold_kwh + power.line_loss_kwh + power.ballast_kwh;
        assert!((power.generated_kwh - used).abs() <= 1e-6 * power.generated_kwh.max(1.0));
    }
    let landlord = Holder::Enterprise(HOMES.into());
    let rent_seen = housing
        .homes
        .iter()
        .any(|h| h.tenancy.rent_billing.owed > 0)
        || money.ledger.balance(&landlord) > 0;
    assert!(rent_seen, "a year of tenancies and no rent billed or paid");
    for business in &money.enterprises {
        eprintln!(
            "  {}: {} staff, {} payslips, ${:.0} in the bank",
            business.name,
            business.staff.len(),
            business.payslips.len(),
            money.ledger.balance(&business.holder()) as f64 / 100.0
        );
    }
    for home in &housing.homes {
        eprintln!(
            "  {}: {} living, rent owed ${:.0}, power owed ${:.0} (connected {}), school owed \
             ${:.0}, evicted {}, owner {:?}, {:.0} kWh, {:.1} kg gas",
            home.tenancy.house_label,
            households.get(&home.household).map_or(0, Vec::len),
            home.tenancy.rent_billing.owed as f64 / 100.0,
            home.power_bill.owed as f64 / 100.0,
            home.power_bill.connected,
            home.school_bill.owed as f64 / 100.0,
            home.tenancy.evicted,
            home.owner,
            home.meters.kwh_total,
            home.gas.kg
        );
    }
    for person in life.humans.registry.iter() {
        let id = person.agent_id();
        eprintln!(
            "  {id}: {:?}, age {:.1}, energy stores {:.2}, ${:.0}",
            person.profile.status,
            person.development.age_years,
            person.needs.energy_reserve,
            money.ledger.balance(&Holder::Person(id.into())) as f64 / 100.0
        );
    }
    eprintln!("hurt at work: {:?}", life.accidents);
    eprintln!(
        "ill: {:?}, {} capsules left",
        life.illness,
        life.clinic_capsules()
    );
    eprintln!(
        "a year: {} carbon and {} water audits, {:.0} m3 refined, {} fields, digest {}",
        life.audits_closed,
        life.water_audits_closed,
        chain.refined_m3,
        chain.fields.len(),
        hex(life.state_digest())
    );
    nobody_died_but_of_age(&life);
}

#[test]
fn advancing_a_partial_tick_preserves_the_requested_duration() {
    let mut life = bootstrap_life();
    let start = life.sim_time_s;
    let tick = life.scenario.cadences.human_seconds;
    run_months(&mut life, tick + 1);
    assert_eq!(life.sim_time_s, start + tick);
    assert_eq!(life.scheduler.accumulators.remainder_s, 1);
    run_months(&mut life, tick - 1);
    assert_eq!(life.sim_time_s, start + 2 * tick);
    assert_eq!(life.scheduler.accumulators.remainder_s, 0);
}
