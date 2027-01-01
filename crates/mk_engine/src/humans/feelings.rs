//! What happens to people stirs their feelings, and they remember who did it
//! (D78).
//!
//! Each thing that can happen stirs a mix of feelings, listed here by name.
//! Which feelings they are follows from what the event means to the person: a
//! blow frightens, angers and humiliates; wages that do not come disappoint
//! and anger. The sizes are choices, not measurements, and so is how far
//! temperament scales them. How long each feeling lasts is measured
//! ([`Feeling::lasts_h`]).
//!
//! A wrong is held against whoever did it. How a grudge fades is measured:
//! forgiveness grows with the logarithm of time, by two log-odds units in the
//! first three months, and more where the relationship is worth keeping
//! (McCullough et al. 2010, *Emotion* 10:358, `forgiveness_over_time` in the
//! humans pack).

use serde::{Deserialize, Serialize};

use super::bonds::Closeness;
use super::comprehensive_emotion::Within;
use super::emotion::{hours, Feeling, Provocation};
use super::HumanBeing;

/// Feelings something stirs, and how much (0-1) when it matters fully.
pub type Stirs = &'static [(Feeling, f64)];

/// Someone hit them.
pub const ATTACKED: Stirs = &[
    (Feeling::Fear, 0.6),
    (Feeling::Anger, 0.6),
    (Feeling::Surprise, 0.5),
    (Feeling::Humiliation, 0.4),
    (Feeling::Hate, 0.4),
    (Feeling::Resentment, 0.4),
    (Feeling::Sadness, 0.3),
    (Feeling::Disgust, 0.2),
];
/// Their work hurt them.
pub const HAD_AN_ACCIDENT: Stirs = &[
    (Feeling::Fear, 0.5),
    (Feeling::Surprise, 0.6),
    (Feeling::Disappointment, 0.4),
    (Feeling::Sadness, 0.2),
];
/// The ground they are on is on fire.
pub const A_FIRE_NEAR: Stirs = &[(Feeling::Fear, 0.6), (Feeling::Surprise, 0.5)];
/// They have fallen ill.
pub const FELL_ILL: Stirs = &[(Feeling::Fear, 0.2), (Feeling::Sadness, 0.2)];
/// They hit someone. Those without remorse feel little of the first two.
pub const HURT_SOMEONE: Stirs = &[
    (Feeling::Guilt, 0.5),
    (Feeling::Shame, 0.4),
    (Feeling::Triumph, 0.2),
    (Feeling::Fear, 0.2),
];
/// They saw someone hit.
pub const SAW_VIOLENCE: Stirs = &[
    (Feeling::Fear, 0.4),
    (Feeling::Pity, 0.4),
    (Feeling::Surprise, 0.4),
    (Feeling::Anger, 0.3),
    (Feeling::Disgust, 0.3),
];
/// Somebody stepped in when they were hit.
pub const STOOD_UP_FOR: Stirs = &[
    (Feeling::Gratitude, 0.5),
    (Feeling::Relief, 0.4),
    (Feeling::Admiration, 0.3),
];
/// They stepped in when somebody else was hit.
pub const STEPPED_IN: Stirs = &[
    (Feeling::Pride, 0.3),
    (Feeling::Pity, 0.2),
    (Feeling::Fear, 0.2),
];
/// They were paid in full.
pub const PAID: Stirs = &[
    (Feeling::Joy, 0.2),
    (Feeling::Relief, 0.3),
    (Feeling::Pride, 0.2),
    (Feeling::Contentment, 0.1),
    (Feeling::Hope, 0.1),
];
/// They have a fortnight off, on pay.
pub const HOLIDAY: Stirs = &[
    (Feeling::Joy, 0.3),
    (Feeling::Relief, 0.2),
    (Feeling::Contentment, 0.2),
];
/// Their pay came short.
pub const LEFT_UNPAID: Stirs = &[
    (Feeling::Sadness, 0.2),
    (Feeling::Anger, 0.4),
    (Feeling::Disappointment, 0.4),
    (Feeling::Resentment, 0.2),
    (Feeling::Fear, 0.1),
];
/// Nobody has cleaned their house for a week.
pub const A_DIRTY_HOUSE: Stirs = &[(Feeling::Disgust, 0.2), (Feeling::Shame, 0.1)];
/// Their power was cut off for not paying.
pub const POWER_CUT: Stirs = &[
    (Feeling::Sadness, 0.15),
    (Feeling::Anger, 0.3),
    (Feeling::Humiliation, 0.3),
    (Feeling::Shame, 0.2),
    (Feeling::Fear, 0.2),
];
/// Their power came back.
pub const POWER_RESTORED: Stirs = &[(Feeling::Joy, 0.1), (Feeling::Relief, 0.4)];
/// They have a home again after being put out of one.
pub const HOME_AGAIN: Stirs = &[
    (Feeling::Joy, 0.4),
    (Feeling::Relief, 0.5),
    (Feeling::Pride, 0.3),
];
/// They were put out of their home.
pub const EVICTED: Stirs = &[
    (Feeling::Sadness, 0.5),
    (Feeling::Despair, 0.5),
    (Feeling::Humiliation, 0.5),
    (Feeling::Anger, 0.5),
    (Feeling::Shame, 0.4),
    (Feeling::Fear, 0.4),
    (Feeling::Hate, 0.2),
    (Feeling::Resentment, 0.4),
];
/// Someone they were close to died.
pub const BEREAVED: Stirs = &[
    (Feeling::Sadness, 1.0),
    (Feeling::Despair, 0.5),
    (Feeling::Love, 0.3),
    (Feeling::Nostalgia, 0.5),
    (Feeling::Anger, 0.2),
];
/// Their child was born.
pub const A_CHILD_IS_BORN: Stirs = &[
    (Feeling::Joy, 0.6),
    (Feeling::Love, 0.6),
    (Feeling::Awe, 0.5),
    (Feeling::Pride, 0.5),
    (Feeling::Hope, 0.4),
    (Feeling::Relief, 0.3),
    (Feeling::Gratitude, 0.3),
];
/// They came upon food.
pub const FOUND_FOOD: Stirs = &[(Feeling::Joy, 0.1), (Feeling::Relief, 0.1)];
/// The food they walked to was gone.
pub const FOOD_WAS_GONE: Stirs = &[(Feeling::Sadness, 0.1), (Feeling::Disappointment, 0.2)];
/// Someone gave them something.
pub const GIVEN_SOMETHING: Stirs = &[
    (Feeling::Joy, 0.1),
    (Feeling::Gratitude, 0.4),
    (Feeling::Admiration, 0.2),
];
/// A friend took them in when they had nowhere to live.
pub const TAKEN_IN: Stirs = &[
    (Feeling::Relief, 0.5),
    (Feeling::Gratitude, 0.5),
    (Feeling::Shame, 0.1),
];
/// They have a home of their own, or one with their partner.
pub const SET_UP_HOME: Stirs = &[
    (Feeling::Joy, 0.4),
    (Feeling::Hope, 0.4),
    (Feeling::Pride, 0.2),
];
/// They gave someone something.
pub const GAVE_SOMETHING: Stirs = &[
    (Feeling::Joy, 0.05),
    (Feeling::Pride, 0.2),
    (Feeling::Contentment, 0.1),
];
/// They made love.
pub const MADE_LOVE: Stirs = &[
    (Feeling::Joy, 0.1),
    (Feeling::Love, 0.5),
    (Feeling::Contentment, 0.1),
];
/// Someone they wanted did not want them.
pub const TURNED_DOWN: Stirs = &[
    (Feeling::Embarrassment, 0.2),
    (Feeling::Disappointment, 0.1),
];
/// Their partner took up with somebody else.
pub const PARTNER_TOOK_ANOTHER: Stirs = &[
    (Feeling::Jealousy, 0.7),
    (Feeling::Sadness, 0.5),
    (Feeling::Anger, 0.5),
    (Feeling::Humiliation, 0.4),
    (Feeling::Resentment, 0.4),
    (Feeling::Hate, 0.2),
];
/// An hour's talk with a close friend, for somebody who has had no company.
const HOUR_OF_GOOD_COMPANY: Stirs = &[
    (Feeling::Joy, 0.05),
    (Feeling::Love, 0.2),
    (Feeling::Gratitude, 0.1),
    (Feeling::Curiosity, 0.1),
    (Feeling::Admiration, 0.1),
    (Feeling::Nostalgia, 0.1),
];
/// An hour's talk with a close friend or partner, besides: unlike company in
/// general, this does not pall.
const HOUR_WITH_A_LOVED_ONE: Stirs = &[(Feeling::Love, 0.6)];
/// An hour's talk with somebody they hold everything against.
const HOUR_OF_BAD_COMPANY: Stirs = &[
    (Feeling::Anger, 0.6),
    (Feeling::Contempt, 0.8),
    (Feeling::Resentment, 0.1),
];

