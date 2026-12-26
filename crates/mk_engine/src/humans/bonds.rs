//! How close two people are, from the time they have spent talking (realism
//! programme R7, first step; D49).
//!
//! Strangers become casual friends after about 50 hours together, friends
//! after about 90 and close friends after more than 200 (Hall 2019, *J. Soc.
//! Pers. Relat.* 36:1278). People give each of their five closest about 8% of
//! their social effort and each of the next ten about 2% (Dunbar 2020, *Proc.
//! R. Soc. A* 476:20200446), so whom they talk to follows how close they are.

use serde::{Deserialize, Serialize};

/// Hours together at which someone becomes a casual friend, a friend and a
/// close friend.
pub const CASUAL_FRIEND_H: f64 = 50.0;
pub const FRIEND_H: f64 = 90.0;
pub const CLOSE_FRIEND_H: f64 = 200.0;

/// How close one person is to another, least close first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Closeness {
    Acquaintance,
    CasualFriend,
    Friend,
    CloseFriend,
}

impl Closeness {
    /// How close people are after `hours` together.
    pub fn after(hours: f64) -> Self {
        if hours >= CLOSE_FRIEND_H {
            Self::CloseFriend
        } else if hours >= FRIEND_H {
            Self::Friend
        } else if hours >= CASUAL_FRIEND_H {
            Self::CasualFriend
        } else {
            Self::Acquaintance
        }
    }

    /// Share of their social effort (%) someone gives one person this close.
    /// The source gives 40% for the closest 5 and 20% for the next 10. The
    /// rest is spread here over the other 135 of a usual 150, and close
    /// friends and friends stand for the two inner layers: choices.
    pub fn social_effort(self) -> f64 {
        match self {
            Self::CloseFriend => 40.0 / 5.0,
            Self::Friend => 20.0 / 10.0,
            Self::CasualFriend | Self::Acquaintance => 40.0 / 135.0,
        }
    }

    /// Turn an even draw into one that favours the closer in proportion to
    /// their social effort: whoever has the highest is chosen. (The least of
    /// exponential waits falls to each in proportion to its rate.)
    pub(super) fn favour(self, even: u64) -> std::cmp::Reverse<u64> {
        let u = (even as f64 + 1.0) / (u64::MAX as f64 + 2.0);
        let wait = -u.min(1.0).ln() / self.social_effort();
        // Bits of non-negative floats sort as the floats do.
        std::cmp::Reverse(wait.abs().to_bits())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_chosen_in_proportion_to_social_effort() {
        let draw = |n: u64, who: u64| {
            let digest = blake3::hash(&[n.to_le_bytes(), who.to_le_bytes()].concat());
            u64::from_le_bytes(digest.as_bytes()[..8].try_into().unwrap())
        };
        let rounds = 20_000;
        let close = (0..rounds)
            .filter(|&n| {
                Closeness::CloseFriend.favour(draw(n, 0)) > Closeness::Friend.favour(draw(n, 1))
            })
            .count() as f64;
        assert!(
            (close / rounds as f64 - 0.8).abs() < 0.01,
            "8 to 2: {close}"
        );
    }
}
