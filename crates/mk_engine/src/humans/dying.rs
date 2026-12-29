//! What it is like to be in a body that is failing (owner, 2026-12-24).
//!
//! One sense, read afresh from the real body and never stored: which of the
//! things that kill a person here is nearest to killing this one, and how
//! near. Everything that ought to know reads it: pain (`sensory`), fear
//! (`emotion`), what they choose to do (`autonomy`), what they think and say
//! (`thought`, `dialogue`), and how fast they can walk and gather
//! (`regional::life`).
//!
//! It is zero in ordinary life. Being hungry before dinner, thirsty after
//! work or feverish is not dying, and hunger, thirst and tiredness already
//! have drives of their own.

use super::body::{BodySnapshot, LETHAL_HYPERTHERMIA_C, LETHAL_HYPOTHERMIA_C};
use super::needs::NeedsSnapshot;
use crate::agents::ActionKind;

/// Share of the way from well to dead at which a person feels in danger.
/// A choice, not a measurement.
pub const FELT_FROM: f64 = 1.0 / 3.0;
/// Core temperature below which a person is hypothermic, by definition (°C).
const HYPOTHERMIA_C: f64 = 35.0;
/// Core temperature above which overheating is heat stroke (°C).
const HEAT_STROKE_C: f64 = 40.0;
/// Share of their strength gone at the point of death. A choice, not a
/// measurement: starved, parched and frozen people all weaken long before
/// they die, and no one figure covers them.
const STRENGTH_LOST_AT_DEATH: f64 = 0.5;

/// What is killing them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Starvation,
    Thirst,
    Cold,
    Heat,
    Wounds,
    Infection,
}

/// A body on its way to dying.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dying {
    pub cause: Cause,
    /// 0 where it is first felt, 1 at death.
    pub nearness: f64,
}

/// What `body` and `needs` feel like from inside, or `None` in a body that
/// is not in danger.
pub fn sense(body: &BodySnapshot, needs: &NeedsSnapshot) -> Option<Dying> {
    let felt = |spent: f64| (spent - FELT_FROM) / (1.0 - FELT_FROM);
    [
        (Cause::Thirst, felt(1.0 - needs.hydration)),
        (Cause::Starvation, felt(1.0 - needs.energy_reserve)),
        (Cause::Wounds, felt(body.injury)),
        (Cause::Infection, felt(body.infection)),
        (
            Cause::Cold,
            (HYPOTHERMIA_C - body.body_temperature_c) / (HYPOTHERMIA_C - LETHAL_HYPOTHERMIA_C),
        ),
        (
            Cause::Heat,
            (body.body_temperature_c - HEAT_STROKE_C) / (LETHAL_HYPERTHERMIA_C - HEAT_STROKE_C),
        ),
    ]
    .into_iter()
    .filter(|(_, nearness)| *nearness > 0.0)
    // The first of equals, so the order above breaks ties.
    .reduce(|worst, next| if next.1 > worst.1 { next } else { worst })
    .map(|(cause, nearness)| Dying {
        cause,
        nearness: nearness.min(1.0),
    })
}

/// How near death `body` feels, 0 when it is not in danger.
pub fn nearness(body: &BodySnapshot, needs: &NeedsSnapshot) -> f64 {
    sense(body, needs).map_or(0.0, |d| d.nearness)
}

/// Share of their usual strength a person has left.
pub fn strength(body: &BodySnapshot, needs: &NeedsSnapshot) -> f64 {
    1.0 - STRENGTH_LOST_AT_DEATH * nearness(body, needs)
}

impl Dying {
    /// What might save them.
    pub fn remedy(self) -> ActionKind {
        match self.cause {
            Cause::Starvation => ActionKind::SeekFood,
            Cause::Thirst => ActionKind::SeekWater,
            Cause::Cold | Cause::Heat => ActionKind::SeekShelter,
            Cause::Wounds | Cause::Infection => ActionKind::Rest,
        }
    }

    /// How much a want counts beside staying alive: whatever might save them
    /// gains as death nears, and everything else fades.
    ///
    /// A wound mends with rest, but only as fast as the body is fed and
    /// watered (`BodySnapshot::step`), so the hurt, and the ill, want food and drink too,
    /// by how much they lack.
    pub fn weigh(self, action: ActionKind, score: f64, needs: &NeedsSnapshot) -> f64 {
        let helps = match (self.cause, action) {
            _ if action == self.remedy() => 1.0,
            (Cause::Wounds | Cause::Infection, ActionKind::SeekFood) => 1.0 - needs.glucose,
            (Cause::Wounds | Cause::Infection, ActionKind::SeekWater) => 1.0 - needs.hydration,
            _ => return score * (1.0 - self.nearness),
        };
        score + self.nearness * helps.clamp(0.0, 1.0)
    }