/// How badly someone is wronged (0-1) by what was done to them: held against
/// whoever did it. Choices, in the order of what is lost.
pub const WRONG_OF_UNPAID_WORK: f64 = 0.3;
pub const WRONG_OF_EVICTION: f64 = 0.5;
/// Writing up what a household owes, for the one who puts them out.
pub const WRONG_OF_REPORTING_ARREARS: f64 = 0.2;
pub(super) const WRONG_OF_BETRAYAL: f64 = 0.6;
pub(super) const WRONG_OF_HURTING_A_FRIEND: f64 = 0.4;
pub(super) const WRONG_OF_KILLING_THEIR_OWN: f64 = 0.9;

/// Log-odds of forgiveness gained by three months after a wrong, in the
/// typical case, and that time in days.
pub const FORGIVENESS_LOG_ODDS: f64 = 2.0;
pub const FORGIVENESS_DAYS: f64 = 91.0;
/// Log-odds of forgiveness a gift is worth, or having got even. Choices.
pub(super) const A_GIFT_MAKES_UP: f64 = 0.5;
pub(super) const GETTING_EVEN: f64 = 1.0;
/// A grudge weaker than this is forgotten.
const FORGOTTEN: f64 = 0.01;
/// Blows less than this far apart are one fight (hours). A choice.
const A_FIGHT_LASTS_HOURS: f64 = 1.0;
/// People keep away from those they hold this much against. A choice.
pub(crate) const KEEPS_AWAY: f64 = 0.3;

