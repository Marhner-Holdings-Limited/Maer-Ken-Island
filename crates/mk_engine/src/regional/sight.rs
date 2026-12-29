//! Seeing by the light there is (realism programme R6, D86).
//!
//! By day a person takes in the food and water around them as far as each can
//! be noticed. Once it is darker than the end of civil twilight, which is
//! where things on the ground stop being clearly told apart, they make out
//! only the ground they stand on: what they can touch and hear. What they
//! learnt by day they still know, so people find their way to a familiar
//! patch at night and learn no new ones.
//!
//! The light is the sun's alone. Even a full moon gives a tenth of what is
//! needed (0.05-0.3 lux), and nobody on the island carries a lamp.

use crate::humans::circadian::OUTDOOR_DAYLIGHT_LUX;
use mk_island::DomainLevel;

use super::life::IslandLife;

/// Ground illuminance (lux) at the end of civil twilight in good weather
/// (`fixtures/reference/humans/senses.json`, `light_to_see_by`).
pub const DARK_BELOW_LUX: f64 = 3.2;

impl IslandLife {
    /// How far (cells) someone at `at` can make out what would be noticed
    /// `by_day` cells away in daylight.
    pub(super) fn sees_as_far_as(&self, at: (usize, usize), by_day: usize) -> usize {
        if self.is_dark_at(at) {
            0
        } else {
            by_day
        }
    }

    /// Whether it is too dark outdoors at medium cell `at` to tell things
    /// apart.
    pub(super) fn is_dark_at(&self, (row, col): (usize, usize)) -> bool {
        let coarse = self.domain.cell_size_m(DomainLevel::Coarse);
        let (x, y) = self.domain.cell_center_m(DomainLevel::Medium, row, col);
        let daylight = crate::perception::daylight_fraction(
            &self.physical.insolation,
            (y / coarse) as usize,
            (x / coarse) as usize,
        );
        daylight * OUTDOOR_DAYLIGHT_LUX < DARK_BELOW_LUX
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::{ReferenceDomain, ReferenceLibrary};
    use mk_core::canon::CanonLocked;
    use mk_island::IslandScenario;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    fn repo(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    }

    #[test]
    fn the_dark_starts_where_the_pack_says() {
        let library = ReferenceLibrary::load(&repo("fixtures/reference")).unwrap();
        let light = library
            .item(ReferenceDomain::Humans, "light_to_see_by")
            .and_then(|i| i.table())
            .unwrap();
        assert_eq!(
            light.get("end_of_civil_twilight", "lux"),
            Some(DARK_BELOW_LUX)
        );
        assert!(light.get("full_moon_brightest", "lux").unwrap() < DARK_BELOW_LUX);
    }

    #[test]
    fn at_night_people_learn_only_the_ground_they_stand_on() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).unwrap();
        let at = (life.placed.location.0, life.placed.location.1);
        let cols = life.domain.cols(DomainLevel::Medium);
        let here = at.0 * cols + at.1;

        life.physical.insolation.toa_w_m2.data_mut().fill(0.0);
        assert!(life.is_dark_at(at));
        life.known_places.0.remove("Gem-D");
        life.see_from("Gem-D", at);
        let by_night = life.known_places.0["Gem-D"].clone();
        assert_eq!(by_night.food.keys().copied().collect::<Vec<_>>(), [here]);
        assert!(by_night.water.iter().all(|c| *c == here));

        life.physical.insolation.toa_w_m2.data_mut().fill(800.0);
        assert!(!life.is_dark_at(at));
        life.see_from("Gem-D", at);
        let by_day = life.known_places.0["Gem-D"].clone();
        assert!(by_day.food.len() > 1, "{:?}", by_day.food);

        // Night falls again: what was seen by day is still known.
        life.physical.insolation.toa_w_m2.data_mut().fill(0.0);
        life.see_from("Gem-D", at);
        assert_eq!(life.known_places.0["Gem-D"].food.len(), by_day.food.len());
    }
}
