//! Getting hurt at work (D51).
//!
//! Every hour of work carries New Zealand's chance of an accepted injury
//! claim for that kind of work, and of its being serious or fatal
//! (`fixtures/reference/humans/accidents.json`). Whatever charges a person's
//! body for work says which trade it was ([`IslandLife::at_work`]), and once
//! a step one draw decides whether that work hurt them.
//!
//! The injury goes into the body the way a blow's does, so pain, fear, rest,
//! weakness and healing follow from the systems already there, and somebody
//! from the town then needs the doctor.

use mk_core::human::HumanStatus;
use serde::{Deserialize, Serialize};

use super::actions::ActiveTimedActionKind;
use super::economy::island::PETROLEUM;
use super::life::{IslandLife, IslandLifeError};
use super::society::FORTNIGHT_HOURS;
use super::town;
use crate::humans::dying::FELT_FROM;
use crate::humans::feelings;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// Hours a full-time worker works in a year: a 40-hour week, every week. A
/// choice; the statistics count anybody on 30 hours or more as one.
const FULL_TIME_HOURS: f64 = FORTNIGHT_HOURS * 26.0;
/// Key of the draw for an accident.
const ACCIDENT_EPOCH: u32 = 0x4143_4349;
/// Key of the draw for a wound going bad.
const WOUND_EPOCH: u32 = 0x574F_554E;

/// Kinds of work whose dangers differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Trade {
    Farming,
    Forestry,
    Mining,
    Building,
    Manufacturing,
    Power,
    Shops,
    Health,
    Teaching,
    Office,
}

const TRADES: [(Trade, &str); 10] = [
    (Trade::Farming, "farming"),
    (Trade::Forestry, "forestry"),
    (Trade::Mining, "mining"),
    (Trade::Building, "building"),
    (Trade::Manufacturing, "manufacturing"),
    (Trade::Power, "power"),
    (Trade::Shops, "shops"),
    (Trade::Health, "health"),
    (Trade::Teaching, "teaching"),
    (Trade::Office, "office"),
];

impl Trade {
    /// The trade of a business's staff; those who only keep its books work
    /// in an office.
    pub fn of_business(name: &str, admin: bool) -> Self {
        match name {
            _ if admin => Self::Office,
            town::HEALTH => Self::Health,
            town::SCHOOL => Self::Teaching,
            town::ESTATE_FARM | town::FISHERY => Self::Farming,
            town::FORESTRY => Self::Forestry,
            town::POWER => Self::Power,
            town::GAS | town::STORE => Self::Shops,
            PETROLEUM => Self::Manufacturing,
            _ => Self::Office,
        }
    }

    /// The trade of a timed action, if it is work.
    pub fn of_action(kind: &ActiveTimedActionKind) -> Option<Self> {
        Some(match kind {
            ActiveTimedActionKind::BuildVessel { .. }
            | ActiveTimedActionKind::ConstructStructure { .. } => Self::Building,
            ActiveTimedActionKind::Fish { .. } => Self::Farming,
            ActiveTimedActionKind::HarvestForest { .. }
            | ActiveTimedActionKind::ProcessCharcoal { .. } => Self::Forestry,
            ActiveTimedActionKind::MinePlacer { .. }
            | ActiveTimedActionKind::QuarryStone { .. } => Self::Mining,
            ActiveTimedActionKind::WorkEnterpriseShift { enterprise, .. } => {
                Self::of_business(enterprise, false)
            }
            ActiveTimedActionKind::ProcessPayroll { .. }
            | ActiveTimedActionKind::DocumentArrears => Self::Office,
            _ => return None,
        })
    }
}

/// How badly somebody was hurt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Harm {
    /// Seen to and back to work.
    Minor,
    /// Off work.
    OffWork,
    /// Their life was in danger.
    Serious,
    Fatal,
}

/// An accident at work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Accident {
    pub at_s: u64,
    pub person: String,
    pub trade: Trade,
    pub harm: Harm,
}

/// Chances per hour of work.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Danger {
    hurt: f64,
    serious: f64,
    fatal: f64,
}

/// The cited figures, per hour.
#[derive(Debug, Clone, PartialEq)]
pub struct AccidentModel {
    dangers: [Danger; TRADES.len()],
    over_a_week: f64,
    /// Chance that an injury breaks the skin and what gets in takes hold.
    goes_bad: f64,
}

