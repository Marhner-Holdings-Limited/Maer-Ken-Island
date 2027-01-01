//! What an attack does to the body (D77).
//!
//! Three attacks in four leave no injury, few are severe and very few kill
//! (Simon, Mercy & Perkins 2001; `fixtures/reference/humans/violence.json`).
//! Each attack draws which it was. Nothing here makes anybody more or less
//! likely to attack.

use super::dying::FELT_FROM;

/// Share of unarmed attacks that injure, and that injure severely.
const INJURES: f64 = 0.26;
const INJURES_SEVERELY: f64 = 0.02;
/// People severely injured for each one killed.
const SEVERE_FOR_EACH_DEATH: f64 = 16.0;

/// Keyed-RNG epoch for how badly an attack hurts.
pub(super) const BLOW_EPOCH: u32 = 0x424C_4F57;

/// The injury an attack adds, on the body's scale, for a draw `u` (0 to 1).
///
/// The source says how many injuries of each kind there are and not how bad
/// they are, so each is spread over its third of the scale as an accident's
/// is (`regional/accidents.rs`): a choice.
pub(super) fn injury(u: f64) -> f64 {
    let kills = INJURES_SEVERELY / SEVERE_FOR_EACH_DEATH;
    if u < kills {
        return 1.0;
    }
    let severe = u - kills;
    if severe < INJURES_SEVERELY {
        return FELT_FROM * (2.0 + severe / INJURES_SEVERELY);
    }
    let minor = severe - INJURES_SEVERELY;
    let minors = INJURES - INJURES_SEVERELY;
    if minor < minors {
        return FELT_FROM * minor / minors;
    }
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};

    #[test]
    fn attacks_hurt_as_often_and_as_badly_as_was_counted() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let point = |key: &str| {
            let item = library.item(ReferenceDomain::Humans, key);
            item.and_then(|i| i.point()).unwrap()
        };
        let of = 1_000_000;
        let injuries: Vec<f64> = (0..of).map(|i| injury(i as f64 / of as f64)).collect();
        let share = |from: f64, to: f64| {
            let n = injuries.iter().filter(|i| **i > from && **i < to).count();
            n as f64 / of as f64
        };
        let severe = point("unarmed_attack_injures_severely");
        assert!((share(0.0, 1.0) - point("unarmed_attack_injures")).abs() < 1e-4);
        assert!((share(2.0 * FELT_FROM, 1.0) - severe).abs() < 1e-4);
        let killed = injuries.iter().filter(|i| **i >= 1.0).count() as f64 / of as f64;
        assert!((killed - severe / point("severe_injuries_per_homicide")).abs() < 1e-5);
    }
}
