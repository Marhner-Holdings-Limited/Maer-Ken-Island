//! Fires in the wild: how they start, where they go, and what they burn.
//!
//! The fire itself is the Canadian Terrestrial Ecosystem Model's (Melton &
//! Arora 2016): it needs fuel, it runs with the wind in an ellipse, damp
//! ground slows it and wet ground stops it, and each day it may go out. Where
//! that model burns a share of a region, here each fire is one fire in one
//! place, which walks from cell to cell downwind.
//!
//! It starts as often as rural fires do in New Zealand: by lightning for each
//! square kilometre, and by people for each person who is out there.
//!
//! What burns goes to the air, and what is killed falls to the soil. Both
//! leave the plants through the ledger.
//!
//! Figures: `fixtures/reference/ecology/wildfire.json`.

use mk_core::biomes::BiomeType;
use mk_core::flux::{FluxEntry, FluxKind, Reservoir};
use mk_core::human::HumanStatus;
use mk_core::rng::{RngKey, SubsystemId};
use mk_island::DomainLevel;
use serde::{Deserialize, Serialize};

use super::actions::{is_adjacent, ActiveTimedActionKind};
use super::ecology::RegionalEcologyState;
use super::embodiment::CognitionProvider;
use super::labour::LabourError;
use super::levels::sample_coarse_at_medium;
use super::life::{IslandLife, IslandLifeError};
use crate::humans::feelings;
use crate::validation::{ReferenceDomain, ReferenceLibrary, ReferenceTable};

type Cell = (usize, usize);

const HOURS_PER_DAY: f64 = 24.0;
const SECONDS_PER_YEAR: f64 = 365.25 * 86_400.0;
const KM_H_PER_M_S: f64 = 3.6;

/// How one kind of vegetation burns.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Burns {
    /// Fastest the fire's front runs (km/h).
    spread_km_h: f64,
    /// Shares of what stands above the ground that burn, and that die.
    burns: f64,
    kills: f64,
    /// Shares of the roots that die, and of the litter that burns.
    kills_root: f64,
    burns_litter: f64,
    /// Share of the burnt ground where nothing is left alive.
    clears: f64,
    /// Share of a plant that is above the ground.
    above: f64,
}

/// The cited figures.
#[derive(Debug, Clone, PartialEq)]
pub struct WildfireModel {
    lightning_per_km2_yr: f64,
    lit_per_person_yr: f64,
    fuel_low: f64,
    fuel_high: f64,
    soil_wet: f64,
    litter_wet: f64,
    goes_out_per_day: f64,
    still_air: f64,
    /// Share of the animals on burnt ground that it kills.
    kills_animals: f64,
    needleleaf: Burns,
    broadleaf: Burns,
    dry_forest: Burns,
    scrub: Burns,
    grassland: Burns,
    savanna: Burns,
    tundra: Burns,
    desert: Burns,
}

