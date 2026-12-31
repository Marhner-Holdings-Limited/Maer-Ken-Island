//! Getting hurt at work and at home (D51).
//!
//! Every hour of work carries New Zealand's chance of an accepted injury
//! claim for that kind of work, and of its being serious or fatal
//! (`fixtures/reference/humans/accidents.json`). Whatever charges a person's
//! body for work says which trade it was ([`IslandLife::at_work`]), and once
//! a step one draw decides whether that work hurt them. Being up and about
//! at home carries a smaller chance of its own
//! (`fixtures/reference/humans/home_accidents.json`), and so does walking,
//! by the distance (`fixtures/reference/humans/walking_falls.json`).
//!
//! The injury goes into the body the way a blow's does, so pain, fear, rest,
//! weakness and healing follow from the systems already there, and somebody
//! from the town then needs the doctor.

use mk_core::human::{BiologicalSex, HumanStatus};
use serde::{Deserialize, Serialize};

use super::actions::ActiveTimedActionKind;
use super::economy::island::PETROLEUM;
use super::life::{is_working, IslandLife, IslandLifeError};
use super::society::FORTNIGHT_HOURS;
use super::town;
use crate::humans::dying::FELT_FROM;
use crate::humans::feelings;
use crate::humans::milestones::Moving;
use crate::humans::ActionKind;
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
    /// No trade: up and about at home.
    Home,
    /// No trade: walking out of doors.
    OnFoot,
}

/// Days from April to September.
const SUMMER_HALF_DAYS: f64 = 183.0;

/// Hours in a year.
const YEAR_HOURS: f64 = 365.25 * 24.0;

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

    /// The trade of a timed action, if it is work or walking.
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
            // Whoever is still in the boat is not on foot.
            ActiveTimedActionKind::TravelLand {
                disembark_vessel_id: None,
                ..
            }
            | ActiveTimedActionKind::TravelLand { ashore: true, .. } => Self::OnFoot,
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

/// An accident at work, at home or on foot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Accident {
    pub at_s: u64,
    pub person: String,
    pub trade: Trade,
    pub harm: Harm,
}

/// Chances per hour of work, of being up at home or of walking.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Danger {
    hurt: f64,
    serious: f64,
    fatal: f64,
    /// Share of the hurt who are off work for it, or worse.
    over_a_week: f64,
}

