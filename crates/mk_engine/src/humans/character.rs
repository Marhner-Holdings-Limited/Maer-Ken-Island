//! How somebody's character sets them apart from other people (realism
//! programme R6 and R7; D47, D54).
//!
//! The figures behind it are in `fixtures/reference/humans/personality.json`.

/// How a trait (0-1) is spread among people.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spread {
    pub usual: f64,
    pub sd: f64,
}

impl Spread {
    /// How many standard deviations `value` is above the usual.
    pub fn deviations(self, value: f64) -> f64 {
        (value - self.usual) / self.sd
    }
}

/// The spreads this world's people are made with: measured over the 91
/// townspeople of seven small islands (2026-12-27).
pub const CONSCIENTIOUSNESS: Spread = Spread {
    usual: 0.44,
    sd: 0.11,
};
pub const EMOTIONAL_STABILITY: Spread = Spread {
    usual: 0.43,
    sd: 0.11,
};

/// What it takes to get started on something, the same way (2026-12-30).
pub const COST_OF_STARTING: Spread = Spread {
    usual: 0.50,
    sd: 0.10,
};

/// How readily somebody gets round to a dull job, in standard deviations
/// above the usual: half how conscientious they are, half how little it costs
/// them to start. That they count alike is a choice.
pub fn gets_round_to_things(profile: &mk_core::human::HumanProfile) -> f64 {
    let careful = f64::from(profile.temperament_matrix.conscientiousness);
    let starting = f64::from(profile.neurocognitive_profile.task_initiation_cost);
    (CONSCIENTIOUSNESS.deviations(careful) - COST_OF_STARTING.deviations(starting)) / 2.0
}

/// How much more a bad day weighs on somebody for each standard deviation
/// that they are more neurotic than usual, as a share of what it does to most
/// people: Mroczek & Almeida (2004), `daily_stress_and_neuroticism`, 0.023 a
/// point times 0.67 points, over 0.028.
pub const REACTIVITY_PER_NEUROTICISM_SD: f64 = 0.023 * 0.67 / 0.028;

/// How hard an ordinary setback hits somebody this emotionally stable (0-1),
/// against 1 for most people. Never below nothing.
pub fn takes_to_heart(emotional_stability: f64) -> f64 {
    let neuroticism = -EMOTIONAL_STABILITY.deviations(emotional_stability);
    (1.0 + REACTIVITY_PER_NEUROTICISM_SD * neuroticism).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setbacks_weigh_more_on_the_less_stable() {
        let Spread { usual, sd } = EMOTIONAL_STABILITY;
        assert_eq!(takes_to_heart(usual), 1.0);
        assert!((takes_to_heart(usual - sd) - 1.55).abs() < 0.01);
        assert!((takes_to_heart(usual + sd) - 0.45).abs() < 0.01);
        assert_eq!(takes_to_heart(1.0), 0.0);
    }
}