impl WildfireModel {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let item = |key: &str| {
            library
                .item(ReferenceDomain::Ecology, key)
                .ok_or_else(|| format!("ecology/{key} is missing"))
        };
        let table = |key: &str| {
            item(key)?
                .table()
                .ok_or_else(|| format!("ecology/{key} is not a table"))
        };
        let get = |t: &ReferenceTable, row: &str, column: &str| {
            t.get(row, column)
                .ok_or_else(|| format!("wildfire figures have no {row} {column}"))
        };
        let point = |key: &str| {
            item(key)?
                .point()
                .ok_or_else(|| format!("ecology/{key} is not a number"))
        };
        let fires = table("wildfires_in_new_zealand")?;
        let a_year = get(fires, "new_zealand", "fires_per_year")?;
        let lightning = get(fires, "new_zealand", "lit_by_lightning")?;
        let limits = table("fire_limits")?;
        let limit = |column: &str| get(limits, "ctem_2", column);
        let plants = table("fire_by_vegetation")?;
        let roots = table("root_to_shoot")?;
        let burns = |vegetation: &str, biome: &str| -> Result<Burns, String> {
            let of = |column: &str| get(plants, vegetation, column);
            // A cell's plants are one stock, not leaves and wood apart: grass
            // above the ground is all leaf, and a tree is taken as all stem.
            let part = if vegetation == "grass" {
                "leaf"
            } else {
                "stem"
            };
            Ok(Burns {
                spread_km_h: of("spread_km_h")?,
                burns: of(&format!("burns_{part}"))?,
                kills: of(&format!("kills_{part}"))?,
                kills_root: of("kills_root")?,
                burns_litter: of("burns_litter")?,
                clears: of("clears")?,
                above: 1.0 / (1.0 + get(roots, biome, "ratio")?),
            })
        };
        Ok(Self {
            lightning_per_km2_yr: a_year * lightning / point("new_zealand_land_area")?,
            lit_per_person_yr: a_year * (1.0 - lightning) / point("new_zealand_population_2007")?,
            fuel_low: limit("fuel_low")?,
            fuel_high: limit("fuel_high")?,
            soil_wet: limit("soil_wet")?,
            litter_wet: limit("litter_wet")?,
            goes_out_per_day: limit("goes_out_per_day")?,
            still_air: limit("still_air")?,
            kills_animals: point("animals_killed_by_fire")?,
            needleleaf: burns("needleleaf_evergreen", "boreal_forest")?,
            broadleaf: burns("broadleaf_evergreen", "temperate_deciduous_forest")?,
            dry_forest: burns("broadleaf_dry_deciduous", "tropical_deciduous_forest")?,
            scrub: burns("broadleaf_evergreen", "sclerophyllous_shrubs")?,
            grassland: burns("grass", "temperate_grassland")?,
            savanna: burns("grass", "tropical_grassland_savanna")?,
            tundra: burns("grass", "tundra")?,
            desert: burns("grass", "desert")?,
        })
    }

    /// How `biome` burns, or `None` where nothing does.
    fn burns(&self, biome: BiomeType) -> Option<&Burns> {
        use BiomeType::*;
        Some(match biome {
            BorealForest => &self.needleleaf,
            TemperateForest | MontaneForest | TropicalRainforest => &self.broadleaf,
            TropicalDryForest => &self.dry_forest,
            Woodland | Shrubland => &self.scrub,
            Grassland | Wetland => &self.grassland,
            Savanna => &self.savanna,
            Tundra | Alpine => &self.tundra,
            Desert | SemiDesert => &self.desert,
            Volcanic | IceSheet | River | DeepOcean | ShallowOcean | CoastalWaters | ReefSea => {
                return None
            }
        })
    }

    /// What there is to burn on the ground in a cell (kg C m⁻²): plants above
    /// the ground, and the litter lying there.
    fn fuel(&self, ecology: &RegionalEcologyState, cell: Cell) -> Option<(&Burns, f64, f64)> {
        let burns = self.burns(*ecology.biome_grid.get(cell.0, cell.1))?;
        let standing = ecology.biomass_kgc_m2.get(cell.0, cell.1).max(0.0) * burns.above;
        let i = ecology.biomass_kgc_m2.grid_to_linear_index(cell.0, cell.1);
        // Dead plants that have not rotted yet lie above the ground and in it
        // as the living ones did.
        let litter = ecology
            .soil
            .as_ref()
            .map_or(0.0, |soil| soil.undecomposed(i) * burns.above);
        Some((burns, standing, litter))
    }

    /// Chance that a spark takes, by how much there is to burn.
    fn takes(&self, fuel_kgc_m2: f64) -> f64 {
        ((fuel_kgc_m2 - self.fuel_low) / (self.fuel_high - self.fuel_low)).clamp(0.0, 1.0)
    }

    /// How far damp ground slows a fire: 1 on dry ground, 0 where it stops.
    fn dryness(&self, wetness: f64, litter_share: f64) -> f64 {
        let h = |wet: f64| (1.0 - (wetness / wet).min(1.0)).powi(2);
        h(self.soil_wet) * (1.0 - litter_share) + h(self.litter_wet) * litter_share
    }

    /// How fast the front runs downwind (km/h).
    fn spread_km_h(&self, burns: &Burns, wind_km_h: f64, dryness: f64) -> f64 {
        let shape = Shape::in_wind(wind_km_h);
        let wind = (self.still_air * 2.0 * shape.length / (1.0 + 1.0 / shape.head)).min(1.0);
        burns.spread_km_h * wind * dryness
    }

    /// Chance that a fire nobody fights is still burning `hours` later.
    fn goes_on(&self, hours: f64) -> f64 {
        (1.0 - self.goes_out_per_day).powf(hours / HOURS_PER_DAY)
    }
}

