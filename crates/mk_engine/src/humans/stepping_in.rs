//! Who steps in when somebody is attacked in front of them (D96).
//!
//! From 81 assaults filmed in the streets of Copenhagen (Liebst et al. 2019;
//! `fixtures/reference/humans/stepping_in.json`): people who know somebody
//! in the fight are far likelier to step in than strangers, men likelier
//! than women, and anybody less likely the more others are there.

use mk_core::human::BiologicalSex;
use mk_core::rng::{RngKey, RngRegistry, SubsystemId};

use super::{feelings, HumanBeing};

/// Odds against a stranger's for somebody who knows one of those fighting.
const KNOWS_THEM: f64 = 20.52;
/// Odds of a man against a woman's.
const MAN: f64 = 3.60;
/// Odds for this many more people looking on: two standard deviations.
const MORE_LOOKING_ON: f64 = 0.28;
const MORE: f64 = 2.0 * 13.73;
/// People looking on, and the share of them men, in the usual case filmed.
const USUALLY_THERE: f64 = 18.28;
const USUALLY_MEN: f64 = 0.69;

/// People watched, and the share of them who stepped in and who knew
/// somebody in the fight.
const WATCHED: f64 = 747.0;
const WATCHED_STEPPED_IN: f64 = 0.29;
const WATCHED_KNEW: f64 = 0.29;
/// Everybody who stepped in, and the fights.
const ALL_WHO_STEPPED_IN: f64 = 217.0;
const FIGHTS: f64 = 81.0;
/// Shares of those watched who did so only to calm things, only to join in,
/// and both.
const CALMING: f64 = 0.20;
const JOINING: f64 = 0.05;
const BOTH: f64 = 0.04;

/// Keyed-RNG epoch for whether somebody steps in; the victim is mixed in.
const STEPS_IN_EPOCH: u32 = 0x5354_4550;

/// Odds that a stranger stepped in, in the usual case filmed.
///
/// The study gives only odds ratios. It watched everybody who stepped in and
/// a sample of those who did not, so the odds are worked back from its
/// counts: the split of friends between the two that its ratio needs, with
/// the sample then weighed up to everybody who was there.
fn a_strangers_odds() -> f64 {
    let helped = WATCHED * WATCHED_STEPPED_IN;
    let stood_by = WATCHED - helped;
    let knew = WATCHED * WATCHED_KNEW;
    // Of those who helped, how many knew somebody: more of them, higher odds.
    let (mut low, mut high) = (0.0, knew.min(helped));
    for _ in 0..60 {
        let x = 0.5 * (low + high);
        let ratio = (x / (helped - x)) / ((knew - x) / (stood_by - (knew - x)));
        if ratio < KNOWS_THEM {
            low = x;
        } else {
            high = x;
        }
    }
    let strangers_helped = helped - low;
    let strangers_stood_by = stood_by - (knew - low);
    let all_stood_by = USUALLY_THERE * FIGHTS - ALL_WHO_STEPPED_IN;
    strangers_helped / (strangers_stood_by * all_stood_by / stood_by)
}

/// Chance that one of `looking_on` people steps in to calm things. Those who
/// only join the fight are left out: whoever holds the blow against the
/// attacker may hit back of their own accord.
pub(super) fn chance(knows_them: bool, sex: BiologicalSex, looking_on: usize) -> f64 {
    let man = if sex == BiologicalSex::Male { 1.0 } else { 0.0 };
    let odds = a_strangers_odds()
        * if knows_them { KNOWS_THEM } else { 1.0 }
        * MAN.powf(man - USUALLY_MEN)
        * MORE_LOOKING_ON.powf((looking_on as f64 - USUALLY_THERE) / MORE);
    odds / (1.0 + odds) * (CALMING + BOTH) / (CALMING + JOINING + BOTH)
}

/// `attacker` has just hit `victim`, who lives. Each grown person who sees it
/// may step in. The blow has landed and nobody is kept from the next one:
/// what changes is what the victim and those who helped feel, and what the
/// victim holds against them. Returns those who stepped in.
pub(super) fn step_in(
    humans: &mut [HumanBeing],
    attacker: usize,
    victim: usize,
    tick: u64,
    rng: &RngRegistry,
) -> Vec<usize> {
    let [attacker_id, victim_id] = [attacker, victim].map(|i| humans[i].agent_id().to_string());
    let victim_key = humans[victim].profile.human_id.0 as u32;
    let there = humans[victim].whereabouts();
    let looking_on: Vec<usize> = (0..humans.len())
        .filter(|i| *i != attacker && *i != victim)
        .filter(|i| {
            let h = &humans[*i];
            matches!(h.profile.status, mk_core::human::HumanStatus::Alive)
                && !h.circadian.asleep
                && h.development.age_years >= super::autonomy::ADULT_CONSENT_AGE_YEARS
                && h.whereabouts().with(there)
        })
        .collect();
    let stepped_in: Vec<usize> = looking_on
        .iter()
        .copied()
        .filter(|i| {
            let h = &humans[*i];
            // Nobody puts themselves out for somebody they keep away from.
            if h.grudge_against(&victim_id) >= feelings::KEEPS_AWAY {
                return false;
            }
            let knows = |id: &String| {
                h.time_together.get(id).is_some_and(|hours| *hours > 0.0)
                    || h.pair_bond.as_ref() == Some(id)
            };
            let draw = rng.gen_f64_01(RngKey::new(
                SubsystemId::Humans,
                h.profile.human_id.0 as u32,
                STEPS_IN_EPOCH ^ victim_key,
                tick,
            ));
            draw < chance(
                knows(&attacker_id) || knows(&victim_id),
                *h.biological_sex(),
                looking_on.len(),
            )
        })
        .collect();
    for i in &stepped_in {
        let helper = humans[*i].agent_id().to_string();
        humans[*i].moved_by(feelings::STEPPED_IN, 1.0);
        humans[victim].settles_with(&helper, feelings::A_GIFT_MAKES_UP);
    }
    if !stepped_in.is_empty() {
        humans[victim].moved_by(feelings::STOOD_UP_FOR, 1.0);
    }
    stepped_in
}

