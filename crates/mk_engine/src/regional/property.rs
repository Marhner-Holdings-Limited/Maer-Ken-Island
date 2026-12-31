//! Placing the founders' estate on the island (Phase 3 Task 4).
//!
//! Upstream scores every land cell for the founders' home from the
//! year-round climate: a comfortable temperature, a small seasonal swing
//! (from the canon's obliquity), adequate rain, and a mild penalty for
//! height. The island does the same over its medium cells, with the extra
//! constraints the island needs: the estate is a 2 × 2 block of medium cells
//! (the 4 km high-detail patch), all dry, non-volcanic, not a lake or river,
//! with a perennial river within 1 km of the block (the estate's water)
//! that can run the estate's micro-hydro plant (Phase 4b): a site on it,
//! powerhouse beside the block, takes the plant's design flow at the firm
//! flow and leaves the river its environmental flow
//! ([`super::industry::hydro_sites`]). The same river is searched for a
//! town-sized plant's site too.
//!
//! The founders' inventory is instantiated by upstream
//! `PropertySystem::new(Some(location))`; nothing is copied.

use mk_core::biomes::BiomeType;
use mk_core::canon::CanonLocked;
use mk_island::{DomainLevel, EstatePatchConfig, IslandDomain, LocalPatchSpec};
use serde::{Deserialize, Serialize};

use super::ecology::{cell_climate, RegionalEcologyState};
use super::estate_layout::{layout_estate, EstateLayout, EstateLayoutError};
use super::industry::hydro_sites::{
    site_for_powerhouse, site_on_same_river, HydroSite, ESTATE_HYDRO_KW, TOWN_HYDRO_KW,
};
use super::physical::RegionalPhysicalState;
use crate::climate::seasonal_temperature_amplitude;
use crate::organisms::property::{PropertySystem, StarterProperty};

/// Annual-mean temperature (K) the scoring prefers, as upstream's
/// `ESTATE_IDEAL_TEMP_K`.
const IDEAL_TEMPERATURE_K: f64 = 288.0;
/// Reach (m) from the block to a river cell's centre.
const RIVER_REACH_M: f64 = 1_000.0;
/// Sites tried, best first, before giving up.
const MAX_SITES_TRIED: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub enum EstatePatchError {
    /// `extent_m` must be twice the medium cell size.
    ExtentIsNotTwoMediumCells {
        extent_m: f64,
        two_cells_m: f64,
    },
    /// The block runs off the domain.
    BlockOutsideDomain,
    Patch(String),
}

