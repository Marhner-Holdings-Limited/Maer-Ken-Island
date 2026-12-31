//! What somebody born here has not found out yet (owner, 2026-11-28; D103).
//!
//! A baby is born with a body and its needs: it eats and drinks what is in
//! reach, keeps warm, sleeps, goes to people, looks round and lashes out.
//! It has no idea that a tree can be felled, a wall built or a day's work
//! sold for money. It finds each of those out for itself, by being with
//! somebody who is doing it or by hitting on it while looking round, and
//! until then doing it never crosses its mind.
//!
//! People who came to the island grown, or were children in the households
//! that came, had their childhood elsewhere and know what people do.

use mk_core::rng::{RngExt, RngKey, RngRegistry, SubsystemId};
use serde::{Deserialize, Serialize};

use super::autonomy::AutonomousMind;
use crate::agents::ActionKind;

/// What nobody is born knowing can be done.
const LEARNT: [ActionKind; 9] = [
    ActionKind::Gather,
    ActionKind::Mine,
    ActionKind::Build,
    ActionKind::Craft,
    ActionKind::Transfer,
    ActionKind::Work,
    ActionKind::Code,
    ActionKind::WebSearch,
    ActionKind::SendEmail,
];

pub(super) const HOURS_PER_YEAR: f64 = 365.25 * 24.0;

/// Hours beside somebody doing it before a person sees what they are at.
/// A choice.
const WATCHED_H: f64 = 5.0;
/// How often looking round leads somebody to a thing of their own (1/h). A
/// choice.
const HITS_ON_IT_PER_H: f64 = 0.01;

const DISCOVERY_EPOCH: u32 = 0x4449_5343;

/// Something a mind does not know can be done, and how long it has watched.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotYetKnown {
    pub action: ActionKind,
    pub watched_h: f64,
}

impl AutonomousMind {
    /// The mind of a newborn, which knows only what it was born able to do.
    pub fn newborn() -> Self {
        Self {
            not_yet_known: LEARNT
                .into_iter()
                .map(|action| NotYetKnown {
                    action,
                    watched_h: 0.0,
                })
                .collect(),
            ..Self::default()
        }
    }

    /// Whether doing `action` could cross their mind.
    pub fn knows_of(&self, action: ActionKind) -> bool {
        self.not_yet_known.iter().all(|n| n.action != action)
    }

    /// They spent `hours` awake beside people doing each of `doing`.
    pub(super) fn watch(&mut self, doing: &[ActionKind], hours: f64) {
        for thing in &mut self.not_yet_known {
            if doing.contains(&thing.action) {
                thing.watched_h += hours;
            }
        }
        self.not_yet_known.retain(|n| n.watched_h < WATCHED_H);
    }

    /// They looked round for `hours`, and may have hit on something they
    /// could do with what is there. A computer has to be there to try.
    pub(super) fn look_round(
        &mut self,
        at_a_computer: bool,
        hours: f64,
        human_id: u64,
        tick: u64,
        rng_registry: &RngRegistry,
    ) {
        let within_reach: Vec<usize> = self
            .not_yet_known
            .iter()
            .enumerate()
            .filter(|(_, n)| match n.action {
                ActionKind::Code | ActionKind::WebSearch | ActionKind::SendEmail => at_a_computer,
                // Nobody stumbles on a job: they see others go to one.
                ActionKind::Work => false,
                _ => true,
            })
            .map(|(i, _)| i)
            .collect();
        if within_reach.is_empty() {
            return;
        }
        let mut rng = rng_registry.stream(RngKey::new(
            SubsystemId::Humans,
            human_id as u32,
            DISCOVERY_EPOCH,
            tick,
        ));
        if rng.gen_f64_01() < 1.0 - (-HITS_ON_IT_PER_H * hours).exp() {
            let pick = (rng.gen_f64_01() * within_reach.len() as f64) as usize;
            self.not_yet_known
                .remove(within_reach[pick.min(within_reach.len() - 1)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newborn_learns_what_it_watches_and_nothing_else() {
        let mut mind = AutonomousMind::newborn();
        assert!(mind.knows_of(ActionKind::SeekFood));
        assert!(!mind.knows_of(ActionKind::Build) && !mind.knows_of(ActionKind::Mine));
        mind.watch(&[ActionKind::Build], WATCHED_H - 1.0);
        assert!(!mind.knows_of(ActionKind::Build), "not at a glance");
        let saved = serde_json::to_string(&mind).unwrap();
        let mut mind: AutonomousMind = serde_json::from_str(&saved).unwrap();
        mind.watch(&[ActionKind::Build, ActionKind::Rest], 1.0);
        assert!(mind.knows_of(ActionKind::Build));
        assert!(!mind.knows_of(ActionKind::Mine));
    }

    #[test]
    fn somebody_who_looks_round_long_enough_finds_things_out_alone() {
        let mut mind = AutonomousMind::newborn();
        let rng = RngRegistry::new([7; 32]);
        for tick in 0..5_000 {
            mind.look_round(false, 1.0, 1, tick, &rng);
        }
        assert!(mind.knows_of(ActionKind::Mine) && mind.knows_of(ActionKind::Craft));
        // Not what takes a computer, or other people to work for.
        assert!(!mind.knows_of(ActionKind::Code) && !mind.knows_of(ActionKind::Work));
    }

    #[test]
    fn those_who_came_grown_know_what_people_do() {
        let mind = AutonomousMind::default();
        assert!(LEARNT.into_iter().all(|a| mind.knows_of(a)));
        assert!(!serde_json::to_string(&mind).unwrap().contains("not_yet"));
    }
}