/// Share of married people who have sex with somebody else in a year
/// (Whisman, Gordon & Chatav 2007).
pub const STRAY_IN_A_YEAR: f64 = 0.023;

/// What somebody holds against one other person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Grudge {
    /// How bad it was when it was last fresh (0-1).
    wrong: f64,
    /// Hours since then.
    hours: f64,
    /// Log-odds of forgiveness earned since, beyond what time brings.
    #[serde(default)]
    made_up: f64,
    /// Hours since they last hit them, if they ever have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    struck: Option<f64>,
}

impl Grudge {
    /// How strongly it is still felt (0-1) towards somebody this close.
    pub fn strength(&self, closeness: Closeness) -> f64 {
        // Forgiveness goes with how much the relationship is worth. That it
        // does is measured; how much is a choice, with a friend as typical.
        let worth = match closeness {
            Closeness::Acquaintance => 0.5,
            Closeness::CasualFriend => 0.75,
            Closeness::Friend => 1.0,
            Closeness::CloseFriend => 1.25,
        };
        let time = (1.0 + self.hours / 24.0).ln() / (1.0 + FORGIVENESS_DAYS).ln();
        let log_odds = (self.wrong / (1.0 - self.wrong)).ln()
            - FORGIVENESS_LOG_ODDS * worth * time
            - self.made_up;
        1.0 / (1.0 + (-log_odds).exp())
    }
}

