//! Piped water for the town's homes and the estate's cottages (D102).
//!
//! It is drawn from the river above the power plant's intake, so it comes
//! down to the homes by its own weight. Each home's meter counts what its
//! people drink and use, and Gem Homes, which owns the pipes, bills it with
//! the rent. A home a month behind is cut off, and its people fetch their
//! water again.

use mk_island::DomainLevel;

use super::housing::TownHome;
use super::life::{IslandLife, IslandLifeError};

const KG_PER_M3: f64 = 1_000.0;

impl TownHome {
    fn has_water(&self) -> bool {
        self.water_bill.connected && !self.tenancy.evicted
    }
}

impl IslandLife {
    /// Where the town's water comes out of the river.
    fn water_intake(&self) -> Option<(usize, usize)> {
        let power = self.housing.as_ref()?.power.as_ref()?;
        Some(power.supply.site.intake_cell)
    }

    /// The river cell behind the tap `id` can drink from, standing on
    /// `stands`: their own home's.
    pub(super) fn tap_of(&self, id: &str, stands: (usize, usize)) -> Option<(usize, usize)> {
        if self.home_cell(id) != Some(stands) {
            return None;
        }
        let household = self.town_household(id)?;
        let housing = self.housing.as_ref()?;
        let roof = housing.under_whose_roof(&household);
        housing
            .homes
            .iter()
            .any(|h| h.household == roof && h.has_water())
            .then(|| self.water_intake())
            .flatten()
    }

    /// `kg` of water has run through the meter of the home `id` lives in.
    pub(super) fn meter_water(&mut self, id: &str, kg: f64) {
        let Some(household) = self.town_household(id) else {
            return;
        };
        let Some(housing) = self.housing.as_mut() else {
            return;
        };
        let roof = housing.under_whose_roof(&household).to_string();
        if let Some(home) = housing.homes.iter_mut().find(|h| h.household == roof) {
            home.meters.record_water(kg / KG_PER_M3);
        }
    }

    /// Everybody at home in the town washes, flushes and cooks for `dt_s`:
    /// out of the river, through the meter and into the ground at home.
    pub(super) fn town_water_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let (Some(intake), Some(tank)) = (self.water_intake(), self.household_water.as_ref())
        else {
            return Ok(());
        };
        let each_kg = tank.spec.use_l_per_person_day * dt_s / 86_400.0;
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let at_a_tap: Vec<(String, (usize, usize))> = self
            .housed_in_town()
            .into_iter()
            .filter(|(id, _)| {
                self.tap_of(id, self.standing_cell(id, rows, cols))
                    .is_some()
            })
            .collect();
        if at_a_tap.is_empty() {
            return Ok(());
        }
        self.audited(|life, ledger| {
            for (id, home) in at_a_tap {
                let Ok(kg) = life.materials.gather_water(
                    each_kg,
                    &mut life.physical.hydrology,
                    intake,
                    area,
                    ledger,
                ) else {
                    // The river has run dry, and so have the taps.
                    return;
                };
                let hydrology = &mut life.physical.hydrology;
                if life
                    .materials
                    .discharge_water(kg, hydrology, home, area, ledger)
                    .is_ok()
                {
                    life.meter_water(&id, kg);
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::illness::tests::island;
    use super::*;

    /// Somebody of the town at home, and the cell they stand on.
    fn someone_at_home(life: &IslandLife) -> (String, (usize, usize)) {
        let (rows, cols) = (
            life.domain.rows(DomainLevel::Medium),
            life.domain.cols(DomainLevel::Medium),
        );
        life.townsfolk
            .iter()
            .map(|id| (id.clone(), life.standing_cell(id, rows, cols)))
            .find(|(id, at)| life.tap_of(id, *at).is_some())
            .expect("somebody is at home with a tap")
    }

    fn metered_m3(life: &IslandLife) -> f64 {
        let housing = life.housing.as_ref().unwrap();
        housing.homes.iter().map(|h| h.meters.water_m3_total).sum()
    }

    /// Water comes to the tap, runs through the meter and is paid for.
    #[test]
    fn homes_have_metered_water_until_they_stop_paying() {
        let mut life = island();
        let (id, at) = someone_at_home(&life);
        life.town_water_step(3_600.0).unwrap();
        let used = metered_m3(&life);
        assert!(used > 0.0, "the taps run");
        life.audit_society().unwrap();

        for home in &mut life.housing.as_mut().unwrap().homes {
            home.water_bill.connected = false;
        }
        assert_eq!(life.tap_of(&id, at), None, "cut off");
        life.town_water_step(3_600.0).unwrap();
        assert_eq!(metered_m3(&life), used);
    }
}
