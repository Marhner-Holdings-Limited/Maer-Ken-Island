//! Persistent per-human action selection.
//!
//! This is a small embodied learning controller, not a pretrained model.
//! Every human owns its own value estimates and experience history. The
//! world supplies observations and consequences; the controller chooses an
//! action from the engine's currently executable action space.

use crate::agents::{ActionKind, AgentAction, AgentWorldObservation, CarryingState, ItemKind};
use crate::humans::core_systems::CoreSystemsSnapshot;
use crate::humans::dark_triad::DarkTriadSnapshot;
use crate::humans::formal_predictive_processing::FormalPredictiveProcessingSnapshot;
use crate::humans::genetics::GeneticsSnapshot;
use crate::humans::needs::NeedsSnapshot;
use crate::humans::neurochemistry::{BrainState, NeurochemistrySnapshot};
use crate::humans::reproduction::ReproductiveSystemSnapshot;
use mk_core::rng::{RngExt, RngKey, RngRegistry, SubsystemId};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const ACTIONS: [ActionKind; 19] = [
    ActionKind::Idle,
    ActionKind::Rest,
    ActionKind::SeekWater,
    ActionKind::SeekFood,
    ActionKind::SeekShelter,
    ActionKind::SocialApproach,
    ActionKind::Explore,
    ActionKind::Gather,
    ActionKind::Mine,
    ActionKind::Move,
    ActionKind::Build,
    ActionKind::Craft,
    ActionKind::Transfer,
    ActionKind::Harm,
    ActionKind::Code,
    ActionKind::Intimacy,
    ActionKind::WebSearch,
    ActionKind::SendEmail,
    // `Buy` is not here: nothing on the island is sold to be eaten yet.
    ActionKind::Work,
];
/// Below this age a child does not do an adult's work or use a computer.
pub const WORK_AGE_YEARS: f64 = 12.0;
/// Below this age a child does not take part in violent actions.
pub const MATURE_ACTION_AGE_YEARS: f64 = 16.0;
/// Below this age no inhabitant may initiate or participate in romantic/intimate actions.
pub const ADULT_CONSENT_AGE_YEARS: f64 = 18.0;

/// What a child of `age_years` does instead of `kind`, if `kind` is not for
/// their age: work-like and computer actions under [`WORK_AGE_YEARS`]
/// become exploring, violent ones under [`MATURE_ACTION_AGE_YEARS`] and
/// intimate ones under [`ADULT_CONSENT_AGE_YEARS`] become approaching someone (play).
/// `None` means the action stands.
pub fn age_substitute(kind: ActionKind, age_years: f64) -> Option<ActionKind> {
    match kind {
        ActionKind::Mine
        | ActionKind::Build
        | ActionKind::Craft
        | ActionKind::Work
        | ActionKind::Code
        | ActionKind::SendEmail
        | ActionKind::WebSearch
            if age_years < WORK_AGE_YEARS =>
        {
            Some(ActionKind::Explore)
        }
        ActionKind::Harm if age_years < MATURE_ACTION_AGE_YEARS => Some(ActionKind::SocialApproach),
        ActionKind::Intimacy if age_years < ADULT_CONSENT_AGE_YEARS => {
            Some(ActionKind::SocialApproach)
        }
        _ => None,
    }
}

/// Score that one unit of log odds is worth. Roughly fitted, not measured: of
/// 0 to 0.4 it is the value at which grown townspeople on four islands, held
/// thirty points from their usual mood for four days, worked and rested with
/// nearest the cited odds. On three other islands the effects pointed the
/// same way for work, company and exploring but were too noisy to confirm
/// their size (DEVIATIONS D48).
pub const MOOD_SCORE_PER_LOG_ODDS: f64 = 0.2;

/// What a mood adds to an action's score: nothing in the usual mood.
fn mood_score(action: ActionKind, mood_points: f64) -> f64 {
    MOOD_SCORE_PER_LOG_ODDS * mood_odds(action, mood_points).ln()
}

/// How much likelier (as odds) someone is to take up `action` for being
/// `mood_points` above their usual mood on a scale of 100: Taquet et al.
/// (2016), `mood_activity_odds` in the humans pack, read as the odds for each
/// ten points. People in a low mood turn to what lifts it, and do their
/// chores in a good one. Activities the source did not report keep even odds.
pub fn mood_odds(action: ActionKind, mood_points: f64) -> f64 {
    let per_ten_points = match action {
        ActionKind::Explore => 1.0 / 1.092,
        ActionKind::WebSearch => 1.0 / 1.074,
        ActionKind::SocialApproach | ActionKind::SendEmail => 1.0 / 1.068,
        ActionKind::SeekFood => 1.0 / 1.029,
        ActionKind::Work
        | ActionKind::Code
        | ActionKind::Gather
        | ActionKind::Mine
        | ActionKind::Craft
        | ActionKind::Build => 1.051,
        ActionKind::Rest => 1.038,
        _ => 1.0,
    };
    f64::powf(per_ten_points, mood_points / 10.0)
}

const MAX_EXPERIENCES: usize = 2_000;
const AUTONOMY_EPOCH: u32 = 0x4155_544F;