#[cfg(test)]
mod tests {
    use super::super::GridPosition;
    use super::*;
    use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};

    #[test]
    fn the_figures_are_the_studys() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let figure = |key: &str, row: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .and_then(|i| i.table())
                .and_then(|t| t.get(row, "value"))
                .unwrap_or_else(|| panic!("{key} {row}"))
        };
        let odds = |row| figure("stepping_in_odds", row);
        assert_eq!(odds("knows_somebody_fighting"), KNOWS_THEM);
        assert_eq!(odds("man"), MAN);
        assert_eq!(odds("two_sd_more_bystanders"), MORE_LOOKING_ON);
        let seen = |row| figure("stepping_in_filmed", row);
        assert_eq!(seen("bystanders_mean"), USUALLY_THERE);
        assert_eq!(2.0 * seen("bystanders_sd"), MORE);
        assert_eq!(seen("men"), USUALLY_MEN);
        assert_eq!(seen("watched"), WATCHED);
        assert_eq!(seen("stepped_in"), WATCHED_STEPPED_IN);
        assert_eq!(seen("knew_somebody"), WATCHED_KNEW);
        assert_eq!(seen("all_who_stepped_in"), ALL_WHO_STEPPED_IN);
        assert_eq!(seen("fights"), FIGHTS);
        assert_eq!(seen("only_calming"), CALMING);
        assert_eq!(seen("only_joining"), JOINING);
        assert_eq!(seen("both"), BOTH);
    }

    #[test]
    fn as_many_step_in_as_were_filmed() {
        // Of everybody there, 217 in 81 fights stepped in: 2.7 of 18.
        let stranger = a_strangers_odds();
        let known = stranger * KNOWS_THEM;
        let share = |odds: f64| odds / (1.0 + odds);
        assert!((0.04..0.07).contains(&share(stranger)), "{stranger}");
        assert!((0.45..0.60).contains(&share(known)), "{known}");

        use BiologicalSex::{Female, Male};
        assert!(chance(true, Male, 3) > 5.0 * chance(false, Male, 3));
        assert!(chance(true, Male, 3) > chance(true, Female, 3));
        assert!(chance(true, Female, 3) > chance(true, Female, 30));
        for n in [1, 200] {
            assert!((0.0..1.0).contains(&chance(true, Male, n)));
        }
    }

    #[test]
    fn friends_who_see_it_step_in_and_the_victim_is_grateful() {
        use super::super::emotion::Feeling::{Gratitude, Pride};
        let person = |name: &str, age: f64, row: i32| {
            let mut human = HumanBeing::new(name.to_string(), BiologicalSex::Male);
            human.development.age_years = age;
            human.set_runtime_position(GridPosition::new(row, 2));
            if name != "victim" {
                human.time_together.insert("victim".into(), 300.0);
            }
            human
        };
        let mut humans = vec![
            person("attacker", 30.0, 2),
            person("victim", 30.0, 2),
            person("friend", 30.0, 2),
            person("asleep", 30.0, 2),
            person("child", 9.0, 2),
            person("elsewhere", 30.0, 3),
            person("enemy", 30.0, 2),
        ];
        humans[3].circadian.asleep = true;
        humans[6].wronged_by("victim", 0.9);
        let rng = RngRegistry::new([7; 32]);

        let first = (0..1_000)
            .find(|tick| !step_in(&mut humans.clone(), 0, 1, *tick, &rng).is_empty())
            .expect("a friend steps in sooner or later");
        let before = humans[1].body.vital_energy;
        assert_eq!(step_in(&mut humans, 0, 1, first, &rng), vec![2]);
        assert!(humans[1].emotion.stirred(Gratitude) > 0.2);
        assert!(humans[2].emotion.stirred(Pride) > 0.1);
        assert_eq!(
            humans[1].body.vital_energy, before,
            "the blow is not undone"
        );

        // As often as the chance says, and only the one friend who could.
        let times = (0..4_000)
            .map(|tick| step_in(&mut humans, 0, 1, tick, &rng))
            .inspect(|who| assert!(who.iter().all(|i| *i == 2)))
            .filter(|who| !who.is_empty())
            .count();
        let expected = chance(true, BiologicalSex::Male, 2);
        let share = times as f64 / 4_000.0;
        assert!(
            (share - expected).abs() < 0.03,
            "{share} against {expected}"
        );
    }
}