impl HumanBeing {
    /// Something that matters this much (0-1) has happened to them. The more
    /// intense their temperament the more they feel it, and those without
    /// remorse or feeling for others feel less guilt, shame and pity.
    pub fn moved_by(&mut self, stirs: Stirs, matters: f64) {
        let intensity = f64::from(self.profile.temperament_matrix.emotional_intensity);
        let temperament = 0.75 + 0.5 * intensity.clamp(0.0, 1.0);
        for &(feeling, share) in stirs {
            let conscience = match feeling {
                Feeling::Guilt | Feeling::Shame => {
                    1.0 - self.dark_triad.psychopathy_lack_of_remorse
                }
                Feeling::Pity => 1.0 - self.dark_triad.psychopathy_callousness,
                _ => 1.0,
            };
            self.emotion
                .feel(feeling, share * matters * temperament * conscience);
        }
    }

    /// How much they hold against `id` (0-1).
    pub fn grudge_against(&self, id: &str) -> f64 {
        self.grudges
            .get(id)
            .map_or(0.0, |grudge| grudge.strength(self.closeness_to(id)))
    }

    /// `id` did them a wrong this bad (0-1), on top of what they already hold
    /// against them.
    pub fn wronged_by(&mut self, id: &str, wrong: f64) {
        if id == self.agent_id() {
            return;
        }
        let held = self.grudge_against(id);
        let wrong = 1.0 - (1.0 - held) * (1.0 - wrong.clamp(0.0, 1.0));
        let struck = self.grudges.get(id).and_then(|grudge| grudge.struck);
        self.grudges.insert(
            id.to_string(),
            Grudge {
                wrong: wrong.clamp(FORGOTTEN, 0.95),
                hours: 0.0,
                made_up: 0.0,
                struck,
            },
        );
    }

    /// `id` has hit them. Returns whether that is one more blow of the same
    /// fight.
    pub(super) fn struck_by(&mut self, id: &str, wrong: f64) -> bool {
        self.wronged_by(id, wrong);
        self.grudges.get_mut(id).is_some_and(|grudge| {
            let before = grudge.struck.replace(0.0);
            before.is_some_and(|hours| hours < A_FIGHT_LASTS_HOURS)
        })
    }

    /// Something has gone this far (log-odds) to settle what they hold
    /// against `id`.
    pub(super) fn settles_with(&mut self, id: &str, log_odds: f64) {
        if let Some(grudge) = self.grudges.get_mut(id) {
            grudge.made_up += log_odds;
        }
    }

    /// Time passes, and what they hold against people fades. What is left too
    /// weak to notice is forgotten.
    pub(super) fn forgive_with_time(&mut self, dt_years: f64) {
        let hours = hours(dt_years);
        let time_together = &self.time_together;
        self.grudges.retain(|id, grudge| {
            grudge.hours += hours;
            grudge.struck = grudge.struck.map(|since| since + hours);
            let closeness = Closeness::after(time_together.get(id).copied().unwrap_or(0.0));
            grudge.strength(closeness) >= FORGOTTEN
        });
    }

    /// How close they treat `id` as: as an acquaintance at most while they
    /// hold much against them.
    pub fn regard_for(&self, id: &str) -> Closeness {
        if self.grudge_against(id) >= KEEPS_AWAY {
            Closeness::Acquaintance
        } else {
            self.closeness_to(id)
        }
    }

    /// Whether they would take up with somebody other than their partner:
    /// they have none, or hold too much against them, or are one of the few
    /// who stray this year of their life.
    pub(super) fn free_for_another(&self) -> bool {
        let Some(partner) = &self.pair_bond else {
            return true;
        };
        if self.grudge_against(partner) >= KEEPS_AWAY {
            return true;
        }
        let year = self.development.age_years as u32;
        let digest = blake3::hash(format!("human-strays:{}:{year}", self.agent_id()).as_bytes());
        let first = digest.as_bytes()[..4].try_into().expect("4 bytes");
        f64::from(u32::from_le_bytes(first)) / (f64::from(u32::MAX) + 1.0) < STRAY_IN_A_YEAR
    }

    /// Whether they would have `other` at all: nobody they hold much against,
    /// and nobody but their partner unless they are free for another. How
    /// much they feel like it is asked elsewhere.
    pub(super) fn would_have(&self, other: &str) -> bool {
        self.grudge_against(other) < KEEPS_AWAY
            && (self.pair_bond.as_deref() == Some(other) || self.free_for_another())
    }