impl std::fmt::Display for EstatePatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ExtentIsNotTwoMediumCells {
                extent_m,
                two_cells_m,
            } => write!(f, "estate patch extent {extent_m} m is not {two_cells_m} m"),
            Self::BlockOutsideDomain => write!(f, "the estate block lies outside the domain"),
            Self::Patch(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for EstatePatchError {}

#[derive(Debug, Clone, PartialEq)]
pub enum PlaceEstateError {
    /// No medium-cell block qualifies.
    NoEstateSite,
    /// Blocks qualify, but none has a river beside it that can run the
    /// estate's micro-hydro plant.
    NoHydroSite,
    Patch(EstatePatchError),
    Layout(EstateLayoutError),
}

impl std::fmt::Display for PlaceEstateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoEstateSite => {
                write!(f, "the island has no valid site for the founders' estate")
            }
            Self::NoHydroSite => write!(
                f,
                "no estate site has a river beside it that can run a {ESTATE_HYDRO_KW} kW \
                 micro-hydro plant"
            ),
            Self::Patch(e) => write!(f, "{e}"),
            Self::Layout(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for PlaceEstateError {}

/// The 2 × 2 medium-cell block whose south-west cell is `cell`, as the
/// high-detail patch. `config.extent_m` must be twice the medium cell size.
pub fn estate_patch_spec(
    domain: &IslandDomain,
    cell: (usize, usize),
    config: &EstatePatchConfig,
) -> Result<LocalPatchSpec, EstatePatchError> {
    let medium = DomainLevel::Medium;
    let size = domain.cell_size_m(medium);
    if (config.extent_m - 2.0 * size).abs() > 1e-9 {
        return Err(EstatePatchError::ExtentIsNotTwoMediumCells {
            extent_m: config.extent_m,
            two_cells_m: 2.0 * size,
        });
    }
    let (row, col) = cell;
    if row + 1 >= domain.rows(medium) || col + 1 >= domain.cols(medium) {
        return Err(EstatePatchError::BlockOutsideDomain);
    }
    // The block's centre is the shared corner of its four cells.
    domain
        .local_patch(
            (col + 1) as f64 * size,
            (row + 1) as f64 * size,
            config.extent_m,
            config.cell_size_m,
        )
        .map_err(|e| EstatePatchError::Patch(e.to_string()))
}

/// Upstream's founders' property at `location`, with every building, room,
/// vehicle, tool, computer and account upstream defines.
pub fn bootstrap_regional_property(location: (usize, usize)) -> PropertySystem {
    PropertySystem::new(Some(location))
}

/// A cell the estate may stand on: dry, not a lake or river, not volcanic,
/// not ice or bare alpine ground.
fn standable(
    physical: &RegionalPhysicalState,
    ecology: &RegionalEcologyState,
    row: usize,
    col: usize,
) -> bool {
    *physical.geophysics.elevation_m.get(row, col) > 0.0
        && physical.flow_network().lake_depth_m(row, col) == 0.0
        && !matches!(
            ecology.biome_grid.get(row, col),
            BiomeType::Volcanic
                | BiomeType::Alpine
                | BiomeType::IceSheet
                | BiomeType::River
                | BiomeType::Wetland
                | BiomeType::CoastalWaters
        )
}

/// Perennial river cells in the ring around the 2 x 2 block at
/// `(row, col)` within [`RIVER_REACH_M`] of its footprint (adjacent cells'
/// centres are 1 km away), nearest first.
fn river_cells_near(
    physical: &RegionalPhysicalState,
    domain: &IslandDomain,
    (row, col): (usize, usize),
) -> Vec<(usize, usize)> {
    let medium = DomainLevel::Medium;
    let (rows, cols) = (domain.rows(medium), domain.cols(medium));
    let block = [
        (row, col),
        (row, col + 1),
        (row + 1, col),
        (row + 1, col + 1),
    ];
    let (bx, by) = domain.cell_center_m(medium, row, col);
    let size = domain.cell_size_m(medium);
    let mut near: Vec<(f64, (usize, usize))> = (row.saturating_sub(1)..=(row + 2).min(rows - 1))
        .flat_map(|r| (col.saturating_sub(1)..=(col + 2).min(cols - 1)).map(move |c| (r, c)))
        .filter(|cell| !block.contains(cell))
        .filter_map(|(r, c)| {
            let (x, y) = domain.cell_center_m(medium, r, c);
            // Distance from the block's footprint to the cell centre.
            let dx = (x - (bx + 0.5 * size)).abs() - size;
            let dy = (y - (by + 0.5 * size)).abs() - size;
            let d = dx.max(0.0).hypot(dy.max(0.0));
            (d <= RIVER_REACH_M + 1e-9 && physical.river_flows.get(r * cols + c).is_some())
                .then_some((d, (r, c)))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    near.into_iter().map(|(_, cell)| cell).collect()
}

/// The estate's micro-hydro: its own plant and, on the same river, a site
/// for the town's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EstateHydro {
    pub estate: HydroSite,
    /// `None` where the river has no reach that supports a town-sized
    /// plant.
    pub town: Option<HydroSite>,
}

/// The estate's micro-hydro site for the block at `(row, col)`: of the
/// river cells beside it, the powerhouse whose site needs the shortest
/// penstock; `None` if no river beside the block supports the plant.
pub fn estate_hydro_site(
    physical: &RegionalPhysicalState,
    domain: &IslandDomain,
    block: (usize, usize),
) -> Option<EstateHydro> {
    let estate = river_cells_near(physical, domain, block)
        .into_iter()
        .filter_map(|cell| site_for_powerhouse(physical, domain, cell, ESTATE_HYDRO_KW))
        .min_by(|a, b| {
            a.penstock_length_m
                .total_cmp(&b.penstock_length_m)
                .then(a.powerhouse_cell.cmp(&b.powerhouse_cell))
        })?;
    let town = site_on_same_river(physical, domain, &estate, TOWN_HYDRO_KW);
    Some(EstateHydro { estate, town })
}

/// The four medium cells of the founders' 2 x 2 block at `estate`.
pub fn estate_block((row, col): (usize, usize)) -> [(usize, usize); 4] {
    [
        (row, col),
        (row, col + 1),
        (row + 1, col),
        (row + 1, col + 1),
    ]
}

/// The founders' land: their block and the nearest dry ground joined to it,
/// until it covers `area_m2` to the nearest cell. The town's cell is not
/// theirs to farm. Nearest is to the block's centre; ties go to the lower
/// row, then column.
pub fn estate_land(
    physical: &RegionalPhysicalState,
    ecology: &RegionalEcologyState,
    domain: &IslandDomain,
    estate: (usize, usize),
    town: Option<(usize, usize)>,
    area_m2: f64,
) -> Vec<(usize, usize)> {
    let medium = DomainLevel::Medium;
    let (rows, cols) = (domain.rows(medium), domain.cols(medium));
    let cells = (area_m2 / domain.cell_area_m2(medium)).round() as usize;
    let mut land = estate_block(estate).to_vec();
    // Twice the distance from the block's centre, so that it stays whole.
    let away = |(r, c): (usize, usize)| {
        (2 * r).abs_diff(2 * estate.0 + 1).pow(2) + (2 * c).abs_diff(2 * estate.1 + 1).pow(2)
    };
    while land.len() < cells {
        let next = land
            .iter()
            .flat_map(|&(r, c)| {
                [
                    (r.wrapping_sub(1), c),
                    (r + 1, c),
                    (r, c.wrapping_sub(1)),
                    (r, c + 1),
                ]
            })
            .filter(|&(r, c)| r < rows && c < cols)
            .filter(|cell| Some(*cell) != town && !land.contains(cell))
            .filter(|&(r, c)| standable(physical, ecology, r, c))
            .min_by_key(|cell| (away(*cell), *cell));
        let Some(next) = next else {
            break;
        };
        land.push(next);
    }
    land
}

/// Where the town stands (Task 8; owner, 2026-12-31): at the edge of the
/// founders' land, on the dry medium cell nearest the 2 x 2 block at
/// `estate`. Where several border it, the one nearest the town hydro
/// plant's powerhouse, then the lower row and column. `None` when the river
/// has no town-sized plant or the island no such cell.
pub fn town_site(
    physical: &RegionalPhysicalState,
    ecology: &RegionalEcologyState,
    domain: &IslandDomain,
    hydro: &EstateHydro,
    estate: (usize, usize),
) -> Option<(usize, usize)> {
    let medium = DomainLevel::Medium;
    let (pr, pc) = hydro.town.as_ref()?.powerhouse_cell;
    let block = estate_block(estate);
    // Cells between it and the block, by the ground walked.
    let from_estate = |r: usize, c: usize| {
        block
            .iter()
            .map(|&(er, ec)| r.abs_diff(er) + c.abs_diff(ec))
            .min()
            .unwrap_or(usize::MAX)
    };
    (0..domain.rows(medium))
        .flat_map(|r| (0..domain.cols(medium)).map(move |c| (r, c)))
        .filter(|cell| !block.contains(cell) && standable(physical, ecology, cell.0, cell.1))
        .min_by_key(|&(r, c)| {
            (
                from_estate(r, c),
                r.abs_diff(pr).pow(2) + c.abs_diff(pc).pow(2),
                r,
                c,
            )
        })
}

/// Every qualifying block, best first: `(score, row, col)` of the block's
/// south-west cell. Ties break on the lowest `(row, col)`.
pub fn ranked_estate_sites(
    canon: &CanonLocked,
    physical: &RegionalPhysicalState,
    ecology: &RegionalEcologyState,
    domain: &IslandDomain,
) -> Vec<(f64, usize, usize)> {
    let medium = DomainLevel::Medium;
    let (rows, cols) = (domain.rows(medium), domain.cols(medium));
    let max_rain = physical
        .climatology
        .precipitation_mm_day
        .iter()
        .copied()
        .fold(0.0_f64, f64::max);
    let obliquity = canon.obliquity_deg.to_radians();
    let elevation = &physical.geophysics.elevation_m;

    let mut sites = Vec::new();
    for row in 0..rows.saturating_sub(1) {
        for col in 0..cols.saturating_sub(1) {
            let block = [
                (row, col),
                (row, col + 1),
                (row + 1, col),
                (row + 1, col + 1),
            ];
            if !block
                .iter()
                .all(|&(r, c)| standable(physical, ecology, r, c))
            {
                continue;
            }
            // A perennial river within reach of the block.
            let river_near = !river_cells_near(physical, domain, (row, col)).is_empty();
            if !river_near {
                continue;
            }
            let (mut temp, mut rain, mut height) = (0.0, 0.0, 0.0);
            for &(r, c) in &block {
                let (t, p) = cell_climate(domain, physical, r, c);
                temp += t / 4.0;
                rain += p / 4.0;
                height += elevation.get(r, c) / 4.0;
            }
            let lat = domain.latitude_rad_for_row(medium, row);
            let temperature_comfort =
                1.0 - ((temp - IDEAL_TEMPERATURE_K).abs() / 25.0).clamp(0.0, 1.0);
            let season_comfort =
                1.0 - (seasonal_temperature_amplitude(obliquity, lat) / 15.0).clamp(0.0, 1.0);
            let wet = if max_rain > 0.0 {
                (rain / max_rain).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let penalty = (height / 2_000.0).clamp(0.0, 1.0);
            let score =
                0.45 * temperature_comfort + 0.35 * season_comfort + 0.20 * wet - 0.25 * penalty;
            sites.push((score, row, col));
        }
    }
    sites.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    sites
}

/// The best-scoring estate site (south-west medium cell of the block), or
/// `None` when no block qualifies (an all-ocean island).
pub fn choose_regional_estate_location(
    canon: &CanonLocked,
    physical: &RegionalPhysicalState,
    ecology: &RegionalEcologyState,
    domain: &IslandDomain,
) -> Option<(usize, usize)> {
    ranked_estate_sites(canon, physical, ecology, domain)
        .into_iter()
        .map(|(_, row, col)| (row, col))
        .find(|&block| estate_hydro_site(physical, domain, block).is_some())
}

/// The founders' estate placed and laid out.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlacedEstate {
    pub location: (usize, usize),
    pub patch: LocalPatchSpec,
    pub property: PropertySystem,
    pub layout: EstateLayout,
    /// The estate's micro-hydro site. `None` only in an estate placed
    /// before Phase 4b chose one.
    #[serde(default)]
    pub hydro: Option<EstateHydro>,
    /// All the founders' land, the block first ([`estate_land`]).
    #[serde(default)]
    pub land: Vec<(usize, usize)>,
}

/// Choose the best site where the buildings also fit on the patch's
/// buildable ground, then lay the estate out.
pub fn place_regional_estate(
    canon: &CanonLocked,
    physical: &RegionalPhysicalState,
    ecology: &RegionalEcologyState,
    domain: &IslandDomain,
    config: &EstatePatchConfig,
    seed: [u8; 32],
) -> Result<PlacedEstate, PlaceEstateError> {
    let sites = ranked_estate_sites(canon, physical, ecology, domain);
    if sites.is_empty() {
        return Err(PlaceEstateError::NoEstateSite);
    }
    let mut last = PlaceEstateError::NoHydroSite;
    let mut tried = 0;
    for &(_, row, col) in &sites {
        if tried == MAX_SITES_TRIED {
            break;
        }
        let Some(hydro) = estate_hydro_site(physical, domain, (row, col)) else {
            continue;
        };
        tried += 1;
        let patch =
            estate_patch_spec(domain, (row, col), config).map_err(PlaceEstateError::Patch)?;
        let property = bootstrap_regional_property((row, col));
        let founders: &StarterProperty = property
            .properties
            .iter()
            .find(|p| p.owner_agent_ids.iter().any(|id| id == "Gem-D"))
            .expect("the founders' estate exists when a location is given");
        match layout_estate(founders, physical, domain, &patch, seed) {
            Ok(layout) => {
                return Ok(PlacedEstate {
                    location: (row, col),
                    patch,
                    property,
                    layout,
                    hydro: Some(hydro),
                    land: Vec::new(),
                })
            }
            Err(e) => last = PlaceEstateError::Layout(e),
        }
    }
    Err(last)
}