/// The 8 grid neighbours a human can step to in one tick.
const NEIGHBOUR_OFFSETS: [(i32, i32); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

/// Local access (0..1) to a sought resource at which a human uses what is
/// here instead of moving on to look for more. Matches the level at which
/// `needs::NeedsSnapshot::step` is calibrated to keep reserves topped up
/// indefinitely ("abundant" access, >~0.8): below it, staying put means
/// slowly running down, so the human keeps looking.
pub const SEEK_SATISFIED_ACCESS: f64 = 0.8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionPreference {
    pub action: ActionKind,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutonomousExperience {
    pub tick: u64,
    pub action: ActionKind,
    /// What the step taught: its reward less what the mind expected
    /// (`AutonomousMind::expected_reward` at the time).
    pub reward: f64,
    pub fitness_after: f64,
    #[serde(default = "default_action_success")]
    pub action_success: bool,
    #[serde(default)]
    pub caloric_access: f64,
    #[serde(default)]
    pub hydration_access: f64,
    #[serde(default)]
    pub shelter_quality: f64,
    #[serde(default)]
    pub hazard_index: f64,
    #[serde(default)]
    pub resource_abundance: f64,
}

/// Share of episodes of anger that come to blows (Averill 1983,
/// `anger_comes_to_blows` in the humans pack).
const COMES_TO_BLOWS: f64 = 0.10;
/// Keyed-RNG epoch for whether one does.
const TEMPER_EPOCH: u32 = 0x5445_4D50;

/// An episode of wanting to hit somebody more than anything else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Temper {
    /// Whether they are going to, and have not yet.
    strikes: bool,
    /// Hours since they last wanted to.
    calm_h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomousMind {
    pub preferences: Vec<ActionPreference>,
    pub last_action: AgentAction,
    pub last_fitness: f64,
    pub has_last_fitness: bool,
    pub total_reward: f64,
    /// The reward this mind has come to expect from a step, whatever it
    /// does: a running average of what its steps have brought. Actions are
    /// credited with how much better or worse they went than this, not with
    /// the reward itself (see [`AutonomousMind::learn_from_outcome`]).
    #[serde(default)]
    pub expected_reward: f64,
    pub experiences: VecDeque<AutonomousExperience>,
    pub learning_rate: f64,
    pub exploration_rate: f64,
    /// What they do not know can be done ([`super::discovery`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_yet_known: Vec<super::discovery::NotYetKnown>,
    /// What they have found out since birth, and what they make of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found_out: Vec<super::discovery::FoundOut>,
    /// The episode of anger they are in, if it has them wanting to hit
    /// somebody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temper: Option<Temper>,
}

impl Default for AutonomousMind {
    fn default() -> Self {
        Self {
            preferences: ACTIONS
                .into_iter()
                // A liking for work is kept once they have worked, as in
                // minds saved before work could be chosen.
                .filter(|action| *action != ActionKind::Work)
                .map(|action| ActionPreference { action, value: 0.0 })
                .collect(),
            last_action: AgentAction::idle(),
            last_fitness: 0.0,
            has_last_fitness: false,
            total_reward: 0.0,
            expected_reward: 0.0,
            experiences: VecDeque::new(),
            learning_rate: 0.2,
            exploration_rate: 0.15,
            not_yet_known: Vec::new(),
            found_out: Vec::new(),
            temper: None,
        }
    }
}

impl AutonomousMind {
    /// They want to hit somebody more than anything else. Most who do keep
    /// their hands to themselves: it is settled once for each episode of
    /// anger, not again every minute it lasts, and a blow struck is the end
    /// of it.
    fn strikes_out(&mut self, human_id: u64, tick: u64, rng_registry: &RngRegistry) -> bool {
        let temper = self.temper.get_or_insert_with(|| {
            let key = RngKey::new(SubsystemId::Humans, human_id as u32, TEMPER_EPOCH, tick);
            Temper {
                strikes: rng_registry.gen_f64_01(key) < COMES_TO_BLOWS,
                calm_h: 0.0,
            }
        });
        temper.calm_h = 0.0;
        std::mem::take(&mut temper.strikes)
    }

    /// Time passes. An episode is over once they have not wanted to hit
    /// anybody for as long as anger lasts.
    pub(super) fn calm_down(&mut self, hours: f64) {
        if let Some(temper) = &mut self.temper {
            temper.calm_h += hours;
            if temper.calm_h >= super::emotion::Feeling::Anger.lasts_h() {
                self.temper = None;
            }
        }
    }

    /// Choose in their usual mood ([`Self::choose_in_mood`]).
    #[allow(clippy::too_many_arguments)]
    pub fn choose_action(
        &mut self,
        needs: &NeedsSnapshot,
        observation: &AgentWorldObservation,
        genetics: &GeneticsSnapshot,
        carrying: &CarryingState,
        dark_triad: &DarkTriadSnapshot,
        core_systems: &CoreSystemsSnapshot,
        reproduction: &ReproductiveSystemSnapshot,
        neurochemistry: &NeurochemistrySnapshot,
        policy: Option<&FormalPredictiveProcessingSnapshot>,
        dying: Option<super::dying::Dying>,
        human_id: u64,
        tick: u64,
        rng_registry: &RngRegistry,
    ) -> AgentAction {
        self.choose_in_mood(
            0.0,
            needs,
            observation,
            genetics,
            carrying,
            dark_triad,
            core_systems,
            reproduction,
            neurochemistry,
            policy,
            dying,
            human_id,
            tick,
            rng_registry,
        )
    }

    /// Choose what to do next, `mood_points` from their usual mood
    /// (`EmotionSnapshot::mood_points`).
    ///
    /// Mood tilts the choice toward the odds Taquet et al. (2016) measured
    /// ([`mood_odds`]), by adding [`MOOD_SCORE_PER_LOG_ODDS`] of each action's
    /// log odds to its score. A want that far outweighs the rest, such as real
    /// hunger, still wins, and mood does not touch somebody dying or on their
    /// way to bed.
    #[allow(clippy::too_many_arguments)]
    pub fn choose_in_mood(
        &mut self,
        mood_points: f64,
        needs: &NeedsSnapshot,
        observation: &AgentWorldObservation,
        genetics: &GeneticsSnapshot,
        carrying: &CarryingState,
        dark_triad: &DarkTriadSnapshot,
        core_systems: &CoreSystemsSnapshot,
        reproduction: &ReproductiveSystemSnapshot,
        neurochemistry: &NeurochemistrySnapshot,
        policy: Option<&FormalPredictiveProcessingSnapshot>,
        dying: Option<super::dying::Dying>,
        human_id: u64,
        tick: u64,
        rng_registry: &RngRegistry,
    ) -> AgentAction {
        // Discrete sleep/wake gate: once the real melatonin-driven brain
        // state (`neurochemistry.rs`) crosses into `Fatigued`, sleep wins
        // over deliberation outright rather than just nudging `Rest`'s
        // score up alongside every other drive — a genuinely asleep human
        // does not weigh options. `neurochemistry` lags the current tick by
        // one step (see call site), same lag already tolerated elsewhere
        // in this pipeline. A brain can be that tired and still awake; then
        // somebody dying of thirst gets up and drinks.
        if neurochemistry.modulation_effects.current_brain_state == BrainState::Fatigued
            && (neurochemistry.asleep || dying.is_none())
        {
            let action = AgentAction {
                kind: ActionKind::Rest,
                intensity: intensity_for(ActionKind::Rest, needs, dark_triad, reproduction),
            };
            self.last_action = action.clone();
            return action;
        }

        let mut rng = rng_registry.stream(RngKey::new(
            SubsystemId::Humans,
            human_id as u32,
            AUTONOMY_EPOCH,
            tick,
        ));
        let mood_points = if policy.is_some() && dying.is_none() {
            mood_points
        } else {
            0.0
        };
        let mut selected = ActionKind::Idle;
        let mut best_score = f64::NEG_INFINITY;
        // What they do if they want to hit somebody and do not.
        let mut instead = (ActionKind::Idle, f64::NEG_INFINITY);
        let in_context = self.context_preferences(observation);
        for (action, in_context) in ACTIONS.into_iter().zip(in_context) {
            // Hard gate, not just a zeroed drive score: without it, a large
            // enough learned preference or exploration-noise draw could
            // still pick `Code`/`WebSearch`/`SendEmail` for a human who
            // isn't physically at an in-world computer with their own
            // network account (`AgentWorldObservation::computer_access`).
            if matches!(
                action,
                ActionKind::Code | ActionKind::WebSearch | ActionKind::SendEmail
            ) && observation.computer_access <= 0.0
            {
                continue;
            }
            // Nor does anybody do what they have no idea can be done.
            if !self.knows_of(action) {
                continue;
            }
            // Nobody works at a job they do not have.
            if action == ActionKind::Work && observation.wage_need <= 0.0 {
                continue;
            }
            // What was learned about an action that serves a need is worth
            // only as much as the need is felt now (alliesthesia; see
            // [`incentive`]): without it a learned taste for eating outbids
            // everything else even on a full stomach, and a learned taste for
            // intimacy outbids its own satiety.
            let learned =
                (self.preference(action) + in_context) * incentive(action, needs, reproduction);
            let score = learned
                + self.worth_doing(action)
                    * drive_for(
                        action,
                        needs,
                        observation,
                        genetics,
                        carrying,
                        dark_triad,
                        core_systems,
                        reproduction,
                    )
                + (rng.gen_f64_01() - 0.5) * self.exploration_rate
                // Formal predictive processing's policy, a prior over the
                // need-serving actions: what its hierarchy expects to relieve
                // the goal deficit, and what its critic has learned did.
                + policy.map_or(0.0, |p| p.decision_bias(action))
 + mood_score(action, mood_points)
                + calling_score(action, observation);
            // Someone who feels themselves dying wants to live.
            let score = dying.map_or(score, |d| d.weigh(action, score, needs));
            if score > best_score {
                best_score = score;
                selected = action;
            }
            if action != ActionKind::Harm && score > instead.1 {
                instead = (action, score);
            }
        }
        if selected == ActionKind::Harm && !self.strikes_out(human_id, tick, rng_registry) {
            selected = instead.0;
        }
        let action = AgentAction {
            kind: selected,
            intensity: intensity_for(selected, needs, dark_triad, reproduction),
        };
        self.last_action = action.clone();
        action
    }

    pub fn learn_from_outcome(
        &mut self,
        needs: &NeedsSnapshot,
        observation: &AgentWorldObservation,
        tick: u64,
        action_success: bool,
    ) {
        self.see_how_it_went(self.last_action.kind, action_success);
        let fitness_after = fitness(needs);
        if !self.has_last_fitness {
            self.last_fitness = fitness_after;
            self.has_last_fitness = true;
            return;
        }
        let reward = fitness_after - self.last_fitness + if action_success { 0.0 } else { -0.1 };
        self.total_reward += reward;
        // What an action teaches is the surprise in what it brought: the
        // reward less what this mind expected from any step (the prediction
        // error of Rescorla & Wagner 1972, which dopamine neurons signal;
        // Schultz, Dayan & Montague 1997, *Science* 275:1593). A body that
        // drains steadily between meals loses a little fitness on every step
        // whatever it does; learning from the raw reward taught every
        // ordinary action to be worse than one never tried, until a sated
        // founder chose intimacy, the one action left at zero, hundreds of
        // times a day.
        let surprise = reward - self.expected_reward;
        self.expected_reward += self.learning_rate * surprise;
        if self.last_action.kind == ActionKind::Work
            && !self
                .preferences
                .iter()
                .any(|p| p.action == ActionKind::Work)
        {
            self.preferences.push(ActionPreference {
                action: ActionKind::Work,
                value: 0.0,
            });
        }
        if let Some(preference) = self
            .preferences
            .iter_mut()
            .find(|preference| preference.action == self.last_action.kind)
        {
            // The error is measured from what this action was already thought
            // to be worth, as in Rescorla & Wagner's rule, so its worth
            // settles. Adding up every surprise instead, each meal's gain
            // came off whatever was done after it, for good.
            preference.value = (preference.value
                + self.learning_rate * (surprise - preference.value))
                .clamp(-1.0, 1.0);
        }
        self.experiences.push_back(AutonomousExperience {
            tick,
            action: self.last_action.kind,
            reward: surprise,
            fitness_after,
            action_success,
            caloric_access: observation.caloric_access,
            hydration_access: observation.hydration_access,
            shelter_quality: observation.shelter_quality,
            hazard_index: observation.hazard_index,
            resource_abundance: observation.resource_abundance,
        });
        if self.experiences.len() > MAX_EXPERIENCES {
            self.experiences.pop_front();
        }
        self.last_fitness = fitness_after;
    }

    /// Apply the physical consequence of an exploratory action. Movement is
    /// bounded by the authoritative world grid and uses a separate keyed
    /// stream, so replay does not depend on call order.
    pub fn apply_movement(
        &self,
        position: &mut crate::agents::GridPosition,
        topology: &crate::topology::GridTopology,
        human_id: u64,
        tick: u64,
        rng_registry: &RngRegistry,
    ) {
        if !matches!(
            self.last_action.kind,
            ActionKind::Move | ActionKind::Explore | ActionKind::SocialApproach
        ) {
            return;
        }
        let mut rng = rng_registry.stream(RngKey::new(
            SubsystemId::Humans,
            human_id as u32,
            AUTONOMY_EPOCH.wrapping_add(1),
            tick,
        ));
        let direction = rng.gen_i64_range(0, 7);
        let (row_delta, col_delta) = NEIGHBOUR_OFFSETS[direction as usize];
        // Longitude wraps around the planet and stops at an island's edge;
        // latitude stops at the poles and at the edge.
        position.row = topology.clamp_row(position.row + row_delta) as i32;
        position.col = topology.resolve_col(position.col + col_delta) as i32;
    }

    /// Directed search for the resource a `SeekFood`/`SeekWater`/
    /// `SeekShelter` action is after. When the current cell already offers
    /// at least [`SEEK_SATISFIED_ACCESS`] of it the human stays put and uses
    /// it; otherwise they step to whichever of the 8 neighbouring cells
    /// perceptibly offers the most of it. On a plateau where no neighbour is
    /// better (a featureless ice sheet or desert), they keep searching with a
    /// keyed random step rather than waiting in place. Returns the new
    /// position, or `None` when the action is not a seek or no step is taken.
    #[allow(clippy::too_many_arguments)]
    pub fn directed_seek_step(
        &self,
        here: &AgentWorldObservation,
        position: crate::agents::GridPosition,
        topology: &crate::topology::GridTopology,
        human_id: u64,
        tick: u64,
        rng_registry: &RngRegistry,
        observe: impl Fn(&crate::agents::GridPosition) -> AgentWorldObservation,
    ) -> Option<crate::agents::GridPosition> {
        let access = |observation: &AgentWorldObservation| match self.last_action.kind {
            ActionKind::SeekFood => Some(observation.caloric_access),
            ActionKind::SeekWater => Some(observation.hydration_access),
            ActionKind::SeekShelter => Some(observation.shelter_quality),
            _ => None,
        };
        let here_access = access(here)?;
        if here_access >= SEEK_SATISFIED_ACCESS {
            return None;
        }
        let neighbours: Vec<crate::agents::GridPosition> = NEIGHBOUR_OFFSETS
            .iter()
            .map(|(row_delta, col_delta)| crate::agents::GridPosition {
                row: topology.clamp_row(position.row + row_delta) as i32,
                col: topology.resolve_col(position.col + col_delta) as i32,
            })
            .filter(|candidate| *candidate != position)
            .collect();
        let best = neighbours
            .iter()
            .filter_map(|candidate| access(&observe(candidate)).map(|value| (*candidate, value)))
            .filter(|(_, value)| *value > here_access)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(candidate, _)| candidate);
        if best.is_some() || neighbours.is_empty() {
            return best;
        }
        let pick = rng_registry.gen_f64_01(RngKey::new(
            SubsystemId::Humans,
            human_id as u32,
            AUTONOMY_EPOCH.wrapping_add(2),
            tick,
        ));
        let index = ((pick * neighbours.len() as f64) as usize).min(neighbours.len() - 1);
        Some(neighbours[index])
    }

    /// Whether the current action has enough local environmental support to
    /// count as successful. Material actions also require the economy
    /// executor's stronger success result.
    pub fn environment_supports_action(&self, observation: &AgentWorldObservation) -> bool {
        match self.last_action.kind {
            ActionKind::SeekFood => observation.caloric_access > 0.0,
            ActionKind::SeekWater => observation.hydration_access > 0.0,
            ActionKind::SeekShelter => observation.shelter_quality > 0.0,
            ActionKind::SocialApproach => observation.social_density > 0.0,
            ActionKind::Explore => observation.hazard_index < 1.0,
            ActionKind::Harm => observation.social_density > 0.0,
            ActionKind::Code => observation.computer_access > 0.0,
            ActionKind::WebSearch | ActionKind::SendEmail => {
                observation.computer_access > 0.0 && observation.computer_bridge_available > 0.0
            }
            // Someone must be nearby to attempt with at all — whether the
            // attempt actually *succeeds* is a separate, stronger check
            // (the target's own real willingness) resolved in
            // `HumanSystem::step`'s intimacy-resolution pass, the same
            // split `Harm` uses between "a target exists" and "governance
            // allows it."
            ActionKind::Intimacy => observation.social_density > 0.0,
            _ => true,
        }
    }

    fn preference(&self, action: ActionKind) -> f64 {
        self.preferences
            .iter()
            .find(|preference| preference.action == action)
            .map_or(0.0, |preference| preference.value)
    }

    /// Kernel-weighted recall, for each of [`ACTIONS`]: every remembered
    /// experience of an action votes with weight 1 / (1 + distance) between
    /// its context and now. Memory is bounded at [`MAX_EXPERIENCES`] and is
    /// gone through once per decision, oldest first.
    fn context_preferences(&self, observation: &AgentWorldObservation) -> [f64; ACTIONS.len()] {
        // Summed reward and weight.
        let mut votes = [(0.0, 0.0); ACTIONS.len()];
        // People do the same thing for minutes on end.
        let mut last: Option<(ActionKind, usize)> = None;
        for experience in &self.experiences {
            let slot = match last {
                Some((action, slot)) if action == experience.action => slot,
                _ => {
                    let Some(slot) = ACTIONS.iter().position(|a| *a == experience.action) else {
                        continue;
                    };
                    last = Some((experience.action, slot));
                    slot
                }
            };
            let distance = (experience.caloric_access - observation.caloric_access).abs()
                + (experience.hydration_access - observation.hydration_access).abs()
                + (experience.shelter_quality - observation.shelter_quality).abs()
                + (experience.hazard_index - observation.hazard_index).abs()
                + (experience.resource_abundance - observation.resource_abundance).abs();
            let weight = 1.0 / (1.0 + distance);
            votes[slot].0 += experience.reward * weight;
            votes[slot].1 += weight;
        }
        votes.map(|(reward, weight)| {
            if weight == 0.0 {
                0.0
            } else {
                (reward / weight).clamp(-1.0, 1.0)
            }
        })
    }
}

fn default_action_success() -> bool {
    true
}

/// How much of what has been learned about `action` the body's present
/// state lets count. Eating and drinking are rewarding in proportion to the
/// hunger or thirst they relieve: the pleasantness of food and drink
/// follows internal state, so the same stimulus a hungry person finds good
/// is indifferent or unpleasant to a sated one (alliesthesia; Cabanac 1971,
/// *Science* 173:1103-1107). Desire is the same after an act: its learned
/// value counts as much as the satiety the drive already respects has worn
/// off (`ReproductiveSystemSnapshot::satisfaction`), and so is company's
/// ([`NeedsSnapshot::company`]) and an outing's
/// ([`NeedsSnapshot::outings`]). Every other action keeps
/// its learned value whole.
fn incentive(
    action: ActionKind,
    needs: &NeedsSnapshot,
    reproduction: &ReproductiveSystemSnapshot,
) -> f64 {
    match action {
        ActionKind::SeekFood => needs.hunger,
        ActionKind::SeekWater => needs.thirst,
        ActionKind::Intimacy => (1.0 - reproduction.satisfaction) * (1.0 - reproduction.put_off),
        ActionKind::SocialApproach => 1.0 - needs.company,
        ActionKind::Explore => 1.0 - needs.outings,
        _ => 1.0,
    }
    .clamp(0.0, 1.0)
}

fn fitness(needs: &NeedsSnapshot) -> f64 {
    needs.glucose * 0.45 + needs.hydration * 0.35 + (1.0 - needs.fatigue) * 0.20
}

/// How far what somebody wants to become turns them to one kind of work
/// rather than another. A choice: a whole calling and a full liking for one
/// kind weigh at most as much as doubling the odds of it by mood does.
const CALLING_SCORE: f64 = 0.1;

/// Nobody hungry or thirsty enough to feel it follows a calling instead:
/// those drives are several times as strong.
fn calling_score(action: ActionKind, observation: &AgentWorldObservation) -> f64 {
    let Some(pull) = observation.work_pull else {
        return 0.0;
    };
    CALLING_SCORE
        * match action {
            ActionKind::Gather => pull.gather,
            ActionKind::Mine => pull.mine,
            ActionKind::Build => pull.build,
            _ => 0.0,
        }
}

#[allow(clippy::too_many_arguments)]
fn drive_for(
    action: ActionKind,
    needs: &NeedsSnapshot,
    observation: &AgentWorldObservation,
    genetics: &GeneticsSnapshot,
    carrying: &CarryingState,
    dark_triad: &DarkTriadSnapshot,
    core_systems: &CoreSystemsSnapshot,
    reproduction: &ReproductiveSystemSnapshot,
) -> f64 {
    // The `willsys` gate: an urge only pushes action selection once it has
    // genuinely reached cognition this tick (`core_systems.rs`'s real
    // chaos-perturbed, willpower-gated urge pipeline) — not just background
    // pressure. Previously computed every tick and read by nothing; this is
    // its first real consumer.
    let willed_urge = |kind_score: f64| -> f64 {
        if core_systems.willpower_available {
            kind_score
        } else {
            0.0
        }
    };

    match action {
        ActionKind::SeekFood => needs.hunger * (0.6 + observation.caloric_access * 0.4),
        ActionKind::SeekWater => needs.thirst * (0.6 + observation.hydration_access * 0.4),
        ActionKind::SeekShelter => {
            // The cold drives people in as far as they feel it, until there
            // is nowhere warmer for them to go.
            let cold = if observation.air.is_some_and(|air| air.at_the_fire) {
                0.0
            } else {
                needs.cold
            };
            (needs.fatigue * 0.35 + (1.0 - observation.shelter_quality) * 0.65).max(cold)
        }
        ActionKind::Rest => (needs.fatigue * 0.9).max(needs.hot),
        ActionKind::SocialApproach => {
            // Company satisfies, as food does: without that people sought it
            // most of every waking hour, however much they had just had.
            (observation.social_density * 0.6
                + genetics.extraversion * 0.35
                + willed_urge(core_systems.chaotic_urges.social) * 0.3)
                * (1.0 - needs.company)
        }
        ActionKind::Explore => {
            // Curiosity is satisfied too, for a while: without that people
            // wandered ten hours of every day.
            (observation.hazard_index.mul_add(-0.3, 0.4)
                + genetics.novelty_seek * 0.35
                + willed_urge(core_systems.chaotic_urges.exploration) * 0.3)
                * (1.0 - needs.outings)
        }
        ActionKind::Gather => {
            needs.hunger * 0.25 + needs.thirst * 0.25 + observation.resource_abundance * 0.25
        }
        ActionKind::Mine => observation.resource_abundance * 0.4,
        ActionKind::Craft => observation.shelter_quality * 0.2 + material_readiness(carrying) * 0.4,
        ActionKind::Build => observation.shelter_quality * 0.2 + building_readiness(carrying) * 0.6,
        ActionKind::Move => observation.social_density * 0.2,
        // A friend's hunger is felt as one's own would be, as far as somebody
        // feels for others at all.
        ActionKind::Transfer => {
            observation.social_density * 0.2
                + observation.friend_hunger * (1.0 - dark_triad.narcissism_empathy_deficit)
        }
        ActionKind::Idle => 0.05,
        // Driven by this human's own real-time malice/vengeance (dark_triad.rs
        // couples both to hate/anger/resentment/humiliation, gated by
        // remorse deficit), and requires someone nearby to act on. Nothing
        // bars it and nothing pushes it: it comes of what people have been
        // through (`super::feelings`) and who they are.
        ActionKind::Harm => {
            observation.social_density
                * (dark_triad.active_malice * 0.6 + dark_triad.revenge_in_reach() * 0.4)
        }
        // Requires a real Computer Room at this human's position
        // (`observation.computer_access`), driven by the same willed
        // achievement urge that would also apply to a future "invent"/
        // "build" ambition — genuinely gated by `willsys`'s gateway, not
        // always-on busywork.
        ActionKind::Code => {
            observation.computer_access
                * (0.3 + willed_urge(core_systems.chaotic_urges.achievement))
        }
        // Driven by this human's own real libido/attraction — some humans
        // attempt this "just cause," some from real attraction, some
        // wanting closeness, some for reproduction (the willed
        // reproduction urge term covers that last case) — the attempt
        // itself does not require the *target's* consent to be scored;
        // only the resolution in `HumanSystem::step` checks the target's
        // real willingness before anything succeeds. Requires someone
        // nearby to attempt with — enforced by the hard feasibility gate
        // (`social_density > 0`), not by scaling desire with crowd size: a
        // couple alone together wants closeness no less than one in a crowd.
        // Libido is the trait-level desire, arousal the momentary state
        // (stepped in `reproduction`, suppressed by exhaustion); both drive it.
        // Satiety holds it down after an act: desire is the drive less what
        // the last act still satisfies, which wears off over days. Without
        // it a willing couple chose intimacy more than half of every waking
        // minute, where real couples manage about once a week.
        ActionKind::Intimacy if reproduction.nobody_wanted_about => 0.0,
        ActionKind::Intimacy => {
            (reproduction.libido * 0.5
                + reproduction.arousal * 0.3
                + reproduction.attraction_average * 0.3
                + willed_urge(core_systems.chaotic_urges.reproduction) * 0.2)
                * (1.0 - reproduction.satisfaction.clamp(0.0, 1.0))
                * (1.0 - reproduction.put_off.clamp(0.0, 1.0))
        }
        // Curiosity proxy: same `exploration` willed urge and
        // `novelty_seek` trait that drive physical `Explore`, gated by
        // both a real machine (`computer_access` — this human's own
        // `NetworkAccount` on a `ComputerRoom` property) and the bridge
        // being configured (`computer_bridge_available`, a per-world
        // singleton) — see `ActionKind::WebSearch` doc.
        ActionKind::WebSearch => {
            observation.computer_access
                * observation.computer_bridge_available
                * (genetics.novelty_seek * 0.4
                    + willed_urge(core_systems.chaotic_urges.exploration) * 0.6)
        }
        // Bonding proxy: same `social` willed urge that drives
        // `SocialApproach`, applied to a real remote contact instead of a
        // nearby human. Gated the same way as `WebSearch`.
        ActionKind::SendEmail => {
            observation.computer_access
                * observation.computer_bridge_available
                * (willed_urge(core_systems.chaotic_urges.social) * 0.7
                    + genetics.extraversion * 0.3)
        }
        // A wage is the next meal, so want of money moves them as hunger does.
        ActionKind::Work => {
            (genetics.heritable_stability * 0.6 + needs.hunger.max(observation.wage_need) * 0.4)
                * (1.0 - needs.fatigue)
        }
        ActionKind::Buy => (needs.hunger * 0.6 + needs.thirst * 0.4).clamp(0.0, 1.0),
    }
}

fn material_readiness(carrying: &CarryingState) -> f64 {
    [ItemKind::Wood, ItemKind::Stone, ItemKind::Fiber]
        .into_iter()
        .map(|kind| (carrying.count(kind) as f64 / 3.0).min(1.0))
        .fold(0.0, f64::max)
}

fn building_readiness(carrying: &CarryingState) -> f64 {
    let planks = carrying.count(ItemKind::Planks) as f64 / 6.0;
    let masonry = carrying.count(ItemKind::Masonry) as f64 / 16.0;
    planks.max(masonry).min(1.0)
}

fn intensity_for(
    action: ActionKind,
    needs: &NeedsSnapshot,
    dark_triad: &DarkTriadSnapshot,
    reproduction: &ReproductiveSystemSnapshot,
) -> f64 {
    let urgency = match action {
        ActionKind::SeekFood | ActionKind::Gather => needs.hunger,
        ActionKind::SeekWater => needs.thirst,
        ActionKind::Rest | ActionKind::SeekShelter => needs.fatigue,
        ActionKind::Harm => dark_triad.active_malice.max(dark_triad.revenge_in_reach()),
        ActionKind::Intimacy => reproduction.libido,
        _ => 0.5,
    };
    urgency.clamp(0.05, 1.0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn children_do_not_do_adult_actions() {
        use ActionKind::*;
        // Babies and small children: no work, no computer, no violence, no sex.
        for kind in [Mine, Build, Craft, Code, SendEmail, WebSearch] {
            assert_eq!(age_substitute(kind, 6.0), Some(Explore), "{kind:?}");
        }
        for kind in [Harm, Intimacy] {
            assert_eq!(age_substitute(kind, 6.0), Some(SocialApproach), "{kind:?}");
        }
        // Teenagers may work and use a computer but not the mature actions.
        assert_eq!(age_substitute(Build, 13.0), None);
        assert_eq!(age_substitute(Code, 14.0), None);
        assert_eq!(age_substitute(Harm, 15.9), Some(SocialApproach));
        assert_eq!(age_substitute(Intimacy, 15.9), Some(SocialApproach));
        assert_eq!(age_substitute(Intimacy, 17.9), Some(SocialApproach));
        // Adults and everyday child actions are untouched.
        for kind in [Mine, Build, Harm, Code, WebSearch, SendEmail] {
            assert_eq!(age_substitute(kind, 16.0), None, "{kind:?}");
        }
        for kind in [Mine, Build, Harm, Intimacy, Code, WebSearch, SendEmail] {
            assert_eq!(age_substitute(kind, 18.0), None, "{kind:?}");
            assert_eq!(age_substitute(kind, 40.0), None, "{kind:?}");
        }
        for kind in [
            Idle,
            Rest,
            SeekWater,
            SeekFood,
            SeekShelter,
            SocialApproach,
            Explore,
            Gather,
            Move,
            Transfer,
        ] {
            assert_eq!(age_substitute(kind, 3.0), None, "{kind:?}");
        }
    }

    use super::*;
    use mk_core::human::{HumanId, HumanProfile, HumanSchema};

    #[test]
    fn every_action_kind_variant_is_in_the_selectable_actions_list() {
        // Regression test: `Code` was fully wired into `drive_for`,
        // `intensity_for`, and `environment_supports_action` but never
        // added to the `ACTIONS` array `choose_action` actually iterates —
        // so it could never be selected despite compiling and testing
        // clean everywhere else. This exhaustive match forces a compile
        // error (not just a silent gap) the next time a variant is added
        // here without also being added to `ACTIONS`.
        fn assert_in_actions(kind: ActionKind) {
            assert!(
                ACTIONS.contains(&kind),
                "{kind:?} is a real ActionKind variant but missing from ACTIONS — it will \
                 compile and pass its own unit tests but can never actually be selected"
            );
        }
        let sample = ActionKind::Idle;
        match sample {
            ActionKind::Idle => {}
            ActionKind::Rest => {}
            ActionKind::SeekWater => {}
            ActionKind::SeekFood => {}
            ActionKind::SeekShelter => {}
            ActionKind::SocialApproach => {}
            ActionKind::Explore => {}
            ActionKind::Gather => {}
            ActionKind::Mine => {}
            ActionKind::Move => {}
            ActionKind::Build => {}
            ActionKind::Craft => {}
            ActionKind::Transfer => {}
            ActionKind::Harm => {}
            ActionKind::Code => {}
            ActionKind::Intimacy => {}
            ActionKind::WebSearch => {}
            ActionKind::SendEmail => {}
            ActionKind::Work => {}
            ActionKind::Buy => {}
        }
        for kind in [
            ActionKind::Idle,
            ActionKind::Rest,
            ActionKind::SeekWater,
            ActionKind::SeekFood,
            ActionKind::SeekShelter,
            ActionKind::SocialApproach,
            ActionKind::Explore,
            ActionKind::Gather,
            ActionKind::Mine,
            ActionKind::Move,
            ActionKind::Build,
            ActionKind::Craft,
            ActionKind::Transfer,
            ActionKind::Harm,
            ActionKind::Code,
            ActionKind::Intimacy,
            ActionKind::WebSearch,
            ActionKind::SendEmail,
            ActionKind::Work,
        ] {
            assert_in_actions(kind);
        }
        // Nothing is sold to eat yet, so buying cannot be chosen.
        assert!(!ACTIONS.contains(&ActionKind::Buy));
    }

    #[test]
    fn a_learned_taste_for_eating_does_not_outbid_a_full_stomach() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("autonomy_test"),
        );
        let mut sated = NeedsSnapshot::from_profile(&profile);
        sated.glucose = 1.0;
        sated.hunger = 0.0;
        let mut hungry = sated.clone();
        hungry.glucose = 0.3;
        hungry.hunger = 0.7;
        // Eating has been nothing but rewarding: the strongest preference
        // a mind can hold.
        let mut mind = AutonomousMind::default();
        for preference in mind.preferences.iter_mut() {
            if preference.action == ActionKind::SeekFood {
                preference.value = 1.0;
            }
        }
        let registry = RngRegistry::new([7; 32]);
        let observation = AgentWorldObservation {
            caloric_access: 1.0,
            ..AgentWorldObservation::default()
        };
        let genetics = GeneticsSnapshot::from_profile(&profile);
        let carrying = CarryingState::new();
        let dark_triad = DarkTriadSnapshot::from_profile(&profile);
        let core_systems = CoreSystemsSnapshot::from_profile(&profile);
        let reproduction = ReproductiveSystemSnapshot::from_profile(&profile);
        let neurochemistry = NeurochemistrySnapshot::from_profile(&profile);
        assert_eq!(incentive(ActionKind::SeekFood, &sated, &reproduction), 0.0);
        assert_eq!(incentive(ActionKind::SeekFood, &hungry, &reproduction), 0.7);
        assert_eq!(incentive(ActionKind::Explore, &sated, &reproduction), 1.0);
        let mut been_out = sated.clone();
        been_out.outings = 1.0;
        assert_eq!(
            incentive(ActionKind::Explore, &been_out, &reproduction),
            0.0
        );
        // Desire after an act is the same: what was learned about it waits
        // for its satiety to wear off.
        let mut sated_desire = reproduction.clone();
        sated_desire.satisfaction = 1.0;
        assert_eq!(incentive(ActionKind::Intimacy, &sated, &sated_desire), 0.0);
        sated_desire.satisfaction = 0.25;
        assert_eq!(incentive(ActionKind::Intimacy, &sated, &sated_desire), 0.75);
        // So does having just been turned down.
        sated_desire.put_off = 1.0;
        assert_eq!(incentive(ActionKind::Intimacy, &sated, &sated_desire), 0.0);
        let (mut sated_meals, mut hungry_meals) = (0, 0);
        for tick in 0..200 {
            for (needs, meals) in [(&sated, &mut sated_meals), (&hungry, &mut hungry_meals)] {
                let action = mind.clone().choose_action(
                    needs,
                    &observation,
                    &genetics,
                    &carrying,
                    &dark_triad,
                    &core_systems,
                    &reproduction,
                    &neurochemistry,
                    None,
                    None,
                    1,
                    tick,
                    &registry,
                );
                *meals += usize::from(action.kind == ActionKind::SeekFood);
            }
        }
        assert_eq!(sated_meals, 0, "ate {sated_meals} times on a full stomach");
        assert!(
            hungry_meals > 100,
            "hungry, ate only {hungry_meals} of 200 times"
        );
    }

    #[test]
    fn work_is_chosen_only_with_a_job_and_competes_with_other_wants() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("autonomy_test"),
        );
        let registry = RngRegistry::new([7; 32]);
        let worked = |wage_need: f64, fatigue: f64| {
            let mut needs = NeedsSnapshot::from_profile(&profile);
            needs.fatigue = fatigue;
            (0..500)
                .filter(|tick| {
                    AutonomousMind::default()
                        .choose_action(
                            &needs,
                            &AgentWorldObservation {
                                wage_need,
                                ..AgentWorldObservation::default()
                            },
                            &GeneticsSnapshot::from_profile(&profile),
                            &CarryingState::new(),
                            &DarkTriadSnapshot::from_profile(&profile),
                            &CoreSystemsSnapshot::from_profile(&profile),
                            &ReproductiveSystemSnapshot::from_profile(&profile),
                            &NeurochemistrySnapshot::from_profile(&profile),
                            None,
                            None,
                            1,
                            *tick,
                            &registry,
                        )
                        .kind
                        == ActionKind::Work
                })
                .count()
        };
        assert_eq!(worked(0.0, 0.0), 0, "worked without a job");
        // Half way to tired, someone with savings stops before someone broke.
        let (saved, broke) = (worked(0.05, 0.25), worked(1.0, 0.25));
        assert!(saved > 0 && saved < broke, "{saved} then {broke}");
        assert_eq!(worked(1.0, 0.8), 0, "nobody is made to work tired");
    }

    /// Where there is work to be had, somebody drawn to mining mines more
    /// and somebody drawn to building builds more, at the cost of the other
    /// work and not of the rest of their day.
    #[test]
    fn a_calling_picks_the_work_and_not_how_much_of_it() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("calling_test"),
        );
        let registry = RngRegistry::new([7; 32]);
        let day = |pull: Option<crate::agents::WorkPull>| {
            let mut needs = NeedsSnapshot::from_profile(&profile);
            needs.hunger = 0.0;
            needs.thirst = 0.0;
            needs.fatigue = 0.0;
            let observation = AgentWorldObservation {
                work_pull: pull,
                resource_abundance: 0.8,
                shelter_quality: 1.0,
                social_density: 0.0,
                hazard_index: 1.0,
                ..AgentWorldObservation::default()
            };
            // Three kinds of work they have come to value alike.
            let mut mind = AutonomousMind::default();
            let work = [ActionKind::Gather, ActionKind::Mine, ActionKind::Build];
            for known in &mut mind.preferences {
                if work.contains(&known.action) {
                    known.value = 0.5;
                }
            }
            // Gathering, mining, building.
            let mut count = [0_u32; 3];
            for tick in 0..2_000 {
                let kind = mind
                    .clone()
                    .choose_action(
                        &needs,
                        &observation,
                        &GeneticsSnapshot::from_profile(&profile),
                        &CarryingState::new(),
                        &DarkTriadSnapshot::from_profile(&profile),
                        &CoreSystemsSnapshot::from_profile(&profile),
                        &ReproductiveSystemSnapshot::from_profile(&profile),
                        &NeurochemistrySnapshot::from_profile(&profile),
                        None,
                        None,
                        1,
                        tick,
                        &registry,
                    )
                    .kind;
                for (n, k) in count.iter_mut().zip(&work) {
                    *n += u32::from(*k == kind);
                }
            }
            count
        };
        let pull = |gather, mine, build| {
            Some(crate::agents::WorkPull {
                gather,
                mine,
                build,
            })
        };
        let undecided = day(None);
        let provider = day(pull(0.5, -0.25, -0.25));
        let prospector = day(pull(-0.25, 0.5, -0.25));
        let builder = day(pull(-0.25, -0.25, 0.5));
        assert!(provider[0] > 2 * undecided[0], "{provider:?} {undecided:?}");
        assert!(prospector[1] > undecided[1], "{prospector:?} {undecided:?}");
        assert!(builder[2] > 2 * undecided[2], "{builder:?} {undecided:?}");
        let all = |counts: [u32; 3]| counts.iter().sum::<u32>();
        for who in [provider, prospector, builder] {
            assert_eq!(all(who), all(undecided), "nobody works more for it");
        }
    }

    /// A hungry friend moves people to give, the callous less.
    #[test]
    fn a_friends_hunger_moves_people_to_give() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("giving_test"),
        );
        let gave = |friend_hunger: f64, empathy_deficit: f64| {
            let observation = AgentWorldObservation {
                friend_hunger,
                ..Default::default()
            };
            let mut dark_triad = DarkTriadSnapshot::from_profile(&profile);
            dark_triad.narcissism_empathy_deficit = empathy_deficit;
            let registry = RngRegistry::new([7; 32]);
            (0..500)
                .filter(|tick| {
                    AutonomousMind::default()
                        .choose_action(
                            &NeedsSnapshot::from_profile(&profile),
                            &observation,
                            &GeneticsSnapshot::from_profile(&profile),
                            &CarryingState::new(),
                            &dark_triad,
                            &CoreSystemsSnapshot::from_profile(&profile),
                            &ReproductiveSystemSnapshot::from_profile(&profile),
                            &NeurochemistrySnapshot::from_profile(&profile),
                            None,
                            None,
                            1,
                            *tick,
                            &registry,
                        )
                        .kind
                        == ActionKind::Transfer
                })
                .count()
        };
        let (fed, hungry, cold) = (gave(0.0, 0.2), gave(0.8, 0.2), gave(0.8, 1.0));
        assert!(hungry > 250 && fed < 50, "{fed} then {hungry}");
        assert_eq!(cold, fed, "nothing is felt without empathy");
    }

    /// However well somebody has learned to like it, they go for less company
    /// when they have just had their fill of it.
    #[test]
    fn someone_who_has_just_had_company_wants_less_of_it() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("company_test"),
        );
        let observation = AgentWorldObservation {
            social_density: 1.0,
            ..Default::default()
        };
        let sought = |company: f64| {
            let mut needs = NeedsSnapshot::from_profile(&profile);
            needs.company = company;
            let mut mind = AutonomousMind::default();
            mind.preferences
                .iter_mut()
                .find(|p| p.action == ActionKind::SocialApproach)
                .unwrap()
                .value = 0.5;
            (0..200u64)
                .filter(|tick| {
                    mind.clone()
                        .choose_action(
                            &needs,
                            &observation,
                            &GeneticsSnapshot::from_profile(&profile),
                            &CarryingState::new(),
                            &DarkTriadSnapshot::from_profile(&profile),
                            &CoreSystemsSnapshot::from_profile(&profile),
                            &ReproductiveSystemSnapshot::from_profile(&profile),
                            &NeurochemistrySnapshot::from_profile(&profile),
                            None,
                            None,
                            1,
                            *tick,
                            &RngRegistry::new([7; 32]),
                        )
                        .kind
                        == ActionKind::SocialApproach
                })
                .count()
        };
        assert_eq!(sought(0.0), 200, "alone too long, they seek company");
        assert_eq!(sought(1.0), 0, "with their fill of it, they do not");
    }

    /// Nothing bars violence: someone full of hate, with no remorse and
    /// somebody in reach, attacks as often as anger comes to blows. An ordinary person in a crowd does not.
    #[test]
    fn hate_without_remorse_turns_violent_and_ordinary_feeling_does_not() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("violence_test"),
        );
        let observation = AgentWorldObservation {
            social_density: 1.0,
            ..Default::default()
        };
        let mut needs = NeedsSnapshot::from_profile(&profile);
        needs.company = 1.0;
        let ordinary = DarkTriadSnapshot::from_profile(&profile);
        let mut violent = ordinary.clone();
        (violent.active_malice, violent.vengeance_drive) = (1.0, 1.0);
        violent.offender_in_reach = true;
        let attacks = |dark_triad: &DarkTriadSnapshot| {
            (0..2_000u64)
                .filter(|tick| {
                    AutonomousMind::default()
                        .choose_action(
                            &needs,
                            &observation,
                            &GeneticsSnapshot::from_profile(&profile),
                            &CarryingState::new(),
                            dark_triad,
                            &CoreSystemsSnapshot::from_profile(&profile),
                            &ReproductiveSystemSnapshot::from_profile(&profile),
                            &NeurochemistrySnapshot::from_profile(&profile),
                            None,
                            None,
                            1,
                            *tick,
                            &RngRegistry::new([7; 32]),
                        )
                        .kind
                        == ActionKind::Harm
                })
                .count()
        };
        let share = attacks(&violent) as f64 / 2_000.0;
        assert!((share - COMES_TO_BLOWS).abs() < 0.03, "{share}");
        assert_eq!(attacks(&ordinary), 0);
    }

    /// Settled afresh every minute, one feud came to 6,700 blows in six days.
    #[test]
    fn an_episode_of_anger_comes_to_blows_once_at_most() {
        let rng = RngRegistry::new([7; 32]);
        let blows_in_an_hour = |human: u64, mind: &mut AutonomousMind| {
            (0..60u64)
                .filter(|tick| {
                    mind.calm_down(1.0 / 60.0);
                    mind.strikes_out(human, *tick, &rng)
                })
                .count()
        };
        let blows: Vec<usize> = (0..1_000)
            .map(|human| blows_in_an_hour(human, &mut AutonomousMind::default()))
            .collect();
        assert_eq!(blows.iter().max(), Some(&1));
        let share = blows.iter().sum::<usize>() as f64 / 1_000.0;
        assert!((share - COMES_TO_BLOWS).abs() < 0.03, "{share}");

        // Calm for long enough, and the next time is another episode.
        let mut mind = AutonomousMind::default();
        blows_in_an_hour(1, &mut mind);
        mind.calm_down(1.0);
        assert!(mind.temper.is_some());
        mind.calm_down(1.1);
        assert!(mind.temper.is_none());
    }

    #[test]
    fn anger_comes_to_blows_as_often_as_was_counted() {
        use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let item = library.item(ReferenceDomain::Humans, "anger_comes_to_blows");
        assert_eq!(item.and_then(|i| i.point()), Some(COMES_TO_BLOWS));
    }

    #[test]
    fn each_mind_learns_in_its_own_state() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("autonomy_test"),
        );
        let needs = NeedsSnapshot::from_profile(&profile);
        let registry = RngRegistry::new([7; 32]);
        let mut first = AutonomousMind::default();
        let second = AutonomousMind::default();
        let observation = AgentWorldObservation::default();
        let genetics = GeneticsSnapshot::from_profile(&profile);
        let carrying = CarryingState::new();
        let dark_triad = DarkTriadSnapshot::from_profile(&profile);
        let core_systems = CoreSystemsSnapshot::from_profile(&profile);
        let reproduction = ReproductiveSystemSnapshot::from_profile(&profile);
        let neurochemistry = NeurochemistrySnapshot::from_profile(&profile);
        first.choose_action(
            &needs,
            &observation,
            &genetics,
            &carrying,
            &dark_triad,
            &core_systems,
            &reproduction,
            &neurochemistry,
            None,
            None,
            1,
            1,
            &registry,
        );
        first.learn_from_outcome(&needs, &observation, 2, true);
        let mut improved_needs = needs.clone();
        improved_needs.glucose = 0.9;
        improved_needs.hydration = 0.9;
        improved_needs.fatigue = 0.0;
        first.learn_from_outcome(&improved_needs, &observation, 3, true);
        assert_eq!(first.experiences.len(), 1);
        assert!(second.experiences.is_empty());
    }

    #[test]
    fn willpower_gate_controls_whether_chaotic_urges_boost_explore_score() {
        // Regression test: `CoreSystemsSnapshot` used to be computed live
        // every tick and read by nothing that affects behavior. This proves
        // its `chaotic_urges`/`willpower_available` output now genuinely
        // changes `drive_for`'s score for `Explore`, gated correctly on the
        // willpower gate rather than always applying.
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("willpower_gate_test"),
        );
        let needs = NeedsSnapshot::from_profile(&profile);
        let observation = AgentWorldObservation::default();
        let genetics = GeneticsSnapshot::from_profile(&profile);
        let carrying = CarryingState::new();
        let dark_triad = DarkTriadSnapshot::from_profile(&profile);
        let reproduction = ReproductiveSystemSnapshot::from_profile(&profile);

        let mut core_systems = CoreSystemsSnapshot::from_profile(&profile);
        core_systems.chaotic_urges.exploration = 1.0;

        core_systems.willpower_available = false;
        let score_without_gate = drive_for(
            ActionKind::Explore,
            &needs,
            &observation,
            &genetics,
            &carrying,
            &dark_triad,
            &core_systems,
            &reproduction,
        );

        core_systems.willpower_available = true;
        let score_with_gate = drive_for(
            ActionKind::Explore,
            &needs,
            &observation,
            &genetics,
            &carrying,
            &dark_triad,
            &core_systems,
            &reproduction,
        );

        assert!(
            score_with_gate > score_without_gate,
            "a gated high exploration urge should raise Explore's score: \
             without gate = {score_without_gate}, with gate = {score_with_gate}"
        );
    }

    #[test]
    fn fatigued_brain_state_forces_rest_regardless_of_drive_scores() {
        // Regression test: a genuinely asleep human (real melatonin-driven
        // `BrainState::Fatigued`, see `neurochemistry.rs`) must not keep
        // deliberating between drives — sleep is a discrete gate, not just
        // one more score term.
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("sleep_gate_test"),
        );
        let needs = NeedsSnapshot::from_profile(&profile);
        // Starve hunger sky-high so, absent the sleep gate, SeekFood/Gather
        // would dominate every other action's score.
        let mut needs = needs;
        needs.hunger = 1.0;
        let observation = AgentWorldObservation {
            caloric_access: 1.0,
            ..AgentWorldObservation::default()
        };
        let genetics = GeneticsSnapshot::from_profile(&profile);
        let carrying = CarryingState::new();
        let dark_triad = DarkTriadSnapshot::from_profile(&profile);
        let core_systems = CoreSystemsSnapshot::from_profile(&profile);
        let reproduction = ReproductiveSystemSnapshot::from_profile(&profile);
        let mut neurochemistry = NeurochemistrySnapshot::from_profile(&profile);
        neurochemistry.modulation_effects.current_brain_state = BrainState::Fatigued;
        let registry = RngRegistry::new([1; 32]);

        let choose = |needs: &NeedsSnapshot, asleep: bool, dying| {
            let mut neurochemistry = neurochemistry.clone();
            neurochemistry.asleep = asleep;
            AutonomousMind::default()
                .choose_action(
                    needs,
                    &observation,
                    &genetics,
                    &carrying,
                    &dark_triad,
                    &core_systems,
                    &reproduction,
                    &neurochemistry,
                    None,
                    dying,
                    1,
                    1,
                    &registry,
                )
                .kind
        };
        assert_eq!(choose(&needs, false, None), ActionKind::Rest);

        // However tired, somebody awake and dying of thirst drinks.
        needs.hydration = 0.1;
        needs.thirst = 0.9;
        let dying = Some(crate::humans::dying::Dying {
            cause: crate::humans::dying::Cause::Thirst,
            nearness: 0.85,
        });
        assert_eq!(choose(&needs, false, dying), ActionKind::SeekWater);
        assert_eq!(choose(&needs, true, dying), ActionKind::Rest);
    }

    #[test]
    fn formal_predictive_processing_steers_the_choice() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("policy_prior_test"),
        );
        let needs = NeedsSnapshot::from_profile(&profile);
        let observation = AgentWorldObservation::default();
        let genetics = GeneticsSnapshot::from_profile(&profile);
        let carrying = CarryingState::new();
        let dark_triad = DarkTriadSnapshot::from_profile(&profile);
        let core_systems = CoreSystemsSnapshot::from_profile(&profile);
        let reproduction = ReproductiveSystemSnapshot::from_profile(&profile);
        let neurochemistry = NeurochemistrySnapshot::from_profile(&profile);
        let registry = RngRegistry::new([1; 32]);
        let choose = |policy: Option<&FormalPredictiveProcessingSnapshot>| {
            AutonomousMind::default()
                .choose_action(
                    &needs,
                    &observation,
                    &genetics,
                    &carrying,
                    &dark_triad,
                    &core_systems,
                    &reproduction,
                    &neurochemistry,
                    policy,
                    None,
                    1,
                    1,
                    &registry,
                )
                .kind
        };
        let without = choose(None);

        // A policy that has learned nothing changes nothing.
        let mut policy = FormalPredictiveProcessingSnapshot::from_profile(&profile);
        assert_eq!(choose(Some(&policy)), without);

        // A policy that has learned an action the mind would not have taken
        // relieves its goal deficit, weighted to count, turns the choice.
        let wanted = if without == ActionKind::SeekWater {
            ActionKind::Rest
        } else {
            ActionKind::SeekWater
        };
        let index = |kind| {
            crate::humans::formal_predictive_processing::FormalAction::from_action_kind(kind)
                .map(|a| {
                    policy
                        .action_values
                        .iter()
                        .position(|v| v.action == a)
                        .unwrap()
                })
                .unwrap()
        };
        policy.action_values[index(wanted)].learned_value = 1.0;
        policy.params.decision_weight = 10.0;
        assert_eq!(choose(Some(&policy)), wanted);
    }

    #[test]
    fn code_action_requires_computer_access() {
        let mind = AutonomousMind {
            last_action: AgentAction {
                kind: ActionKind::Code,
                intensity: 1.0,
            },
            ..AutonomousMind::default()
        };

        let no_computer_room = AgentWorldObservation {
            computer_access: 0.0,
            ..AgentWorldObservation::default()
        };
        assert!(!mind.environment_supports_action(&no_computer_room));

        let has_computer_room = AgentWorldObservation {
            computer_access: 1.0,
            ..AgentWorldObservation::default()
        };
        assert!(mind.environment_supports_action(&has_computer_room));
    }

    #[test]
    fn code_drive_is_zero_without_computer_access_regardless_of_achievement_urge() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("code_drive_test"),
        );
        let needs = NeedsSnapshot::from_profile(&profile);
        let genetics = GeneticsSnapshot::from_profile(&profile);
        let carrying = CarryingState::new();
        let dark_triad = DarkTriadSnapshot::from_profile(&profile);
        let reproduction = ReproductiveSystemSnapshot::from_profile(&profile);
        let mut core_systems = CoreSystemsSnapshot::from_profile(&profile);
        core_systems.chaotic_urges.achievement = 1.0;
        core_systems.willpower_available = true;

        let no_computer_room = AgentWorldObservation {
            computer_access: 0.0,
            ..AgentWorldObservation::default()
        };
        let score = drive_for(
            ActionKind::Code,
            &needs,
            &no_computer_room,
            &genetics,
            &carrying,
            &dark_triad,
            &core_systems,
            &reproduction,
        );
        assert_eq!(
            score, 0.0,
            "Code should score zero with no Computer Room present, however high the urge"
        );

        let has_computer_room = AgentWorldObservation {
            computer_access: 1.0,
            ..AgentWorldObservation::default()
        };
        let score_with_access = drive_for(
            ActionKind::Code,
            &needs,
            &has_computer_room,
            &genetics,
            &carrying,
            &dark_triad,
            &core_systems,
            &reproduction,
        );
        assert!(score_with_access > 0.0);
    }

    #[test]
    fn web_search_requires_both_computer_access_and_bridge() {
        let mind = AutonomousMind {
            last_action: AgentAction {
                kind: ActionKind::WebSearch,
                intensity: 1.0,
            },
            ..AutonomousMind::default()
        };

        let neither = AgentWorldObservation {
            computer_access: 0.0,
            computer_bridge_available: 0.0,
            ..AgentWorldObservation::default()
        };
        assert!(!mind.environment_supports_action(&neither));

        let bridge_only = AgentWorldObservation {
            computer_access: 0.0,
            computer_bridge_available: 1.0,
            ..AgentWorldObservation::default()
        };
        assert!(
            !mind.environment_supports_action(&bridge_only),
            "bridge configured but no in-world NetworkAccount/ComputerRoom should not suffice"
        );

        let machine_only = AgentWorldObservation {
            computer_access: 1.0,
            computer_bridge_available: 0.0,
            ..AgentWorldObservation::default()
        };
        assert!(
            !mind.environment_supports_action(&machine_only),
            "in-world machine access without a configured bridge should not suffice"
        );

        let both = AgentWorldObservation {
            computer_access: 1.0,
            computer_bridge_available: 1.0,
            ..AgentWorldObservation::default()
        };
        assert!(mind.environment_supports_action(&both));
    }

    #[test]
    fn send_email_requires_both_computer_access_and_bridge() {
        let mind = AutonomousMind {
            last_action: AgentAction {
                kind: ActionKind::SendEmail,
                intensity: 1.0,
            },
            ..AutonomousMind::default()
        };

        let bridge_only = AgentWorldObservation {
            computer_access: 0.0,
            computer_bridge_available: 1.0,
            ..AgentWorldObservation::default()
        };
        assert!(!mind.environment_supports_action(&bridge_only));

        let both = AgentWorldObservation {
            computer_access: 1.0,
            computer_bridge_available: 1.0,
            ..AgentWorldObservation::default()
        };
        assert!(mind.environment_supports_action(&both));
    }

    #[test]
    fn web_search_drive_is_zero_without_computer_access_even_with_bridge_available() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("web_search_drive_test"),
        );
        let needs = NeedsSnapshot::from_profile(&profile);
        let genetics = GeneticsSnapshot::from_profile(&profile);
        let carrying = CarryingState::new();
        let dark_triad = DarkTriadSnapshot::from_profile(&profile);
        let reproduction = ReproductiveSystemSnapshot::from_profile(&profile);
        let core_systems = CoreSystemsSnapshot::from_profile(&profile);

        let bridge_only = AgentWorldObservation {
            computer_access: 0.0,
            computer_bridge_available: 1.0,
            ..AgentWorldObservation::default()
        };
        let score = drive_for(
            ActionKind::WebSearch,
            &needs,
            &bridge_only,
            &genetics,
            &carrying,
            &dark_triad,
            &core_systems,
            &reproduction,
        );
        assert_eq!(
            score, 0.0,
            "WebSearch should score zero without a real in-world NetworkAccount, even if the bridge is configured"
        );

        let both = AgentWorldObservation {
            computer_access: 1.0,
            computer_bridge_available: 1.0,
            ..AgentWorldObservation::default()
        };
        let score_with_both = drive_for(
            ActionKind::WebSearch,
            &needs,
            &both,
            &genetics,
            &carrying,
            &dark_triad,
            &core_systems,
            &reproduction,
        );
        assert!(score_with_both >= 0.0);
    }

    #[test]
    fn learned_mind_state_round_trips_through_persistence_format() {
        let mut mind = AutonomousMind {
            total_reward: 0.75,
            ..AutonomousMind::default()
        };
        mind.experiences.push_back(AutonomousExperience {
            tick: 9,
            action: ActionKind::Gather,
            reward: 0.75,
            fitness_after: 0.8,
            action_success: true,
            caloric_access: 0.75,
            hydration_access: 0.75,
            shelter_quality: 0.5,
            hazard_index: 0.05,
            resource_abundance: 0.5,
        });
        let encoded = serde_json::to_string(&mind).expect("mind should serialize");
        let restored: AutonomousMind = serde_json::from_str(&encoded).expect("mind should load");
        assert_eq!(restored.total_reward, mind.total_reward);
        assert_eq!(restored.experiences, mind.experiences);
    }

    #[test]
    fn movement_is_deterministic_and_grid_bounded() {
        let mind = AutonomousMind {
            last_action: AgentAction {
                kind: ActionKind::Explore,
                intensity: 1.0,
            },
            ..AutonomousMind::default()
        };
        let registry = RngRegistry::new([3; 32]);
        let grid = crate::topology::GridTopology::planetary(
            &mk_core::grid::GridSpec::new(2, 2),
            mk_core::grid::CANON_PLANET_RADIUS_M,
        );
        let mut first = crate::agents::GridPosition::new(0, 0);
        let mut second = first;
        mind.apply_movement(&mut first, &grid, 42, 7, &registry);
        mind.apply_movement(&mut second, &grid, 42, 7, &registry);
        assert_eq!(first, second);
        assert!(first.row < 2 && first.col < 2);
    }

    #[test]
    fn failed_world_action_is_a_negative_learning_outcome() {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(2),
            HumanSchema::canonical_minimal("failed_action_test"),
        );
        let needs = NeedsSnapshot::from_profile(&profile);
        let observation = AgentWorldObservation::default();
        let mut mind = AutonomousMind::default();
        mind.learn_from_outcome(&needs, &observation, 1, true);
        mind.learn_from_outcome(&needs, &observation, 2, false);
        assert_eq!(mind.experiences.len(), 1);
        assert!(mind.experiences[0].reward < 0.0);
        assert!(!mind.experiences[0].action_success);
    }

    /// Months of ordinary days: a body that drains a little every minute and
    /// is fed three times a day. What each action is worth settles; it does
    /// not add up for ever, or in the end everything ever tried is worth less
    /// than the one thing nobody has tried, which on the island was hurting
    /// somebody.
    #[test]
    fn what_an_action_is_worth_settles_however_long_a_life_is() {
        let observation = AgentWorldObservation::default();
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(4),
            HumanSchema::canonical_minimal("months_test"),
        );
        let mut needs = NeedsSnapshot::from_profile(&profile);
        needs.glucose = 0.9;
        let mut mind = AutonomousMind::default();
        let mut after_a_week = 0.0;
        for minute in 0..(150 * 24 * 60_u64) {
            let meal = minute % 480 == 479;
            mind.last_action.kind = if meal {
                ActionKind::SeekFood
            } else {
                ActionKind::Rest
            };
            needs.glucose = if meal { 0.9 } else { needs.glucose - 0.0005 };
            mind.learn_from_outcome(&needs, &observation, minute, true);
            if minute == 7 * 24 * 60 {
                after_a_week = mind.preference(ActionKind::Rest);
            }
        }
        let rest = mind.preference(ActionKind::Rest);
        assert!(
            (rest - after_a_week).abs() < 0.02 && rest.abs() < 0.05,
            "resting was worth {after_a_week} after a week and {rest} after months"
        );
        assert!(mind.preference(ActionKind::SeekFood) > rest, "meals please");
    }

    #[test]
    fn a_steady_drain_teaches_no_action_to_be_worse_than_another() {
        // Between meals a body loses a little fitness every step whatever it
        // does. Learning from that raw loss taught every action it touched
        // to be bad, leaving untried ones on top; the surprise in it is
        // nothing once the drain is expected.
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(3),
            HumanSchema::canonical_minimal("drain_test"),
        );
        let mut needs = NeedsSnapshot::from_profile(&profile);
        let observation = AgentWorldObservation::default();
        let mut mind = AutonomousMind::default();
        let tried = [ActionKind::Rest, ActionKind::Explore, ActionKind::Gather];
        // Glucose from full to a quarter over 3,000 steps: learning from the
        // raw loss would put each action about 0.02 below zero.
        for tick in 0..3_000u64 {
            mind.last_action.kind = tried[tick as usize % tried.len()];
            needs.glucose = 1.0 - 2.5e-4 * tick as f64;
            mind.learn_from_outcome(&needs, &observation, tick, true);
        }
        for action in tried {
            let value = mind.preference(action);
            assert!(
                value.abs() < 0.01,
                "{action:?} learned {value} from a drain"
            );
        }
        assert!(
            mind.expected_reward < 0.0,
            "the drain is what this mind expects"
        );
    }

    #[test]
    fn resource_seeking_without_access_is_not_successful() {
        let mind = AutonomousMind {
            last_action: AgentAction {
                kind: ActionKind::SeekFood,
                intensity: 1.0,
            },
            ..AutonomousMind::default()
        };
        assert!(!mind.environment_supports_action(&AgentWorldObservation {
            caloric_access: 0.0,
            ..AgentWorldObservation::default()
        }));
    }
}