/// The cited figures, per hour.
#[derive(Debug, Clone, PartialEq)]
pub struct AccidentModel {
    dangers: [Danger; TRADES.len()],
    at_home: Danger,
    /// Of a woman, and of a man.
    on_foot: [Danger; 2],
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
        let point = |key: &str| {
            item(key)?
                .point()
                .ok_or_else(|| format!("humans/{key} is not a number"))
        };
        let over_a_week = point("work_injury_over_a_week")?;
        let hurt_at_home = point("injury_claims_a_year")? * point("home_injury_share")?;
        // Spread over every waking hour, because nothing to hand says how
        // many of them people spend at home. Deaths at home are in the
        // figures for dying of age and illness already.
        let awake_h = YEAR_HOURS * (1.0 - point("hours_asleep")? / 24.0);
        let at_home = Danger {
            hurt: hurt_at_home / point("claimants_population")? / awake_h,
            serious: 0.0,
            fatal: 0.0,
            over_a_week: point("home_injury_weekly_compensation")? / hurt_at_home,
        };
        let mut dangers = [at_home; TRADES.len()];
        for (danger, (_, trade)) in dangers.iter_mut().zip(TRADES) {
            *danger = Danger {
                hurt: of("work_injury_claims", trade)? / 1.0e3 / FULL_TIME_HOURS,
                serious: of("work_injury_serious", trade)? / 1.0e5 / FULL_TIME_HOURS,
                fatal: of("work_injury_fatal", trade)? / 1.0e5 / FULL_TIME_HOURS,
                over_a_week,
            };
        }
        // Falls on bare ground over how far people walk. Being struck by a
        // vehicle is left out: the island has no traffic.
        let walkers = |key: &str, row: &str, column: &str| {
            item(key)?
                .table()
                .and_then(|t| t.get(row, column))
                .ok_or_else(|| format!("humans/{key} has no {row}"))
        };
        let oslo = |row: &str| walkers("walking_injuries_oslo", row, "value");
        let all_hurt = oslo("hurt_in_summer_half")?;
        let fell =
            all_hurt - oslo("struck_by_vehicle_in_year")? * oslo("share_of_struck_in_summer_half")?;
        let kept_off = (oslo("of_them_moderate")? + oslo("of_them_serious")?) / all_hurt;
        let km_h = 3.6
            * item("comfortable_walking_speed")?
                .central()
                .ok_or("humans/comfortable_walking_speed is not a speed")?;
        let women = oslo("women_among_not_struck")?;
        let falls = |sex: &str, share: f64| -> Result<Danger, String> {
            let people = 0.5
                * (walkers("population_oslo", sex, "2016")?
                    + walkers("population_oslo", sex, "2017")?);
            let km = people * walkers("walking_distance_oslo", sex, "value")? * SUMMER_HALF_DAYS;
            Ok(Danger {
                hurt: fell * share / km * km_h,
                serious: 0.0,
                fatal: 0.0,
                over_a_week: kept_off,
            })
        };
        let on_foot = [falls("women", women)?, falls("men", 1.0 - women)?];
        let claims = item("work_injury_types")?
            .table()
            .ok_or("humans/work_injury_types is not a table")?;
        let cuts = claims
            .get("Laceration, puncture, sting", "claims")
            .ok_or("humans/work_injury_types has no cuts")?;
        let all: f64 = claims.rows.iter().flat_map(|row| &row.values).sum();
        let infected = point("cuts_infected")?;
        Ok(Self {
            dangers,
            at_home,
            on_foot,
            goes_bad: cuts / all * infected,
        })
    }

    /// What `hours` of `trade` do to somebody of `sex` for whom the draw is `u`
    /// (0 to 1): nothing, or how badly they are hurt and the injury it adds.
    ///
    /// Injury is on the body's scale, on which a third is where somebody
    /// feels in danger and stops to rest, and one is death. The figures do
    /// not say where on it an injury falls, so each kind is spread evenly
    /// over a third: a choice.
    pub fn outcome(
        &self,
        trade: Trade,
        sex: BiologicalSex,
        hours: f64,
        u: f64,
    ) -> Option<(Harm, f64)> {
        let danger = match TRADES.iter().position(|(t, _)| *t == trade) {
            Some(at) => self.dangers[at],
            None if trade == Trade::OnFoot => self.on_foot[usize::from(sex == BiologicalSex::Male)],
            None => self.at_home,
        };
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
                (danger.over_a_week - (danger.serious + danger.fatal) / danger.hurt).max(0.0),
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

    /// Everybody who is up and about and not at work for `dt_s`: walking
    /// somewhere, or else at home, in the house or in the town. Babies who
    /// cannot crawl yet are where they were put. Whoever is on an errand or
    /// a timed journey is counted where that is stepped.
    pub(super) fn up_and_about(&mut self, dt_s: f64) {
        let up: Vec<(String, Trade)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, HumanStatus::Alive) && !h.circadian.asleep)
            .filter(|h| Moving::of(h) >= Moving::Crawls && !is_working(h.economy_action.kind))
            .filter_map(|h| {
                let id = h.agent_id();
                let (Ok(row), Ok(col)) = (
                    usize::try_from(h.position.row),
                    usize::try_from(h.position.col),
                ) else {
                    return None;
                };
                if self.actions.has_active(id)
                    || self.foraging.contains_key(id)
                    || self.water_trips.contains_key(id)
                {
                    return None;
                }
                let home = if self.townsfolk.contains(id) {
                    self.home_cell(id) == Some((row, col))
                } else {
                    self.is_at_home(id, (row, col))
                };
                let going_somewhere = match h.economy_action.kind {
                    ActionKind::Move | ActionKind::Explore => true,
                    ActionKind::SeekShelter => !home,
                    _ => false,
                };
                let trade = if going_somewhere && Moving::of(h) >= Moving::Walks {
                    Trade::OnFoot
                } else if home {
                    Trade::Home
                } else {
                    return None;
                };
                Some((id.to_string(), trade))
            })
            .collect();
        for (id, trade) in up {
            self.at_work(&id, trade, dt_s);
        }
    }

    /// Whoever this step's work, walking or being up at home hurt.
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
            let sex = *human.biological_sex();
            let draw = self.rng.gen_f64_01(mk_core::rng::RngKey::new(
                mk_core::rng::SubsystemId::Humans,
                human.profile.human_id.0 as u32,
                ACCIDENT_EPOCH.wrapping_add(n as u32),
                self.sim_time_s,
            ));
            if let Some((harm, injury)) =
                self.accident_model
                    .outcome(trade, sex, worked_s / 3_600.0, draw)
            {
                self.hurt(&id, trade, harm, injury);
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
    pub(super) fn hurt(&mut self, id: &str, trade: Trade, harm: Harm, injury: f64) {
        let tick = self.tick;
        let Some(h) = self.humans.registry.get_human_mut(id) else {
            return;
        };
        h.body.injure(injury);
        h.moved_by(feelings::HAD_AN_ACCIDENT, injury);
        let killed = h.body.is_fatally_injured();
        if killed {
            h.profile.status = HumanStatus::Dead;
            let how = match trade {
                Trade::Home => "accident at home",
                Trade::OnFoot => "fall while walking",
                _ => "accident at work",
            };
            h.death_reason = Some(how.to_string());
            crate::io::global_events::log_human_died(tick, id, h.age(), Some(how));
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
                let (harm, injury) = model.outcome(trade, BiologicalSex::Male, 1.0, u).unwrap();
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
        assert_eq!(
            model.outcome(Trade::Office, BiologicalSex::Male, 0.0, 0.0),
            None
        );
        assert_eq!(
            model.outcome(Trade::Forestry, BiologicalSex::Male, 1.0, 0.5),
            None
        );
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
                over_a_week: 0.0,
            };
        }
        life.accident_model.at_home.hurt = 0.0;
        for danger in &mut life.accident_model.on_foot {
            danger.hurt = 0.0;
        }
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
    fn a_year_at_home_hurts_as_many_as_acc_counts_and_keeps_few_off_work() {
        let model = model();
        let awake_h = YEAR_HOURS * (1.0 - 9.03 / 24.0);
        let hurt = model.at_home.hurt * awake_h;
        assert!((hurt - 1.0e6 / 5_334_200.0).abs() < 1e-12, "{hurt}");
        let chance = 1.0 - (-model.at_home.hurt).exp();
        let n = 1_000_000;
        let off_work = (0..n)
            .filter(|i| {
                let u = (f64::from(*i) + 0.5) / f64::from(n) * chance;
                match model
                    .outcome(Trade::Home, BiologicalSex::Male, 1.0, u)
                    .unwrap()
                    .0
                {
                    Harm::Minor => false,
                    Harm::OffWork => true,
                    worse => panic!("{worse:?} at home"),
                }
            })
            .count();
        assert_eq!(off_work, 37_000);
    }

    #[test]
    fn people_are_hurt_at_home_only_when_up_there_and_not_as_babies() {
        let mut life = island();
        for danger in &mut life.accident_model.dangers {
            danger.hurt = 0.0;
        }
        for danger in &mut life.accident_model.on_foot {
            danger.hurt = 0.0;
        }
        life.accident_model.at_home = Danger {
            hurt: 0.5,
            serious: 0.0,
            fatal: 0.0,
            over_a_week: 0.0,
        };
        life.accident_model.goes_bad = 0.0;
        let asleep = |life: &IslandLife, id: &str| {
            let h = life.humans.registry.get_human(id).unwrap();
            h.circadian.asleep
        };
        for _ in 0..36 * 60 {
            let before = life.accidents.len();
            life.advance(60).unwrap();
            // Healed at once, so that nobody is laid up by the last one.
            for h in life.humans.registry.get_all_humans_mut() {
                h.body.injury = 0.0;
            }
            for a in &life.accidents[before..] {
                assert_eq!((a.trade, a.harm), (Trade::Home, Harm::Minor), "{a:?}");
                assert!(!asleep(&life, &a.person), "{a:?} was asleep");
            }
        }
        let hurt: std::collections::BTreeSet<&str> =
            life.accidents.iter().map(|a| a.person.as_str()).collect();
        assert!(hurt.contains("Gem-D") || hurt.contains("Gem-K"), "{hurt:?}");
        assert!(hurt.iter().any(|id| life.townsfolk.contains(*id)));
        for id in hurt {
            let h = life.humans.registry.get_human(id).unwrap();
            assert!(Moving::of(h) >= Moving::Crawls, "{id}");
        }
    }

    #[test]
    fn walking_hurts_by_the_kilometre_and_women_more() {
        let model = model();
        let per_million_km = |of: Danger| of.hurt / (1.4 * 3.6) * 1.0e6;
        let [women, men] = model.on_foot.map(per_million_km);
        // 1,758 falls in 183 days, 57% of them women's.
        assert!(
            (women - 1_002.06e6 / (332_073.5 * 1.65 * 183.0)).abs() < 1e-9,
            "{women}"
        );
        assert!(
            (men - 755.94e6 / (330_501.0 * 1.55 * 183.0)).abs() < 1e-9,
            "{men}"
        );
        // An hour of walking is riskier than one at home, and safer than
        // one on a farm.
        for danger in model.on_foot {
            assert!(danger.hurt > model.at_home.hurt && danger.hurt < model.dangers[0].hurt);
        }
    }

    #[test]
    fn people_fall_only_when_they_are_walking() {
        let mut life = island();
        for danger in &mut life.accident_model.dangers {
            danger.hurt = 0.0;
        }
        life.accident_model.at_home.hurt = 0.0;
        life.accident_model.on_foot = [Danger {
            hurt: 5.0,
            serious: 0.0,
            fatal: 0.0,
            over_a_week: 0.0,
        }; 2];
        life.accident_model.goes_bad = 0.0;
        let mut on_errands = 0;
        for _ in 0..36 * 60 {
            let before = life.accidents.len();
            let out: Vec<String> = (life.foraging.keys())
                .chain(life.water_trips.keys())
                .cloned()
                .collect();
            life.advance(60).unwrap();
            for h in life.humans.registry.get_all_humans_mut() {
                h.body.injury = 0.0;
            }
            for a in &life.accidents[before..] {
                assert_eq!((a.trade, a.harm), (Trade::OnFoot, Harm::Minor), "{a:?}");
                let h = life.humans.registry.get_human(&a.person).unwrap();
                assert!(!h.circadian.asleep, "{a:?} was asleep");
                assert!(Moving::of(h) >= Moving::Walks, "{a:?} cannot walk");
                on_errands += usize::from(out.contains(&a.person));
            }
        }
        assert!(on_errands > 0, "nobody fell on the way to food or water");
    }

    #[test]
    fn a_boat_trip_is_not_walking_until_they_are_ashore() {
        let travel = |vessel, ashore| {
            Trade::of_action(&ActiveTimedActionKind::TravelLand {
                dest_row: 0,
                dest_col: 0,
                disembark_vessel_id: vessel,
                walk_s: 0.0,
                ashore,
            })
        };
        assert_eq!(travel(None, false), Some(Trade::OnFoot));
        assert_eq!(travel(Some(1), false), None);
        assert_eq!(travel(Some(1), true), Some(Trade::OnFoot));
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
            life.hurt("Gem-D", Trade::Forestry, Harm::Minor, 0.1);
            assert_eq!(ill(&life), expected);
        }
        // A second wound does not start the first one's illness over.
        let first = life.illness.infections["Gem-D"].clone();
        life.sim_time_s += 3_600;
        life.hurt("Gem-D", Trade::Forestry, Harm::Minor, 0.1);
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
        life.hurt(&worker, Trade::Teaching, Harm::OffWork, 0.6);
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
        life.hurt(&worker, Trade::Teaching, Harm::Serious, 0.95);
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
        life.hurt("Gem-D", Trade::Forestry, Harm::Fatal, 1.0);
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