    /// How close the closest person in their life is (0-1): a partner, or the
    /// friend they have spent most time with.
    fn closest_bond(&self) -> f64 {
        if self.pair_bond.is_some() {
            return 1.0;
        }
        let most = self.time_together.values().copied().fold(0.0, f64::max);
        (most / super::bonds::CLOSE_FRIEND_H).min(1.0)
    }

    /// The worst they hold against anybody they were close to.
    fn betrayal(&self) -> f64 {
        self.grudges
            .keys()
            .filter(|id| {
                self.closeness_to(id) > Closeness::Acquaintance
                    || self.pair_bond.as_ref() == Some(id)
            })
            .map(|id| self.grudge_against(id))
            .fold(0.0, f64::max)
    }

    /// Their named emotions follow what goes on in them.
    pub(super) fn feel_deeply(&mut self, dt_years: f64) {
        let mut felt = std::mem::take(&mut self.comprehensive_emotion);
        felt.step(
            &Within {
                e: &self.emotion.current,
                needs: &self.needs,
                dark: &self.dark_triad,
                social: &self.social_cognition,
                attention: &self.attention,
                creativity: &self.creativity,
                minds: &self.consciousness,
                sex: &self.reproduction,
                transmitters: &self.neurochemistry.neurotransmitters,
                hormones: &self.neurochemistry.hormones,
                grown: self.development.age_years >= super::autonomy::ADULT_CONSENT_AGE_YEARS,
                pain: self.sensory.overall_pain_level.clamp(0.0, 1.0),
                dying: self.dying().map_or(0.0, |d| d.nearness),
                mourning: self.emotion.mourning,
                social_trust: self.social_systems.social_trust,
                assertiveness: f64::from(self.profile.temperament_matrix.assertiveness),
                company: self.needs.company,
                bond: self.closest_bond(),
                grudge: self.emotion.provocation.held,
                betrayal: self.betrayal(),
            },
            dt_years,
        );
        self.comprehensive_emotion = felt;
    }

    /// Notice who is about: `in_sight` says whether someone is near enough to
    /// see, and `may_be_hit` whether they could be struck.
    pub(super) fn notice_who_is_about(&mut self, in_sight: impl Fn(&str) -> bool) {
        let mut provocation = Provocation::default();
        let mut offender_in_reach = false;
        for id in self.grudges.keys() {
            let held = self.grudge_against(id);
            provocation.held = provocation.held.max(held);
            if in_sight(id) {
                provocation.in_sight = provocation.in_sight.max(held);
                offender_in_reach = true;
            }
        }
        provocation.loved_one = self
            .time_together
            .iter()
            .filter(|(id, _)| in_sight(id))
            .map(|(id, hours)| {
                let bond = (hours / super::bonds::CLOSE_FRIEND_H).min(1.0);
                let bond = if self.pair_bond.as_ref() == Some(id) {
                    1.0
                } else {
                    bond
                };
                bond * (1.0 - self.grudge_against(id))
            })
            .fold(0.0, f64::max);
        self.reproduction.nobody_wanted_about = self
            .pair_bond
            .as_deref()
            .is_some_and(|partner| !in_sight(partner))
            && !self.free_for_another();
        self.emotion.provocation = provocation;
        self.dark_triad.offender_in_reach = offender_in_reach;
    }