impl AccidentModel {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let item = |key: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .ok_or_else(|| format!("humans/{key} is missing"))
        };
        let of = |key: &str, trade: &str| {
            item(key)?
                .table()
                .and_then(|t| t.get(trade, "value"))
                .ok_or_else(|| format!("humans/{key} has no {trade}"))
        };
        let mut dangers = [Danger {
            hurt: 0.0,
            serious: 0.0,
            fatal: 0.0,
        }; TRADES.len()];
        for (danger, (_, trade)) in dangers.iter_mut().zip(TRADES) {
            *danger = Danger {
                hurt: of("work_injury_claims", trade)? / 1.0e3 / FULL_TIME_HOURS,
                serious: of("work_injury_serious", trade)? / 1.0e5 / FULL_TIME_HOURS,
                fatal: of("work_injury_fatal", trade)? / 1.0e5 / FULL_TIME_HOURS,
            };
        }
        let claims = item("work_injury_types")?
            .table()
            .ok_or("humans/work_injury_types is not a table")?;
        let cuts = claims
            .get("Laceration, puncture, sting", "claims")
            .ok_or("humans/work_injury_types has no cuts")?;
        let all: f64 = claims.rows.iter().flat_map(|row| &row.values).sum();
        let infected = item("cuts_infected")?
            .point()
            .ok_or("humans/cuts_infected is not a number")?;
        Ok(Self {
            dangers,
            over_a_week: item("work_injury_over_a_week")?
                .point()
                .ok_or("humans/work_injury_over_a_week is not a number")?,
            goes_bad: cuts / all * infected,
        })
    }

    /// What `hours` of `trade` do to somebody for whom the draw is `u`
    /// (0 to 1): nothing, or how badly they are hurt and the injury it adds.
    ///
    /// Injury is on the body's scale, on which a third is where somebody
    /// feels in danger and stops to rest, and one is death. The figures do
    /// not say where on it an injury falls, so each kind is spread evenly
    /// over a third: a choice.
    pub fn outcome(&self, trade: Trade, hours: f64, u: f64) -> Option<(Harm, f64)> {
        let danger = self.dangers[TRADES.iter().position(|(t, _)| *t == trade)?];
        let chance = 1.0 - (-danger.hurt * hours.max(0.0)).exp();
        if chance <= 0.0 || u >= chance {
            return None;
        }
        // Where the draw fell among all who are hurt, worst first.
        let mut place = u / chance;
        let badly = [
            (Harm::Fatal, danger.fatal / danger.hurt),
            (Harm::Serious, danger.serious / danger.hurt),
            (
                Harm::OffWork,
                (self.over_a_week - (danger.serious + danger.fatal) / danger.hurt).max(0.0),
            ),
        ];
        let within = |place: f64, share: f64| (place / share).clamp(0.0, 1.0);
        for (harm, share) in badly {
            if place < share {
                let from = match harm {
                    Harm::Fatal => return Some((harm, 1.0)),
                    Harm::Serious => 2.0 * FELT_FROM,
                    _ => FELT_FROM,
                };
                return Some((harm, from + FELT_FROM * within(place, share)));
            }
            place -= share;
        }
        let rest = 1.0 - badly.iter().map(|(_, share)| share).sum::<f64>();
        Some((Harm::Minor, FELT_FROM * within(place, rest)))
    }
}

impl IslandLife {
    /// `id` has just done `dt_s` of `trade`.
    pub(super) fn at_work(&mut self, id: &str, trade: Trade, dt_s: f64) {
        if dt_s > 0.0 {
            self.work_done.push((id.to_string(), trade, dt_s));
        }
    }

    /// Whoever this step's work hurt.
    pub(super) fn accidents_step(&mut self) -> Result<(), IslandLifeError> {
        for (n, (id, trade, worked_s)) in
            std::mem::take(&mut self.work_done).into_iter().enumerate()
        {
            let Some(human) = self.humans.registry.get_human(&id) else {
                continue;
            };
            if !matches!(human.profile.status, HumanStatus::Alive) {
                continue;
            }
            let draw = self.rng.gen_f64_01(mk_core::rng::RngKey::new(
                mk_core::rng::SubsystemId::Humans,
                human.profile.human_id.0 as u32,
                ACCIDENT_EPOCH.wrapping_add(n as u32),
                self.sim_time_s,
            ));
            if let Some((harm, injury)) =
                self.accident_model.outcome(trade, worked_s / 3_600.0, draw)
            {
                self.hurt_at_work(&id, trade, harm, injury);
            }
        }
        Ok(())
    }

    /// Now and then what lives on the skin gets in through a cut (D84).
    fn wound_may_go_bad(&mut self, id: &str) {
        let Some(human) = self.humans.registry.get_human(id) else {
            return;
        };
        let draw = self.rng.gen_f64_01(mk_core::rng::RngKey::new(
            mk_core::rng::SubsystemId::Humans,
            human.profile.human_id.0 as u32,
            WOUND_EPOCH,
            self.sim_time_s,
        ));
        if draw < self.accident_model.goes_bad && !self.illness.infections.contains_key(id) {
            self.fall_ill(id);
        }
    }