/// The ellipse a fire burns in a wind.
#[derive(Debug, Clone, Copy)]
struct Shape {
    /// Its length over its width.
    length: f64,
    /// How much faster it runs with the wind than against it.
    head: f64,
}

impl Shape {
    fn in_wind(wind_km_h: f64) -> Self {
        let length = 1.0 + 10.0 * (1.0 - (-0.06 * wind_km_h.max(0.0)).exp());
        let ahead = (length * length - 1.0).sqrt();
        Self {
            length,
            head: (length + ahead) / (length - ahead),
        }
    }

    /// Ground burnt (km²) once the front has run `km` from where it started.
    fn area_km2(self, km: f64) -> f64 {
        std::f64::consts::PI * km * km / (4.0 * self.length) * (1.0 + 1.0 / self.head).powi(2)
    }
}

/// A fire that is burning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wildfire {
    /// Where its front is now.
    pub cell: Cell,
    /// How far the front has run since it was lit (km).
    pub run_km: f64,
    /// Ground it has burnt, in all and in the cell it is in (km²).
    pub burnt_km2: f64,
    pub burnt_here_km2: f64,
    pub lit_at_s: u64,
    pub lit_by_lightning: bool,
}

/// The fires that are burning, and what fire has done so far.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Wildfires {
    pub burning: Vec<Wildfire>,
    /// Fires lit since the island began, and how many of them lightning lit.
    pub lit: u32,
    pub by_lightning: u32,
    pub burnt_km2: f64,
    /// Carbon that went up in smoke (kg).
    pub smoke_kgc: f64,
}

