//! What each person knows of where food and water are (realism programme R6,
//! first step; D47): the places they have seen for themselves, and how each
//! looked when they last saw it.
//!
//! People remember where food plants stand, and remember richer food better
//! (New et al. 2007, *Proc. R. Soc. B* 274:2679). So a person looks for a
//! meal among the places they know, by how long each would take them, and
//! somewhere they have never been is no use to them however much grows there.
//! Whoever knows of nothing in reach goes to look at ground they have not seen.
//! What they remember can be out of date: a patch somebody else has since
//! picked over looks as it did until they see it again.
//!
//! Nothing is forgotten, because no forgetting rate for places was found to
//! cite (DEVIATIONS D47). People who talk tell each other of places the other
//! has not heard of, and what they pass on can be out of date too.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// The medium cells one person knows, by linear index.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct KnownPlaces {
    /// The ground they have seen: how much longer than in a full crop food
    /// would have taken to find there when they last saw it (1 is a full
    /// crop), or `None` where there was nothing to eat.
    pub food: BTreeMap<usize, Option<f64>>,
    /// Where there was water to drink.
    pub water: BTreeSet<usize>,
}

impl KnownPlaces {
    /// They see `cell`, and whether there is water to drink.
    pub fn see_water(&mut self, cell: usize, wet: bool) {
        if wet {
            self.water.insert(cell);
        } else {
            self.water.remove(&cell);
        }
    }

    /// In a minute's talk `listener` hears of the nearest place to eat and the
    /// nearest water that they do not know and these do, `distance` apart
    /// from the two of them.
    pub fn tell(&self, listener: &mut Self, distance: impl Fn(usize) -> usize) {
        let food = self
            .food
            .iter()
            .filter(|(cell, scarcity)| scarcity.is_some() && !listener.food.contains_key(cell))
            .min_by_key(|(cell, _)| distance(**cell));
        if let Some((cell, scarcity)) = food {
            listener.food.insert(*cell, *scarcity);
        }
        let water = self
            .water
            .difference(&listener.water)
            .copied()
            .min_by_key(|cell| distance(*cell));
        listener.water.extend(water);
    }
}

/// Everyone's known places, by agent id.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlaceMemory(pub BTreeMap<String, KnownPlaces>);