    /// How it feels, in their own words.
    pub fn felt(self) -> &'static str {
        let close = self.nearness >= 0.5;
        match (self.cause, close) {
            (Cause::Starvation, false) => "I'm wasting away, I can feel my own bones",
            (Cause::Starvation, true) => "I'm starving to death and my body has nothing left",
            (Cause::Thirst, false) => "my head is pounding and my mouth is like dust",
            (Cause::Thirst, true) => "I'm dying of thirst and I can barely stand",
            (Cause::Cold, false) => "I can't stop shivering and my hands won't work",
            (Cause::Cold, true) => "I'm freezing to death and I've stopped feeling it",
            (Cause::Heat, false) => "I'm burning up and I can't think straight",
            (Cause::Heat, true) => "the heat is killing me",
            (Cause::Wounds, false) => "I'm badly hurt and it isn't stopping",
            (Cause::Wounds, true) => "I'm dying of these wounds",
            (Cause::Infection, false) => "I'm hot and shivery and my skin is on fire",
            (Cause::Infection, true) => "this infection is killing me",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk_core::human::{HumanId, HumanProfile, HumanSchema};

    fn well() -> (BodySnapshot, NeedsSnapshot) {
        let profile = HumanProfile::from_canonical_schema(
            HumanId::new(1),
            HumanSchema::canonical_minimal("dying"),
        );
        (
            BodySnapshot::from_profile(&profile),
            NeedsSnapshot::from_profile(&profile),
        )
    }

    #[test]
    fn ordinary_wants_and_a_fever_are_not_dying() {
        let (mut body, mut needs) = well();
        assert_eq!(sense(&body, &needs), None);
        needs.glucose = 0.15;
        needs.hunger = 0.85;
        needs.hydration = 0.7;
        needs.fatigue = 1.0;
        needs.energy_reserve = 0.9;
        body.body_temperature_c = 39.5;
        body.injury = 0.2;
        assert_eq!(sense(&body, &needs), None);
        assert_eq!(strength(&body, &needs), 1.0);
    }

    #[test]
    fn each_way_of_dying_is_felt_more_the_nearer_it_is_and_is_total_at_death() {
        type Set = fn(&mut BodySnapshot, &mut NeedsSnapshot, f64);
        let ways: [(Cause, ActionKind, Set); 6] = [
            (Cause::Starvation, ActionKind::SeekFood, |_, n, x| {
                n.energy_reserve = 1.0 - x
            }),
            (Cause::Thirst, ActionKind::SeekWater, |_, n, x| {
                n.hydration = 1.0 - x
            }),
            (Cause::Cold, ActionKind::SeekShelter, |b, _, x| {
                b.body_temperature_c = 37.0 + x * (LETHAL_HYPOTHERMIA_C - 37.0)
            }),
            (Cause::Heat, ActionKind::SeekShelter, |b, _, x| {
                b.body_temperature_c = 37.0 + x * (LETHAL_HYPERTHERMIA_C - 37.0)
            }),
            (Cause::Wounds, ActionKind::Rest, |b, _, x| b.injury = x),
            (Cause::Infection, ActionKind::Rest, |b, _, x| {
                b.infection = x
            }),
        ];
        for (cause, remedy, set) in ways {
            let mut last = 0.0;
            for spent in [0.7, 0.85, 1.0] {
                let (mut body, mut needs) = well();
                set(&mut body, &mut needs, spent);
                let dying = sense(&body, &needs).expect("felt");
                assert_eq!((dying.cause, dying.remedy()), (cause, remedy));
                assert!(dying.nearness > last, "{cause:?} at {spent}");
                assert!(strength(&body, &needs) < 1.0);
                last = dying.nearness;
            }
            assert!((last - 1.0).abs() < 1e-9, "{cause:?} at death: {last}");
        }
    }

    #[test]
    fn the_hurt_still_want_food_and_drink_as_much_as_they_lack_them() {
        let (mut body, mut needs) = well();
        body.injury = 0.6;
        needs.glucose = 0.2;
        needs.hydration = 1.0;
        let hurt = sense(&body, &needs).unwrap();
        let score = |action| hurt.weigh(action, 0.5, &needs);
        assert!((score(ActionKind::SeekFood) - 0.5 - 0.8 * hurt.nearness).abs() < 1e-12);
        assert_eq!(score(ActionKind::SeekWater), 0.5);
        assert_eq!(score(ActionKind::Rest), 0.5 + hurt.nearness);
        assert!(score(ActionKind::Work) < 0.5);
        // Nobody freezing stops for a meal.
        let cold = Dying {
            cause: Cause::Cold,
            ..hurt
        };
        assert!(cold.weigh(ActionKind::SeekFood, 0.5, &needs) < 0.5);
    }

    #[test]
    fn the_nearest_death_is_the_one_they_feel() {
        let (body, mut needs) = well();
        needs.energy_reserve = 0.4;
        needs.hydration = 0.1;
        assert_eq!(sense(&body, &needs).unwrap().cause, Cause::Thirst);
        needs.hydration = 0.9;
        assert_eq!(sense(&body, &needs).unwrap().cause, Cause::Starvation);
    }
}