impl Wildfires {
    pub(super) fn is_none(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a fire's front is in `cell`.
    pub fn burns_at(&self, cell: Cell) -> bool {
        self.burning.iter().any(|f| f.cell == cell)
    }
}

/// Burn `share` of a cell, of which this fire has burnt `already`. Returns the
/// carbon burnt off the living plants and off the litter, and that of the
/// plants and animals killed (kg C m⁻² of the cell).
fn burn_cell(
    model: &WildfireModel,
    ecology: &mut RegionalEcologyState,
    cell: Cell,
    already: f64,
    share: f64,
) -> (f64, f64, f64) {
    let Some(burns) = model
        .burns(*ecology.biome_grid.get(cell.0, cell.1))
        .copied()
    else {
        return (0.0, 0.0, 0.0);
    };
    let i = ecology.biomass_kgc_m2.grid_to_linear_index(cell.0, cell.1);
    let held = ecology.biomass_kgc_m2.get(cell.0, cell.1).max(0.0);
    // The plants round a cleared patch do not grow thicker for it, so burnt
    // ground loses at least what stood on the part that was cleared.
    let loses = (burns.above * (burns.burns + burns.kills)
        + (1.0 - burns.above) * burns.kills_root)
        .max(burns.clears);
    // The ground still to burn is as thick as the whole cell was.
    let unburnt = held / (1.0 - already * loses);
    let burnt = share * unburnt * burns.above * burns.burns;
    let lost = (share * unburnt * loses).min(held);
    let left = held - lost;
    *ecology.biomass_kgc_m2.get_mut(cell.0, cell.1) = left;
    if let Some(edible) = ecology.edible.as_mut() {
        let fruit = edible.at(i);
        edible.take(i, fruit * lost / held.max(f64::MIN_POSITIVE));
    }
    // The rest of the animals get away, or live through it.
    let animals = ecology.herbivore_kgc_m2.get_mut(cell.0, cell.1);
    let carcasses = (*animals * share * model.kills_animals
        / (1.0 - already * model.kills_animals))
        .clamp(0.0, animals.max(0.0));
    *animals -= carcasses;
    let biome = *ecology.biome_grid.get(cell.0, cell.1);
    let litter = ecology.soil.as_mut().map_or(0.0, |soil| {
        let of_litter = burns.above * burns.burns_litter;
        let gone = soil.burn_undecomposed(i, share * of_litter / (1.0 - already * of_litter));
        soil.receive_plants(i, biome, lost - burnt);
        soil.receive_carcasses(i, carcasses);
        gone
    });
    (burnt, litter, lost - burnt + carcasses)
}

impl IslandLife {
    pub(super) fn wildfire_model_from(
        library: &ReferenceLibrary,
    ) -> Result<WildfireModel, IslandLifeError> {
        WildfireModel::from_reference(library)
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))
    }

    /// The wind over `cell` (m/s, east and north).
    fn wind_over(&self, cell: Cell) -> (f64, f64) {
        let wind = &self.physical.weather.wind;
        let sample = |get: &dyn Fn(usize, usize) -> f64| {
            sample_coarse_at_medium(get, &self.domain, cell.0, cell.1)
        };
        (
            sample(&|r, c| wind.get(r, c).u_east),
            sample(&|r, c| wind.get(r, c).v_north),
        )
    }

    /// The next cell downwind, or `None` at the edge of the map or in still
    /// air.
    fn downwind_of(&self, cell: Cell) -> Option<Cell> {
        let (east, north) = self.wind_over(cell);
        let speed = east.hypot(north);
        if speed <= 0.0 {
            return None;
        }
        let step = |at: usize, by: f64, end: usize| {
            at.checked_add_signed((by / speed).round() as isize)
                .filter(|next| *next < end)
        };
        Some((
            step(cell.0, north, self.domain.rows(DomainLevel::Medium))?,
            step(cell.1, east, self.domain.cols(DomainLevel::Medium))?,
        ))
    }

    /// Light a fire in `cell`, if there is enough there to burn.
    fn light(&mut self, cell: Cell, lit_by_lightning: bool, u: f64) {
        let fuel = self
            .wildfire_model
            .fuel(&self.ecology, cell)
            .map_or(0.0, |(_, standing, litter)| standing + litter);
        if u >= self.wildfire_model.takes(fuel) {
            return;
        }
        self.wildfires.lit += 1;
        self.wildfires.by_lightning += u32::from(lit_by_lightning);
        self.wildfires.burning.push(Wildfire {
            cell,
            run_km: 0.0,
            burnt_km2: 0.0,
            burnt_here_km2: 0.0,
            lit_at_s: self.sim_time_s,
            lit_by_lightning,
        });
    }

    /// Fires start, spread and go out over `dt_s`.
    pub(super) fn wildfire_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        let years = dt_s / SECONDS_PER_YEAR;
        let time = self.sim_time_s;
        // Three draws for a spark and one for each fire, each its own.
        let rng = self.rng.clone();
        let draw = |of: u32, n: u32| {
            rng.gen_f64_01(RngKey::new(
                SubsystemId::Disturbance,
                of,
                FIRE_EPOCH + n,
                time,
            ))
        };

        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let cell_km2 = self.domain.cell_area_m2(DomainLevel::Medium) / 1.0e6;
        let cells = rows * cols;
        let strikes = self.wildfire_model.lightning_per_km2_yr * cell_km2 * cells as f64 * years;
        if draw(0, 0) < -(-strikes).exp_m1() {
            // Anywhere on the map; one that hits the sea lights nothing.
            let i = ((draw(0, 1) * cells as f64) as usize).min(cells - 1);
            self.light((i / cols, i % cols), true, draw(0, 2));
        }
        let careless = -(-self.wildfire_model.lit_per_person_yr * years).exp_m1();
        let people: Vec<(u32, Cell)> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, HumanStatus::Alive))
            .map(|h| {
                (
                    h.profile.human_id.0 as u32,
                    self.standing_cell(h.agent_id(), rows, cols),
                )
            })
            .collect();
        for (person, cell) in people {
            if draw(person, 3) < careless {
                self.light(cell, false, draw(person, 4));
            }
        }

        let hours = dt_s / 3_600.0;
        let fires = std::mem::take(&mut self.wildfires.burning);
        for (n, mut fire) in fires.into_iter().enumerate() {
            let spreads = self.run_fire(&mut fire, hours, cell_km2)?;
            if spreads && draw(n as u32, 5) < self.wildfire_model.goes_on(hours) {
                self.wildfires.burning.push(fire);
            }
        }
        Ok(())
    }

    /// Whoever is awake out on burning ground drops what they are doing and
    /// walks to the next cell that is not on fire: not the one the wind is
    /// taking it to, and of the others the one nearest where they live. No
    /// fire here runs faster than 0.72 km/h, so they get away. Nor does
    /// anybody walk into one for food. Thirst is another matter: it kills in
    /// days, and the water there may be all there is.
    pub(super) fn flee_the_fires(&mut self) -> Result<(), IslandLifeError> {
        if self.wildfires.burning.is_empty() {
            return Ok(());
        }
        let medium = DomainLevel::Medium;
        let (rows, cols) = (self.domain.rows(medium), self.domain.cols(medium));
        let awake: Vec<String> = self
            .humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, HumanStatus::Alive) && !h.circadian.asleep)
            .map(|h| h.agent_id().to_string())
            .filter(|id| {
                matches!(self.cognition_provider(id), CognitionProvider::Native)
                    && !self.actions.afloat(id)
            })
            .collect();
        for id in awake {
            let trip = self.foraging.get(&id);
            if trip.is_some_and(|t| self.wildfires.burns_at(t.cell)) {
                self.foraging.remove(&id);
            }
            let here = self.standing_cell(&id, rows, cols);
            // The house and the town stay as they are (D90).
            if !self.wildfires.burns_at(here)
                || self.at_home(here)
                || self.town_cell == Some(here)
                || self.is_leaving(&id, here)
            {
                continue;
            }
            let downwind = self.downwind_of(here);
            let home = match self.town_cell {
                Some(town) if self.townsfolk.contains(&id) => town,
                _ => self.placed.location,
            };
            let away = |c: Cell| c.0.abs_diff(home.0).pow(2) + c.1.abs_diff(home.1).pow(2);
            let land = &self.physical.geophysics.land_mask;
            let to = (here.0.saturating_sub(1)..=here.0 + 1)
                .flat_map(|r| (here.1.saturating_sub(1)..=here.1 + 1).map(move |c| (r, c)))
                .filter(|to| is_adjacent(here, *to) && land.get_safe(to.0, to.1) == Some(&true))
                .filter(|to| !self.wildfires.burns_at(*to))
                .min_by_key(|to| (Some(*to) == downwind, away(*to), *to));
            let Some(to) = to else {
                continue;
            };
            self.actions.cancel_for(&id);
            self.water_trips.remove(&id);
            self.foraging.remove(&id);
            self.walk_to(&id, here, to)?;
            self.moves(&id, feelings::A_FIRE_NEAR);
        }
        Ok(())
    }

    /// Whether `id` is already on the way from `here` to somewhere else.
    fn is_leaving(&self, id: &str, here: Cell) -> bool {
        let walks = self.foraging.get(id).is_some_and(|t| t.cell != here);
        walks
            || self.actions.active.get(id).is_some_and(|a| {
                matches!(a.kind, ActiveTimedActionKind::TravelLand { dest_row, dest_col, .. }
                    if !self.wildfires.burns_at((dest_row, dest_col)))
            })
    }

    /// Let one fire run for `hours`. Whether it has anywhere left to go.
    fn run_fire(
        &mut self,
        fire: &mut Wildfire,
        hours: f64,
        cell_km2: f64,
    ) -> Result<bool, IslandLifeError> {
        let (r, c) = fire.cell;
        let (east, north) = self.wind_over(fire.cell);
        let wind_km_h = east.hypot(north) * KM_H_PER_M_S;
        let wetness = self
            .physical
            .hydrology
            .soil_water
            .get(r, c)
            .moisture_fraction;
        let Some((burns, standing, litter)) = self.wildfire_model.fuel(&self.ecology, fire.cell)
        else {
            return Ok(false);
        };
        let litter_share = litter / (standing + litter).max(f64::MIN_POSITIVE);
        let dryness = self.wildfire_model.dryness(wetness, litter_share);
        fire.run_km += hours * self.wildfire_model.spread_km_h(burns, wind_km_h, dryness);
        // A wind that rises makes the ellipse thinner; what is burnt stays so.
        let area = Shape::in_wind(wind_km_h).area_km2(fire.run_km);
        let mut to_burn = (area - fire.burnt_km2).max(0.0);
        while to_burn > 0.0 {
            let here = to_burn.min(cell_km2 - fire.burnt_here_km2);
            self.burn(fire.cell, fire.burnt_here_km2 / cell_km2, here / cell_km2)?;
            fire.burnt_here_km2 += here;
            fire.burnt_km2 += here;
            self.wildfires.burnt_km2 += here;
            to_burn -= here;
            if fire.burnt_here_km2 < cell_km2 {
                break;
            }
            let next = self.downwind_of(fire.cell).filter(|cell| {
                self.wildfire_model.fuel(&self.ecology, *cell).is_some_and(
                    |(_, standing, litter)| standing + litter > self.wildfire_model.fuel_low,
                )
            });
            let Some(next) = next else {
                return Ok(false);
            };
            fire.cell = next;
            fire.burnt_here_km2 = 0.0;
        }
        Ok(true)
    }

    /// Burn `share` of a cell this fire has burnt `already` of, and book where its carbon goes.
    fn burn(&mut self, cell: Cell, already: f64, share: f64) -> Result<(), IslandLifeError> {
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        self.audited(|life, ledger| {
            let (plants, litter, killed) = burn_cell(
                &life.wildfire_model,
                &mut life.ecology,
                cell,
                already,
                share,
            );
            life.wildfires.smoke_kgc += (plants + litter) * area;
            for (from, to, kgc_m2) in [
                (Reservoir::BiomassCarbon, Reservoir::Atmosphere, plants),
                (Reservoir::DetritusCarbon, Reservoir::Atmosphere, litter),
                (Reservoir::BiomassCarbon, Reservoir::DetritusCarbon, killed),
            ] {
                if kgc_m2 > 0.0 {
                    ledger.push(FluxEntry::new(from, to, kgc_m2 * area, FluxKind::Carbon));
                }
            }
        })
    }
}

