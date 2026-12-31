//! Seeing by the light there is (realism programme R6, D86).
//!
//! By day a person takes in the food and water around them as far as each can
//! be noticed. Once it is darker than the end of civil twilight, which is
//! where things on the ground stop being clearly told apart, they make out
//! only the ground they stand on: what they can touch and hear. What they
//! learnt by day they still know, so people find their way to a familiar
//! patch at night and learn no new ones.
//!
//! The light is the sun's alone, and lasts until it is six degrees down. Even a full moon gives a tenth of what is
//! needed (0.05-0.3 lux), and nobody on the island carries a lamp.

use mk_island::DomainLevel;

use super::life::IslandLife;

/// How far (degrees) below the horizon the sun is when civil twilight ends
/// (`fixtures/reference/humans/twilight.json`). Light on the ground is then
/// down to 3.2 lux in good weather (`senses.json`, `light_to_see_by`).
pub const DARK_BELOW_DEG: f64 = 6.0;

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
    pub fn is_dark_at(&self, at: (usize, usize)) -> bool {
        self.sun_height_deg(at) < -DARK_BELOW_DEG
    }

    /// How high (degrees) the sun stands over medium cell `at` just now;
    /// negative when it is down.
    pub fn sun_height_deg(&self, (row, col): (usize, usize)) -> f64 {
        let now_s = self.sim_time_s as f64;
        let orbit = crate::orbit::step_orbit(&self.canon, now_s);
        let sun = crate::rotation::step_rotation(now_s, orbit.mean_anomaly, &self.canon);
        let medium = DomainLevel::Medium;
        let latitude = self.domain.latitude_rad_for_row(medium, row);
        let hour_angle = self.domain.longitude_rad_for_col(medium, col) - sun.subsolar_longitude;
        (latitude.sin() * sun.subsolar_latitude.sin()
            + latitude.cos() * sun.subsolar_latitude.cos() * hour_angle.cos())
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees()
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
        let item = library.item(ReferenceDomain::Humans, "civil_twilight_sun_below_deg");
        assert_eq!(item.and_then(|i| i.point()), Some(DARK_BELOW_DEG));
    }

    /// The light goes a while after the sun does, not with it.
    #[test]
    fn dusk_lies_between_sunset_and_the_dark() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).unwrap();
        let at = life.placed.location;
        let day_s = life.canon.rotation_period_s as u64;
        let (mut light, mut dusk, mut dark) = (0, 0, 0);
        for _ in 0..day_s / 60 {
            life.sim_time_s += 60;
            match (life.sun_height_deg(at) > 0.0, life.is_dark_at(at)) {
                (true, false) => light += 1,
                (false, false) => dusk += 1,
                (false, true) => dark += 1,
                (true, true) => panic!("dark with the sun up"),
            }
        }
        assert!(light > 0 && dark > 0);
        // Twice six degrees or more of the 360 it goes round in a day.
        let least = day_s / 60 * 12 / 360;
        assert!(
            (least - 2..4 * least).contains(&dusk),
            "{dusk} min, {least}"
        );
    }

    /// It once had an hour of sunshine, and an afternoon's warmth, in the
    /// middle of its first night.
    #[test]
    fn a_new_island_starts_with_the_light_of_its_own_hour() {
        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let life = IslandLife::bootstrap(scenario, canon).unwrap();
        let at = life.placed.location;
        assert!(life.sun_height_deg(at) < 0.0, "it starts at night");
        let coarse = life.domain.cell_size_m(DomainLevel::Coarse);
        let (x, y) = life.domain.cell_center_m(DomainLevel::Medium, at.0, at.1);
        let (row, col) = ((y / coarse) as usize, (x / coarse) as usize);
        assert_eq!(*life.physical.insolation.toa_w_m2.get(row, col), 0.0);
        assert!(*life.physical.diurnal_offset_k.get(row, col) < 0.0);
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
        let wait_until = |life: &mut IslandLife, dark: bool| {
            while life.is_dark_at(at) != dark {
                life.sim_time_s += 600;
            }
        };

        wait_until(&mut life, true);
        assert!(life.is_dark_at(at));
        life.known_places.0.remove("Gem-D");
        life.see_from("Gem-D", at);
        let by_night = life.known_places.0["Gem-D"].clone();
        assert_eq!(by_night.food.keys().copied().collect::<Vec<_>>(), [here]);
        assert!(by_night.water.iter().all(|c| *c == here));

        wait_until(&mut life, false);
        assert!(!life.is_dark_at(at));
        life.see_from("Gem-D", at);
        let by_day = life.known_places.0["Gem-D"].clone();
        assert!(by_day.food.len() > 1, "{:?}", by_day.food);

        // Night falls again: what was seen by day is still known.
        wait_until(&mut life, true);
        life.see_from("Gem-D", at);
        assert_eq!(life.known_places.0["Gem-D"].food.len(), by_day.food.len());
    }

    #[test]
    fn no_voice_carries_from_one_cell_to_the_next() {
        let library = ReferenceLibrary::load(&repo("fixtures/reference")).unwrap();
        let heard = library
            .item(ReferenceDomain::Humans, "words_understood_at_a_distance")
            .and_then(|i| i.table())
            .unwrap();
        let share = |metres: &str| heard.get(metres, "percent_understood").unwrap();
        assert!(share("30") > share("60") && share("60") > share("90"));

        let mut scenario =
            IslandScenario::load(&repo("fixtures/island/default_scenario.json")).unwrap();
        scenario.estate_patch.tree_cap = 200;
        let canon = Arc::new(CanonLocked::load(&repo("fixtures/island/canon.json")).unwrap());
        let mut life = IslandLife::bootstrap(scenario, canon).unwrap();
        assert!(life.domain.cell_size_m(DomainLevel::Medium) > 20.0 * 90.0);

        // The founders are together in any room of the house, wherever the
        // corner of the four cells falls, and apart once one has gone out.
        life.tell_the_household_where_home_is();
        let (row, col) = life.placed.location;
        let at = |life: &mut IslandLife, id: &str, cell: (usize, usize)| {
            let human = life.humans.registry.get_human_mut(id).unwrap();
            human.set_runtime_position(crate::humans::GridPosition::new(
                cell.0 as i32,
                cell.1 as i32,
            ));
            human.whereabouts()
        };
        let d = at(&mut life, "Gem-D", (row, col));
        let k = at(&mut life, "Gem-K", (row + 1, col + 1));
        assert!(d.with(k));
        let out = at(&mut life, "Gem-K", (row + 2, col));
        assert!(!d.with(out));

        // Somebody from the town on their land is not in their house.
        life.townsfolk.insert("Gem-K".to_string());
        life.tell_the_household_where_home_is();
        let visiting = at(&mut life, "Gem-K", (row + 1, col + 1));
        assert!(!d.with(visiting));
    }
}