    /// They have talked for `hours` with somebody they are this close to and
    /// hold this much against. Company pleases less the more of it they have
    /// had ([`super::needs::NeedsSnapshot::company`]).
    pub(super) fn talks_with(&mut self, closeness: Closeness, grudge: f64, hours: f64) {
        let warmth = match closeness {
            Closeness::Acquaintance => 0.25,
            Closeness::CasualFriend => 0.5,
            Closeness::Friend => 0.75,
            Closeness::CloseFriend => 1.0,
        };
        let wanted = 1.0 - self.needs.company.clamp(0.0, 1.0);
        self.moved_by(
            HOUR_OF_GOOD_COMPANY,
            warmth * wanted * (1.0 - grudge) * hours,
        );
        if closeness == Closeness::CloseFriend {
            self.moved_by(HOUR_WITH_A_LOVED_ONE, (1.0 - grudge) * hours);
        }
        if grudge > 0.0 {
            self.moved_by(HOUR_OF_BAD_COMPANY, grudge * hours);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk_core::human::BiologicalSex;

    const DAY: f64 = 1.0 / 365.25;

    fn someone(id: &str) -> HumanBeing {
        HumanBeing::new(id.to_string(), BiologicalSex::Female)
    }

    #[test]
    fn a_grudge_is_against_one_person_and_fades_as_measured() {
        let mut human = someone("wronged");
        human.wronged_by("them", 0.5);
        assert!((human.grudge_against("them") - 0.5).abs() < 1e-9);
        assert_eq!(human.grudge_against("somebody else"), 0.0);
        // A friend is the typical case.
        let grudge = human.grudges["them"].clone();
        let log_odds = |g: &Grudge| {
            let s = g.strength(Closeness::Friend);
            (s / (1.0 - s)).ln()
        };
        let later = Grudge {
            hours: FORGIVENESS_DAYS * 24.0,
            ..grudge.clone()
        };
        assert!((log_odds(&grudge) - log_odds(&later) - FORGIVENESS_LOG_ODDS).abs() < 1e-9);
        // The first week does more than any later one.
        let after = |days: f64| {
            log_odds(&Grudge {
                hours: days * 24.0,
                ..grudge.clone()
            })
        };
        assert!(after(0.0) - after(7.0) > 3.0 * (after(30.0) - after(37.0)));
        // A close friend is forgiven sooner than a stranger.
        assert!(later.strength(Closeness::CloseFriend) < later.strength(Closeness::Acquaintance));
    }

    #[test]
    fn wrongs_add_up_gifts_make_up_for_them_and_time_ends_them() {
        let mut human = someone("wronged");
        human.wronged_by("them", 0.3);
        human.wronged_by("them", 0.3);
        assert!((human.grudge_against("them") - 0.51).abs() < 1e-9);
        human.settles_with("them", A_GIFT_MAKES_UP);
        assert!(human.grudge_against("them") < 0.4);
        human.wronged_by("wronged", 0.9);
        assert!(!human.grudges.contains_key("wronged"), "never themselves");
        for _ in 0..100 {
            human.forgive_with_time(1.0);
        }
        assert!(human.grudge_against("them") < 0.1);
        human.settles_with("them", 10.0);
        human.forgive_with_time(DAY);
        assert!(human.grudges.is_empty(), "forgotten");
    }

    #[test]
    fn those_without_remorse_feel_less_guilt_but_no_less_anger() {
        let feels = |lack_of_remorse: f64, stirs: Stirs, feeling: Feeling| {
            let mut human = someone("one");
            human.dark_triad.psychopathy_lack_of_remorse = lack_of_remorse;
            human.moved_by(stirs, 1.0);
            human.emotion.stirred(feeling)
        };
        assert!(
            feels(0.1, HURT_SOMEONE, Feeling::Guilt)
                > 3.0 * feels(0.9, HURT_SOMEONE, Feeling::Guilt)
        );
        assert_eq!(
            feels(0.1, ATTACKED, Feeling::Anger),
            feels(0.9, ATTACKED, Feeling::Anger)
        );
    }

    #[test]
    fn whoever_wronged_them_angers_them_on_sight_and_loses_their_friendship() {
        let mut human = someone("wronged");
        human.time_together.insert("them".into(), 500.0);
        assert_eq!(human.regard_for("them"), Closeness::CloseFriend);
        human.wronged_by("them", 0.6);
        assert_eq!(human.regard_for("them"), Closeness::Acquaintance);
        human.notice_who_is_about(|_| false);
        assert_eq!(human.emotion.provocation.in_sight, 0.0);
        assert!(human.emotion.provocation.held > 0.5);
        assert!(!human.dark_triad.offender_in_reach);
        human.notice_who_is_about(|_| true);
        assert!(human.emotion.provocation.in_sight > 0.5);
        assert!(human.dark_triad.offender_in_reach);
    }
}
