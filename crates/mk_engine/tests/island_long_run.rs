//! Several years of the island, to catch what only shows after the first: a
//! town that slowly runs out of money, workers or food passes every one-year
//! check.
//!
//! It takes about an hour a year in release, too long for the nightly job, so
//! its name does not begin with `slow_`. Run it by hand:
//!
//! `cargo test --release -p mk_engine --test island_long_run -- --ignored --nocapture`
//!
//! `ISLAND_LONG_RUN_YEARS` sets how many years (three by default).

use std::path::PathBuf;
use std::sync::Arc;

use mk_core::canon::CanonLocked;
use mk_core::human::HumanStatus;
use mk_engine::regional::economy::money::Holder;
use mk_engine::regional::life::IslandLife;
use mk_island::IslandScenario;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

/// One line on the month just ended.
fn report(life: &IslandLife, month: u64) {
    let money = life.money.as_ref().unwrap();
    let dollars = |holder: &Holder| money.ledger.balance(holder) / 100;
    let mut line = format!(
        "month {month}: potatoes {:.0} kg, lamb {:.0} kg;",
        life.stall_kg(),
        life.stall_lamb_kg()
    );
    for business in &money.enterprises {
        line += &format!(
            " {} {} staff ${},",
            business.name,
            business.staff.len(),
            dollars(&business.holder())
        );
    }
    eprintln!("{line}");
    let mut line = String::from("  ");
    for person in life.humans.registry.iter() {
        let id = person.agent_id();
        line += &format!(
            "{id} {:.1}y {:.2} ${}{}; ",
            person.development.age_years,
            person.needs.energy_reserve,
            dollars(&Holder::Person(id.into())),
            match person.profile.status {
                HumanStatus::Alive => String::new(),
                _ => format!(" DEAD {:?}", person.death_reason),
            }
        );
    }
    eprintln!("{line}");
    if let Some(housing) = &life.housing {
        let mut line = String::from("  owed");
        for home in &housing.homes {
            line += &format!(
                " {} rent ${} power ${}{};",
                home.tenancy.house_label,
                home.tenancy.rent_billing.owed / 100,
                home.power_bill.owed / 100,
                if home.tenancy.evicted { " EVICTED" } else { "" }
            );
        }
        eprintln!("{line}");
    }
}

#[test]
#[ignore = "very slow: about an hour a year in release"]
fn long_years_on_the_island_starve_nobody_and_close_the_books() {
    let years: u64 = std::env::var("ISLAND_LONG_RUN_YEARS")
        .map(|y| y.parse().expect("a whole number of years"))
        .unwrap_or(3);
    let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).expect("canon"));
    let scenario = IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
    let mut life = IslandLife::bootstrap(scenario, canon).expect("the island bootstraps");
    let month_s = life.money.as_ref().expect("the books are open").month_s;
    let issued = life.money.as_ref().unwrap().ledger.issued();
    for month in 1..=years * 12 {
        life.advance(month_s)
            .unwrap_or_else(|e| panic!("at {} s: {e:?}", life.sim_time_s));
        let ledger = &life.money.as_ref().unwrap().ledger;
        ledger
            .audit()
            .unwrap_or_else(|e| panic!("money at {} s: {e:?}", life.sim_time_s));
        assert_eq!(ledger.issued(), issued, "money was printed");
        report(&life, month);
    }
    let hungry: Vec<_> = life
        .humans
        .registry
        .iter()
        .filter_map(|h| Some((h.agent_id(), h.death_reason.as_deref()?)))
        .filter(|(_, why)| matches!(*why, "starvation" | "dehydration"))
        .collect();
    assert!(hungry.is_empty(), "went without: {hungry:?}");
}