    /// `id` is hurt: their body takes the injury, they feel it, and their
    /// household needs the doctor.
    pub(super) fn hurt_at_work(&mut self, id: &str, trade: Trade, harm: Harm, injury: f64) {
        let tick = self.tick;
        let Some(h) = self.humans.registry.get_human_mut(id) else {
            return;
        };
        h.body.injure(injury);
        h.moved_by(feelings::HAD_AN_ACCIDENT, injury);
        let killed = h.body.is_fatally_injured();
        if killed {
            h.profile.status = HumanStatus::Dead;
            h.death_reason = Some("accident at work".to_string());
            crate::io::global_events::log_human_died(tick, id, h.age(), Some("accident at work"));
            self.actions.cancel_for(id);
        }
        self.accidents.push(Accident {
            at_s: self.sim_time_s,
            person: id.to_string(),
            trade,
            harm: if killed { Harm::Fatal } else { harm },
        });
        if killed {
            return;
        }
        self.wound_may_go_bad(id);
        let household = self.town_household(id);
        if let Some(home) = self.housing.as_mut().and_then(|housing| {
            housing
                .homes
                .iter_mut()
                .find(|home| Some(&home.household) == household.as_ref())
        }) {
            home.care_due += 1.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> AccidentModel {
        AccidentModel::from_reference(
            crate::regional::labour::LabourTable::load_default()
                .unwrap()
                .library(),
        )
        .unwrap()
    }

    #[test]
    fn a_year_of_each_trade_hurts_as_many_as_the_statistics_say() {
        let model = model();
        // Every outcome an even spread of draws gives over a worker's year.
        let n = 2_000_000;
        for (trade, claims, serious, fatal) in [
            (Trade::Forestry, 172.0, 175.4, 37.2),
            (Trade::Farming, 172.0, 74.5, 16.3),
            (Trade::Teaching, 49.0, 15.8, 2.4),
        ] {
            // One hour's chance is small enough to add up.
            let mut count = [0.0_f64; 4];
            let chance = 1.0 - (-claims / 1.0e3 / FULL_TIME_HOURS).exp();
            for i in 0..n {
                let u = (i as f64 + 0.5) / n as f64 * chance;
                let (harm, injury) = model.outcome(trade, 1.0, u).unwrap();
                count[harm as usize] += chance * FULL_TIME_HOURS / n as f64;
                let third = match harm {
                    Harm::Minor => 0.0..=FELT_FROM,
                    Harm::OffWork => FELT_FROM..=2.0 * FELT_FROM,
                    Harm::Serious => 2.0 * FELT_FROM..=1.0,
                    Harm::Fatal => 1.0..=1.0,
                };
                assert!(third.contains(&injury), "{harm:?} {injury}");
            }
            let all: f64 = count.iter().sum();
            assert!((all * 1.0e3 - claims).abs() < 0.1, "{trade:?} {all}");
            assert!((count[2] * 1.0e5 - serious).abs() < 0.2, "{count:?}");
            assert!((count[3] * 1.0e5 - fatal).abs() < 0.2, "{count:?}");
            assert!(((count[1] + count[2] + count[3]) / all - 0.1747).abs() < 1e-4);
        }
        assert_eq!(model.outcome(Trade::Office, 0.0, 0.0), None);
        assert_eq!(model.outcome(Trade::Forestry, 1.0, 0.5), None);
    }

    fn island() -> IslandLife {
        let repo = |p: &str| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(p)
        };
        let mut scenario =
            mk_island::IslandScenario::load(&repo("fixtures/island/default_scenario.json"))
                .unwrap();
        scenario.profile = mk_island::IslandProfile::test_small();
        scenario.seed = [0; 32];
        scenario.seed[0] = 16;
        scenario.canon_path = repo("fixtures/island/canon.json");
        scenario.spin_up_years = 0;
        scenario.estate_patch.tree_cap = 50;
        IslandLife::bootstrap(scenario, canon()).unwrap()
    }

    fn canon() -> std::sync::Arc<mk_core::canon::CanonLocked> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/island/canon.json");
        std::sync::Arc::new(mk_core::canon::CanonLocked::load(&path).unwrap())
    }

    #[test]
    fn only_those_who_work_are_hurt_and_at_their_own_trade() {
        let mut life = island();
        // Work as dangerous as this hurts anyone who does an hour of it, but
        // only slightly, so that nobody is stopped from working by it.
        for danger in &mut life.accident_model.dangers {
            *danger = Danger {
                hurt: 0.5,
                serious: 0.0,
                fatal: 0.0,
            };
        }
        life.accident_model.over_a_week = 0.0;
        for _ in 0..36 {
            life.advance(3_600).unwrap();
        }
        assert!(!life.accidents.is_empty());
        let money = life.money.as_ref().unwrap();
        for a in &life.accidents {
            let h = life.humans.registry.get_human(&a.person).unwrap();
            assert!(h.development.age_years >= 15.0, "{a:?}");
            if life.townsfolk.contains(&a.person) {
                let staffed = money.enterprises.iter().any(|e| {
                    e.staff.iter().any(|s| {
                        s.person == a.person && Trade::of_business(&e.name, s.admin) == a.trade
                    })
                });
                assert!(staffed, "{a:?} is not their job");
            }
        }
        assert!(life.accidents.iter().any(|a| a.trade == Trade::Health));
    }