/// Fire's own draws among the disturbances.
const FIRE_EPOCH: u32 = 0x4649_0000;

#[cfg(test)]
mod tests {
    use super::super::illness::tests::{canon, island};
    use super::*;
    use crate::hydrology::SoilWater;
    use crate::validation::default_reference_dir;

    fn model() -> WildfireModel {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        WildfireModel::from_reference(&library).unwrap()
    }

    /// A forest cell with forest downwind of it, and its ground made dry or
    /// wet.
    fn forest(life: &mut IslandLife, wetness: f64) -> Cell {
        let grid = &life.ecology.biome_grid;
        let is_forest = |cell: Cell| *grid.get(cell.0, cell.1) == BiomeType::TemperateForest;
        let medium = DomainLevel::Medium;
        let (rows, cols) = (life.domain.rows(medium), life.domain.cols(medium));
        let cell = (0..rows * cols)
            .map(|i| (i / cols, i % cols))
            .find(|cell| is_forest(*cell) && life.downwind_of(*cell).is_some_and(is_forest))
            .expect("the island has a forest");
        for water in life.physical.hydrology.soil_water.data_mut() {
            *water = SoilWater {
                moisture_fraction: wetness,
                ..*water
            };
        }
        cell
    }

    fn lit(cell: Cell) -> Wildfire {
        Wildfire {
            cell,
            run_km: 0.0,
            burnt_km2: 0.0,
            burnt_here_km2: 0.0,
            lit_at_s: 0,
            lit_by_lightning: true,
        }
    }

