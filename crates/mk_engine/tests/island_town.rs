//! Phase 4b Task 8: the town at its founding, from the cited packs alone.

use mk_engine::regional::town::{self, Opening};
use mk_engine::validation::{default_reference_dir, ReferenceLibrary};

fn library() -> ReferenceLibrary {
    ReferenceLibrary::load(&default_reference_dir()).expect("the reference packs load")
}

#[test]
fn the_founding_town_has_a_practice_a_school_and_their_households() {
    let openings = [Opening {
        enterprise: "Gem Petroleum".into(),
        role: "operator".into(),
        staff: 12,
    }];
    let founded = town::found_from_reference(&library(), &openings, &[3; 32]).unwrap();
    let staff = |enterprise: &str| {
        founded
            .people
            .iter()
            .filter(|p| p.job.as_ref().is_some_and(|j| j.0 == enterprise))
            .count()
    };
    assert_eq!(staff("Gem Petroleum"), 12);
    // One GP and their nurses (HTRHN), and a teacher per 25 children (MoE).
    assert_eq!(staff(town::HEALTH), 3);
    let teachers = staff(town::SCHOOL);
    assert!(teachers >= 1);
    assert!(teachers as f64 >= founded.school_age() as f64 / 25.0);

    // Every worker heads their own household, and everyone belongs to one.
    let workers = founded.people.iter().filter(|p| p.job.is_some()).count();
    assert_eq!(founded.households.len(), workers);
    let members: usize = founded.households.iter().map(|h| h.members.len()).sum();
    assert_eq!(members, founded.people.len());
}

#[test]
fn the_town_founds_the_same_way_from_the_same_seed() {
    let a = town::found_from_reference(&library(), &[], &[5; 32]).unwrap();
    let b = town::found_from_reference(&library(), &[], &[5; 32]).unwrap();
    assert_eq!(a, b);
    let c = town::found_from_reference(&library(), &[], &[6; 32]).unwrap();
    assert_ne!(a, c);
}

#[test]
fn all_founder_enterprises_staff_house_pay_and_audit_cleanly() {
    use mk_engine::regional::economy::enterprise::PayReference;
    use mk_engine::regional::economy::island::{IslandEconomy, FOUNDERS, PETROLEUM};
    use mk_engine::regional::economy::money::{FinanceReference, Holder};

    let lib = library();
    let finance = FinanceReference::from_reference(&lib).unwrap();
    let pay = PayReference::from_reference(&lib).unwrap();
    let demography = town::Demography::from_reference(&lib).unwrap();

    let mut openings = town::minimal_town_openings(true, true);
    openings.extend([
        Opening {
            enterprise: town::ESTATE_FARM.into(),
            role: "farm hand".into(),
            staff: 1,
        },
        Opening {
            enterprise: town::FORESTRY.into(),
            role: "forestry worker".into(),
            staff: 1,
        },
        Opening {
            enterprise: town::FISHERY.into(),
            role: "fisher".into(),
            staff: 1,
        },
    ]);

    let seed = [9u8; 32];
    let mut founded = town::found_from_reference(&lib, &openings, &seed).unwrap();
    let houses = founded.assign_houses();
    assert_eq!(houses.len(), founded.households.len());
    assert!(houses.iter().all(|h| h.bedrooms >= 1));

    let mut economy = IslandEconomy::open(&finance, 12 * 1_000, 0, &[PETROLEUM]).unwrap();
    for name in [
        town::HEALTH,
        town::SCHOOL,
        town::POWER,
        town::GAS,
        town::BANK,
        town::STORE,
        town::ESTATE_FARM,
        town::FORESTRY,
        town::FISHERY,
    ] {
        economy.register_enterprise(name);
    }

    let wage_for = |enterprise: &str| match enterprise {
        town::HEALTH => pay.industry_rate("Health Care and Social Assistance"),
        town::SCHOOL => pay.industry_rate("Education and Training"),
        town::BANK => pay.industry_rate("Financial and Insurance Services"),
        town::STORE => pay.industry_rate("Retail Trade"),
        town::FORESTRY => pay.industry_rate("Forestry and Mining"),
        town::ESTATE_FARM | town::FISHERY => pay.industry_rate("Total All Industries"),
        _ => pay.industry_rate("Electricity, Gas, Water and Waste Services"),
    };

    for person in &founded.people {
        let Some((enterprise, _role)) = &person.job else {
            continue;
        };
        let rate = wage_for(enterprise).unwrap();
        let ent = economy.register_enterprise(enterprise);
        ent.hire(&pay, &person.id, rate).unwrap();
        ent.record_hours(&pay, &person.id, 80.0).unwrap();
    }

    // Founders fund initial operating float for each staffed enterprise.
    let enterprise_names: Vec<String> =
        economy.enterprises.iter().map(|e| e.name.clone()).collect();
    for name in &enterprise_names {
        economy
            .fund_capital_expansion(100, name, 5_000_000, "initial operating float")
            .unwrap();
    }

    let slips = economy.run_all_payrolls(&pay, 500).unwrap();
    let worker_count = founded.people.iter().filter(|p| p.job.is_some()).count();
    assert_eq!(slips.len(), worker_count);
    assert!(slips.iter().all(|s| s.paid > 0 && s.kiwisaver_paid > 0));
    for person in founded.people.iter().filter(|p| p.job.is_some()) {
        assert!(economy.ledger.balance(&Holder::Person(person.id.clone())) > 0);
        assert!(
            economy
                .ledger
                .balance(&Holder::KiwiSaver(person.id.clone()))
                > 0
        );
    }

    // Monthly close & 50/50 founder dividends still audit cleanly.
    let closes = economy.advance(1_000, &pay).unwrap();
    assert_eq!(closes.len(), enterprise_names.len());
    for f in FOUNDERS {
        assert!(economy.ledger.balance(&Holder::Person(f.into())) > 0);
    }
    economy.ledger.audit().unwrap();

    // Business expansion grows the town and house count deterministically.
    let before_households = founded.households.len();
    founded.expand_with_openings(
        &[Opening {
            enterprise: town::POWER.into(),
            role: "line technician".into(),
            staff: 2,
        }],
        &demography,
        &seed,
    );
    assert_eq!(founded.households.len(), before_households + 2);
    assert_eq!(founded.assign_houses().len(), before_households + 2);
}