    #[test]
    fn a_wound_at_work_can_go_bad_as_often_as_cuts_do() {
        // A sixth of injuries break the skin, and 2.6% of those go bad.
        let share = model().goes_bad;
        assert!(
            (share - 31_812.0 / 200_595.0 * 0.026).abs() < 1e-12,
            "{share}"
        );

        let mut life = island();
        let ill = |life: &IslandLife| life.illness.infections.contains_key("Gem-D");
        for (goes_bad, expected) in [(0.0, false), (1.0, true)] {
            life.accident_model.goes_bad = goes_bad;
            life.hurt_at_work("Gem-D", Trade::Forestry, Harm::Minor, 0.1);
            assert_eq!(ill(&life), expected);
        }
        // A second wound does not start the first one's illness over.
        let first = life.illness.infections["Gem-D"].clone();
        life.sim_time_s += 3_600;
        life.hurt_at_work("Gem-D", Trade::Forestry, Harm::Minor, 0.1);
        assert_eq!(life.illness.infections["Gem-D"], first);
    }

    #[test]
    fn a_bad_accident_hurts_sends_for_the_doctor_heals_and_is_saved() {
        let mut life = island();
        let worker = life
            .money
            .as_ref()
            .unwrap()
            .enterprise(town::SCHOOL)
            .unwrap()
            .staff[0]
            .person
            .clone();
        let household = life.town_household(&worker);
        let due = |life: &IslandLife| {
            life.housing
                .as_ref()
                .unwrap()
                .homes
                .iter()
                .find(|h| Some(&h.household) == household.as_ref())
                .unwrap()
                .care_due
        };
        let injury =
            |life: &IslandLife| life.humans.registry.get_human(&worker).unwrap().body.injury;
        let before = due(&life);
        life.hurt_at_work(&worker, Trade::Teaching, Harm::OffWork, 0.6);
        assert_eq!(due(&life), before + 1.0);
        assert_eq!(injury(&life), 0.6);
        let h = life.humans.registry.get_human(&worker).unwrap();
        let dying = crate::humans::dying::sense(&h.body, &h.needs).unwrap();
        assert_eq!(dying.cause, crate::humans::dying::Cause::Wounds);
        assert_eq!(dying.remedy(), crate::agents::ActionKind::Rest);

        let json = serde_json::to_string(&life.snapshot()).unwrap();
        let mut again = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!(again.accidents, life.accidents);
        for _ in 0..24 * 4 {
            life.advance(3_600).unwrap();
            again.advance(3_600).unwrap();
        }
        assert_eq!(life.state_digest(), again.state_digest());
        // Someone who eats and drinks as they lie up heals; one who starves
        // in bed would still be at 0.57.
        let healed = injury(&life);
        println!("after four days {healed}");
        assert!(healed < 0.54 && healed > 0.4, "{healed}");
        let h = life.humans.registry.get_human(&worker).unwrap();
        assert!(h.needs.energy_reserve > 0.98, "{}", h.needs.energy_reserve);
    }

    #[test]
    fn a_serious_accident_is_survived_and_got_over() {
        let mut life = island();
        let worker = life
            .money
            .as_ref()
            .unwrap()
            .enterprise(town::SCHOOL)
            .unwrap()
            .staff[0]
            .person
            .clone();
        life.hurt_at_work(&worker, Trade::Teaching, Harm::Serious, 0.95);
        for _ in 0..24 * 28 {
            life.advance(3_600).unwrap();
        }
        let h = life.humans.registry.get_human(&worker).unwrap();
        assert!(matches!(h.profile.status, HumanStatus::Alive));
        println!("after four weeks {}", h.body.injury);
        assert!(h.body.injury < FELT_FROM, "{}", h.body.injury);
    }

    #[test]
    fn a_fatal_accident_kills_and_the_island_carries_on() {
        let mut life = island();
        life.hurt_at_work("Gem-D", Trade::Forestry, Harm::Fatal, 1.0);
        let h = life.humans.registry.get_human("Gem-D").unwrap();
        assert!(matches!(h.profile.status, HumanStatus::Dead));
        assert_eq!(h.death_reason.as_deref(), Some("accident at work"));
        // Every hour's audits close over the body.
        for _ in 0..36 {
            life.advance(3_600).unwrap();
        }
        assert_eq!(life.accidents[0].harm, Harm::Fatal);
    }
}