    #[test]
    fn the_wind_shapes_a_fire_as_the_model_says() {
        // With no wind it is a circle; in a gale it is eleven times as long as
        // it is wide, and runs 482 times faster ahead than behind.
        let still = Shape::in_wind(0.0);
        assert_eq!((still.length, still.head), (1.0, 1.0));
        let gale = Shape::in_wind(1.0e3);
        assert!((gale.length - 11.0).abs() < 1e-9 && (gale.head - 482.0).abs() < 1.0);
        let m = model();
        let fastest = m.spread_km_h(&m.grassland, 1.0e3, 1.0);
        assert!((fastest - 0.72).abs() < 1e-9, "{fastest}");
        assert!((m.spread_km_h(&m.grassland, 0.0, 1.0) - 0.72 * 0.05).abs() < 1e-9);
    }

    #[test]
    fn fires_start_as_often_as_in_new_zealand() {
        let m = model();
        assert!((m.lightning_per_km2_yr * 264_537.0 - 4.0).abs() < 1e-9);
        // One person lights one in a thousand years or so.
        assert!((900.0..1_200.0).contains(&(1.0 / m.lit_per_person_yr)));
        assert_eq!((m.takes(0.1), m.takes(5.0)), (0.0, 1.0));
        assert!((m.takes(0.6) - 0.5).abs() < 1e-12);
        assert!((m.goes_on(24.0) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn wet_ground_stops_a_fire_and_dry_ground_lets_it_run() {
        let mut life = island();
        let cell = forest(&mut life, 0.9);
        let mut fire = lit(cell);
        life.run_fire(&mut fire, 24.0, 4.0).unwrap();
        assert_eq!(fire.burnt_km2, 0.0);
        forest(&mut life, 0.05);
        life.run_fire(&mut fire, 24.0, 4.0).unwrap();
        assert!(fire.burnt_km2 > 0.0);
    }

    #[test]
    fn a_fire_loses_no_carbon_and_moves_on_downwind() {
        let mut life = island();
        let cell = forest(&mut life, 0.02);
        let area = life.domain.cell_area_m2(DomainLevel::Medium);
        let carbon = |life: &IslandLife| {
            let soil: f64 = life
                .ecology
                .soil
                .as_ref()
                .unwrap()
                .pools
                .iter()
                .flatten()
                .sum();
            (life.ecology.biomass_kgc_m2.data().iter().sum::<f64>()
                + life.ecology.herbivore_kgc_m2.data().iter().sum::<f64>()
                + soil)
                * area
        };
        let before = (
            *life.ecology.biomass_kgc_m2.get(cell.0, cell.1),
            carbon(&life),
        );
        let animals = *life.ecology.herbivore_kgc_m2.get(cell.0, cell.1);
        assert!(animals > 0.0);
        let mut fire = lit(cell);
        for _ in 0..40 {
            life.run_fire(&mut fire, 24.0, area / 1.0e6).unwrap();
            if fire.cell != cell {
                break;
            }
        }
        assert_ne!(fire.cell, cell, "it burnt {} km2", fire.burnt_km2);
        // Half of the forest it burnt over is gone, and the rest stands.
        let left = life.ecology.biomass_kgc_m2.get(cell.0, cell.1) / before.0;
        assert!((left - 0.5).abs() < 1e-9, "{left}");
        // Three in a hundred of the animals died in it (Jolly et al. 2022).
        let alive = life.ecology.herbivore_kgc_m2.get(cell.0, cell.1) / animals;
        assert!((alive - 0.97).abs() < 1e-9, "{alive}");
        let smoke = before.1 - carbon(&life);
        assert!(smoke > 0.0);
        assert!((smoke / life.wildfires.smoke_kgc - 1.0).abs() < 1e-3);
    }

    #[test]
    fn whoever_is_out_in_a_fire_gets_out_of_it() {
        use crate::humans::emotion::Feeling;
        let mut life = island();
        life.advance(12 * 3_600).unwrap();
        let cell = forest(&mut life, 0.02);
        let id = life
            .townsfolk
            .iter()
            .find(|id| {
                let h = life.humans.registry.get_human(id).unwrap();
                h.development.age_years >= 18.0
            })
            .unwrap()
            .clone();
        let at = |life: &IslandLife| {
            let h = life.humans.registry.get_human(&id).unwrap();
            (h.position.row as usize, h.position.col as usize)
        };
        life.actions.cancel_for(&id);
        life.foraging.remove(&id);
        life.water_trips.remove(&id);
        life.walk_to(&id, at(&life), cell).unwrap();
        life.wildfires.burning.push(lit(cell));
        let h = life.humans.registry.get_human_mut(&id).unwrap();
        h.circadian.asleep = false;
        life.flee_the_fires().unwrap();
        assert!(!life.foraging.contains_key(&id), "they do not walk into it");

        let h = life.humans.registry.get_human_mut(&id).unwrap();
        h.set_runtime_position(crate::humans::GridPosition::new(
            cell.0 as i32,
            cell.1 as i32,
        ));
        life.flee_the_fires().unwrap();
        let to = life.foraging[&id].cell;
        assert!(to != cell && Some(to) != life.downwind_of(cell));
        let h = life.humans.registry.get_human(&id).unwrap();
        assert!(h.emotion.stirred(Feeling::Fear) > 0.3);
        life.flee_the_fires().unwrap();
        assert_eq!(life.foraging[&id].cell, to, "they keep to it");
        let mut minutes = 0;
        while at(&life) == cell {
            assert!(minutes < 180, "still in it after {minutes} minutes");
            let h = life.humans.registry.get_human_mut(&id).unwrap();
            h.circadian.asleep = false;
            life.advance(60).unwrap();
            minutes += 1;
        }
        assert!(!life.wildfires.burns_at(at(&life)), "out of it");
        println!("out in {minutes} minutes");
    }

    #[test]
    fn a_saved_island_goes_on_burning_the_same() {
        let mut life = island();
        let cell = forest(&mut life, 0.02);
        let quiet = life.state_digest();
        life.wildfires.burning.push(lit(cell));
        assert!(life.wildfires.burns_at(cell));
        assert_ne!(life.state_digest(), quiet);
        let json = serde_json::to_string(&life.snapshot()).unwrap();
        let mut again = IslandLife::restore(canon(), serde_json::from_str(&json).unwrap()).unwrap();
        for _ in 0..4 {
            life.advance(6 * 3_600).unwrap();
            again.advance(6 * 3_600).unwrap();
        }
        assert_eq!(life.state_digest(), again.state_digest());
    }

    /// Sixteen thousand strikes over the real island, each left to burn out in
    /// the weather of one moment.
    #[test]
    #[ignore = "slow: lays out the whole island"]
    fn slow_what_lightning_burns_on_the_whole_island() {
        let repo = |p: &str| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(p)
        };
        let mut scenario =
            mk_island::IslandScenario::load(&repo("fixtures/island/default_scenario.json"))
                .unwrap();
        scenario.canon_path = repo("fixtures/island/canon.json");
        let mut life = IslandLife::bootstrap(scenario, canon()).unwrap();
        life.advance(2 * 86_400).unwrap();
        let area = life.domain.cell_area_m2(DomainLevel::Medium) / 1.0e6;
        let (rows, cols) = (
            life.domain.rows(DomainLevel::Medium),
            life.domain.cols(DomainLevel::Medium),
        );
        let mut land: Vec<Cell> = (0..rows * cols)
            .map(|i| (i / cols, i % cols))
            .filter(|cell| !life.ecology.biome_grid.get(cell.0, cell.1).is_aquatic())
            .collect();
        let land_km2 = land.len() as f64 * area;
        let wet: Vec<f64> = land
            .iter()
            .map(|c| {
                life.physical
                    .hydrology
                    .soil_water
                    .get(c.0, c.1)
                    .moisture_fraction
            })
            .collect();
        let under = |x: f64| wet.iter().filter(|w| **w < x).count() as f64 / wet.len() as f64;
        land = land.into_iter().step_by(4).collect();
        let (mut took, mut sizes) = (0, Vec::new());
        for (n, cell) in land.iter().enumerate() {
            let u = ((n as f64 + 0.5) * 0.618_033_988_75).fract();
            life.wildfires.burning.clear();
            life.light(*cell, true, u);
            let Some(mut fire) = life.wildfires.burning.pop() else {
                continue;
            };
            took += 1;
            let mut go = ((n as f64 + 0.5) * 0.754_877_666_25).fract();
            let still = life.wildfire_model.goes_on(6.0);
            while life.run_fire(&mut fire, 6.0, area).unwrap() && go < still {
                go /= still;
            }
            sizes.push(fire.burnt_km2);
        }
        let mean = sizes.iter().sum::<f64>() / land.len() as f64;
        let a_year = mean * life.wildfire_model.lightning_per_km2_yr * land_km2;
        sizes.sort_by(f64::total_cmp);
        println!(
            "{} strikes, {took} took; mean {mean:.3} km2, median {:.3}, largest {:.1}; \
             soil under 0.3 full on {:.2} and under 0.5 on {:.2} of the land; \
             the island burns once in {:.0} years",
            land.len(),
            sizes[sizes.len() / 2],
            sizes[sizes.len() - 1],
            under(0.3),
            under(0.5),
            land_km2 / a_year
        );
        // Nobody fights these, so they grow past the 0.14 km2 of New Zealand's
        // fires on conservation land (Perry et al. 2014); most still go
        // nowhere, and the land seldom burns (D90).
        assert!(took * 2 > land.len());
        assert!((0.14..14.0).contains(&mean), "{mean}");
        assert!(land_km2 / a_year > 1_000.0);
    }
}
