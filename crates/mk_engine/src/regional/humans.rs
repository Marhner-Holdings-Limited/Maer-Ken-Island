//! Canonical humans on the island (Phase 3 Task 8).
//!
//! The human cognition, biology and behaviour code is not forked: this is
//! an adapter. It builds Gem-D and Gem-K through upstream's constructors,
//! starts each in their own bedroom of the laid-out estate, and runs
//! upstream `HumanSystem::step_on` over the island's medium
//! [`GridTopology`] with an observation built from the island's own data
//! (coarse climate and diurnal cycle, medium hydrology, ecology NPP, the
//! estate's buildings) through the shared `humans::observation` helpers.
//!
//! Humans inside the estate patch have a metric position and a space in a
//! side-table; walking out of the patch removes the entry and they move on
//! medium cells (no east/west wrap). Inside the patch, movement between
//! spaces follows [`EstateLayout::route`].
//!
//! **Computer access** is upstream's gate (a ComputerRoom building and a
//! matching `NetworkAccount`) *and* the human standing in the House's
//! computer room *and* the estate able to supply power (Task 4b).

use std::collections::BTreeMap;

use mk_core::grid::Grid2;
use mk_core::rng::RngRegistry;
use serde::{Deserialize, Serialize};

use super::ecology::RegionalEcologyState;
use super::energy::{EstateEnergy, ROOM_LIGHT_LUX};
use super::estate_layout::{EstateLayout, Space, SpaceKind};
use super::levels::sample_coarse_at_medium;
use super::physical::RegionalPhysicalState;
use crate::agents::{AgentWorldObservation, GridPosition};
use crate::humans::observation::{
    biome_shelter_quality, build_observation, property_grants_computer, ObservationFacts,
};
use crate::humans::sunshine::Sunshine;
use crate::humans::warmth::{Air, WIND_AT_BODY_HEIGHT};
use crate::humans::HumanSystem;
use crate::organisms::property::{PropertyBuildingKind, PropertySystem, StarterProperty};
use crate::perception::{
    daylight_fraction_of_peak, peak_insolation, Occupancy, FORAGE_HALF_SATURATION_NPP_KGC_M2_YR,
    KELVIN_TO_CELSIUS_OFFSET, PRECIPITATION_HALF_SATURATION_MM_DAY, RUNOFF_HALF_SATURATION_MM_DAY,
    SURFACE_WATER_HALF_SATURATION_MM,
};
use crate::resource_economy::ResourceEconomyState;
use crate::topology::GridTopology;
use mk_island::{DomainLevel, IslandDomain};

#[derive(Debug, Clone, PartialEq)]
pub enum RegionalHumanError {
    /// A founder has no bedroom in the layout.
    NoBedroom(String),
    /// The property has no founders' estate.
    NoFoundersEstate,
    NoSuchHuman(String),
    /// The human is not inside the estate patch.
    NotInEstate(String),
    /// No door path to the space.
    Unreachable(String),
    /// Upstream could not sample a newcomer (their id, why).
    Spawn(String, String),
}

impl std::fmt::Display for RegionalHumanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoBedroom(who) => write!(f, "{who} has no bedroom in the estate layout"),
            Self::NoFoundersEstate => write!(f, "the property has no founders' estate"),
            Self::NoSuchHuman(who) => write!(f, "no human {who}"),
            Self::NotInEstate(who) => write!(f, "{who} is not in the estate"),
            Self::Unreachable(who) => write!(f, "no route for {who}"),
            Self::Spawn(who, why) => write!(f, "could not sample {who}: {why}"),
        }
    }
}

impl std::error::Error for RegionalHumanError {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EstatePosition {
    pub space: Space,
    pub position_m: (f64, f64),
}

/// Where each human inside the estate patch stands, by agent id. Humans
/// outside the patch have no entry.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HumanEstatePositions(pub BTreeMap<String, EstatePosition>);

/// What the observation reads about the estate and the island.
pub struct RegionalHumanContext<'a> {
    pub property: &'a PropertySystem,
    pub layout: &'a EstateLayout,
    pub physical: &'a RegionalPhysicalState,
    pub ecology: &'a RegionalEcologyState,
    pub energy: &'a EstateEnergy,
    pub domain: &'a IslandDomain,
    /// Solar output available now (kW), for the power gate.
    pub solar_kw: f64,
    /// A real bridge to the outside, when one is attached.
    ///
    /// `None` is the ordinary case and the only one a replay ever sees.
    /// With one attached, a human at their own machine in a powered
    /// computer room may search the web or send an email for real --
    /// which means the island stops being reproducible, deliberately, and
    /// is why this is opt-in and why `replay`/`inspect` never attach it.
    pub computer_bridge: Option<&'a dyn crate::humans::computer_bridge::ComputerBridge>,
    /// Those with a job they could go and work at now, by agent id.
    pub jobs: &'a BTreeMap<String, OpenJob>,
    /// The cell each of those with a home in the town, or a cottage on the
    /// estate, lives on.
    pub town_homes: Option<&'a BTreeMap<String, (usize, usize)>>,
    /// Those at rest, asleep or at the table, who are indoors if they have a
    /// home where they are.
    pub settled: &'a std::collections::BTreeSet<String>,
    /// Set where the island feeds bodies what people have really eaten: what
    /// there is to eat, which is then what they see.
    pub counted_food: Option<CountedFood<'a>>,
    /// The rooms that are heated now.
    pub heating: Heating<'a>,
    /// The fires burning in the wild.
    pub wildfires: &'a super::wildfire::Wildfires,
    pub canon: &'a mk_core::canon::CanonLocked,
    /// What walking costs (MET) those with a small child in their arms.
    pub laden: &'a BTreeMap<String, f64>,
    /// The roofs people have built for themselves.
    pub roofs: &'a super::own_roof::Roofs,
    /// Which work draws those who have more than one kind to choose from.
    pub work_pull: &'a BTreeMap<String, super::choice::WorkPull>,
}

/// The rooms that are heated now.
#[derive(Debug, Clone, Copy, Default)]
pub struct Heating<'a> {
    /// How warm the fire keeps the founders' lounge (°C), while it is lit.
    pub lounge_c: Option<f64>,
    /// How warm the town's homes with a fire lit are (°C), and who lives in
    /// them.
    pub town: Option<(f64, &'a std::collections::BTreeSet<String>)>,
    /// Who lives in a town home with power for its lamps.
    pub town_lit: Option<&'a std::collections::BTreeSet<String>>,
}

/// The room in the founders' house with the log burner in it.
pub(crate) const FIRE_ROOM: &str = "Lounge";

/// What there really is to eat on the island.
#[derive(Debug, Clone, Copy)]
pub struct CountedFood<'a> {
    /// The estate's corner cell, while its pantry has food in it. The house
    /// covers that cell and the next each way.
    pub pantry: Option<(usize, usize)>,
    /// Those whose pantry it is not.
    pub townsfolk: &'a std::collections::BTreeSet<String>,
    /// Those with food in their household's larder or the money for what the
    /// farm's stall has, and the cell each lives on.
    pub provided: &'a BTreeMap<String, (usize, usize)>,
    /// Those in the middle of a meal.
    pub at_a_meal: &'a std::collections::BTreeSet<String>,
    /// How hungry the friend is whom each of these could feed.
    pub hungry_friends: &'a std::collections::BTreeMap<String, f64>,
}

impl CountedFood<'_> {
    /// How easily `agent_id` gets food at `cell`, whose greenery alone would
    /// give `abundance`: plenty at their own pantry or larder, or where they
    /// can buy it, and none where nothing
    /// that can be eaten is left, however green it is.
    fn access(
        &self,
        ecology: &RegionalEcologyState,
        agent_id: &str,
        cell: (usize, usize),
        abundance: f64,
    ) -> f64 {
        let in_house = self.pantry.is_some_and(|(row, col)| {
            (row..=row + 1).contains(&cell.0) && (col..=col + 1).contains(&cell.1)
        });
        let townsperson = self.townsfolk.contains(agent_id);
        if (in_house && !townsperson) || (townsperson && self.provided.get(agent_id) == Some(&cell))
        {
            1.0
        } else if ecology.edible_kgc_m2(cell) > 0.0 {
            abundance.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// A job someone holds, with hours left to work.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpenJob {
    /// How far the wage answers their want of money, 0 to 1.
    pub wage_need: f64,
    /// Where the work is (medium row, col).
    pub workplace: (usize, usize),
}

/// Minimum average daylight factors of BS 8206-2:2008 (daylighting code
/// of practice): the fraction of outdoor daylight a room's windows admit
/// (`fixtures/reference/labour`, `room_daylight_factor`). They are the
/// standard's recommended minimums for a dwelling, which an ordinary house
/// meets or exceeds.
pub const BEDROOM_DAYLIGHT_FACTOR: f64 = 0.01;
pub const LIVING_ROOM_DAYLIGHT_FACTOR: f64 = 0.015;
pub const KITCHEN_DAYLIGHT_FACTOR: f64 = 0.02;

/// The daylight factor of a house space from its label: bedrooms and the
/// kitchen have their own figures, and every other room -- lounge,
/// bathroom, computer room, hall -- the living-room one.
pub fn room_daylight_factor(label: &str) -> f64 {
    if label.contains("Bedroom") {
        BEDROOM_DAYLIGHT_FACTOR
    } else if label == "Kitchen" {
        KITCHEN_DAYLIGHT_FACTOR
    } else {
        LIVING_ROOM_DAYLIGHT_FACTOR
    }
}

fn founders_estate(property: &PropertySystem) -> Option<&StarterProperty> {
    property
        .properties
        .iter()
        .find(|p| p.owner_agent_ids.iter().any(|id| id == "Gem-D"))
}

pub(crate) fn medium_cell_of(domain: &IslandDomain, position_m: (f64, f64)) -> GridPosition {
    let size = domain.cell_size_m(DomainLevel::Medium);
    GridPosition::new(
        (position_m.1 / size).floor() as i32,
        (position_m.0 / size).floor() as i32,
    )
}

fn centre(rect: &super::estate_layout::Rect) -> (f64, f64) {
    (0.5 * (rect.x0 + rect.x1), 0.5 * (rect.y0 + rect.y1))
}

/// Gem-D and Gem-K from upstream's constructors, each in their own bedroom.
pub fn bootstrap_regional_humans(
    property: &PropertySystem,
    layout: &EstateLayout,
    domain: &IslandDomain,
) -> Result<(HumanSystem, HumanEstatePositions), RegionalHumanError> {
    let estate = founders_estate(property).ok_or(RegionalHumanError::NoFoundersEstate)?;
    let mut humans = HumanSystem::new();
    humans
        .registry
        .seed_founders()
        .map_err(|_| RegionalHumanError::NoFoundersEstate)?;
    // They come to the island as a couple who know each other well.
    humans.spend_time_together("Gem-D", "Gem-K", crate::humans::bonds::CLOSE_FRIEND_H);
    humans.make_partners("Gem-D", "Gem-K");
    let mut positions = HumanEstatePositions::default();
    for agent in &estate.owner_agent_ids {
        let label = format!("{agent}'s Bedroom");
        let room = layout
            .spaces
            .iter()
            .find(|s| s.label == label)
            .ok_or_else(|| RegionalHumanError::NoBedroom(agent.clone()))?;
        let at = centre(&room.rect_m);
        if let Some(h) = humans.registry.get_human_mut(agent) {
            h.set_runtime_position(medium_cell_of(domain, at));
        }
        positions.0.insert(
            agent.clone(),
            EstatePosition {
                space: Space::Inside(room.id),
                position_m: at,
            },
        );
    }
    Ok((humans, positions))
}

/// One person arriving to live in the town (Task 8): who, their sex and
/// their age on arrival.
#[derive(Debug, Clone, PartialEq)]
pub struct Newcomer {
    pub agent_id: String,
    pub sex: mk_core::human::BiologicalSex,
    pub age_years: f64,
}

/// Settle `newcomers` in the town at medium cell `town` (row, col): each
/// is sampled whole through upstream's spawn (genome, temperament and
/// drives drawn from the scenario's streams, keyed by their id, so the
/// same scenario settles the same people), born `age_years` before `now`
/// in the town, and stands on the town's cell. The town lies outside the
/// estate patch, so they get no estate position. Someone already living
/// is left as they are.
pub fn settle_in_town(
    humans: &mut HumanSystem,
    rng: &RngRegistry,
    tick: u64,
    now: chrono::DateTime<chrono::Utc>,
    birthplace: mk_core::human::astrology::GeoCoordinates,
    town: (usize, usize),
    newcomers: &[Newcomer],
) -> Result<(), RegionalHumanError> {
    for person in newcomers {
        if humans.registry.get_human(&person.agent_id).is_some() {
            continue;
        }
        let born = now - chrono::Duration::seconds((person.age_years * YEAR_S) as i64);
        let mut human = crate::humans::spawn::build_spawned_human(
            rng,
            tick,
            person.agent_id.clone(),
            person.sex,
            born,
            birthplace,
            person.age_years,
            None,
        )
        .map_err(|e| RegionalHumanError::Spawn(person.agent_id.clone(), e.to_string()))?;
        human.set_runtime_position(GridPosition::new(town.0 as i32, town.1 as i32));
        humans.registry.add_human_no_storage(human);
    }
    Ok(())
}

/// A Julian year in seconds, for birth dates from ages.
const YEAR_S: f64 = 365.25 * 86_400.0;

/// Move a human to a space in the estate, along the door route: returns the
/// route walked. The walk is instantaneous here; Task 3b gives it a time.
pub fn walk_to_space(
    positions: &mut HumanEstatePositions,
    layout: &EstateLayout,
    agent_id: &str,
    target: Space,
) -> Result<Vec<Space>, RegionalHumanError> {
    let from = positions
        .0
        .get(agent_id)
        .ok_or_else(|| RegionalHumanError::NotInEstate(agent_id.into()))?
        .space;
    let route = layout
        .route(from, target)
        .ok_or_else(|| RegionalHumanError::Unreachable(agent_id.into()))?;
    let at = match target {
        Space::Inside(id) => layout
            .spaces
            .iter()
            .find(|s| s.id == id)
            .map(|s| centre(&s.rect_m))
            .ok_or_else(|| RegionalHumanError::Unreachable(agent_id.into()))?,
        Space::Outdoors => {
            let door = layout
                .doors
                .iter()
                .find(|d| d.a == Space::Outdoors || d.b == Space::Outdoors)
                .map_or_else(|| centre(&layout.yard), |d| d.position_m);
            (door.0, door.1 - 1.0)
        }
    };
    positions.0.insert(
        agent_id.into(),
        EstatePosition {
            space: target,
            position_m: at,
        },
    );
    Ok(route)
}

fn saturating(x: f64, half: f64) -> f64 {
    let x = x.max(0.0);
    x / (x + half)
}

/// The island observation of `agent_id` at the medium cell `position`.
pub fn observe(
    ctx: &RegionalHumanContext<'_>,
    positions: &HumanEstatePositions,
    occupancy: &Occupancy,
    tick: u64,
    position: &GridPosition,
    agent_id: &str,
) -> AgentWorldObservation {
    let peak = peak_insolation(&ctx.physical.insolation);
    observe_under(ctx, positions, occupancy, tick, position, agent_id, peak)
}

/// The sunshine over medium `cell`, of which trees shade `canopy`.
fn sunshine_at(ctx: &RegionalHumanContext<'_>, cell: (usize, usize), canopy: f64) -> Sunshine {
    use super::climate;
    let physical = ctx.physical;
    let sample = |grid: &Grid2<f64>| {
        sample_coarse_at_medium(|a, b| *grid.get(a, b), ctx.domain, cell.0, cell.1)
    };
    let above_w_m2 = sample(&physical.insolation.toa_w_m2);
    let orbit = crate::orbit::step_orbit(ctx.canon, physical.sim_time_seconds);
    let straight_w_m2 = ctx.canon.solar_constant_w_m2 / (orbit.r_over_a * orbit.r_over_a);
    let elevation_m = ctx
        .physical
        .geophysics
        .elevation_m
        .get(cell.0, cell.1)
        .max(0.0);
    let through = (climate::CLEAR_SKY_TRANSMITTANCE
        + climate::CLEAR_SKY_TRANSMITTANCE_PER_M * elevation_m)
        .min(1.0);
    Sunshine {
        clear_w_m2: above_w_m2 * through,
        height: above_w_m2 / straight_w_m2,
        cloud: climate::cloud_share(sample(&physical.weather.precipitation)),
        ground_reflects: climate::LAND_ALBEDO,
        shaded: canopy,
    }
}

/// [`observe`], given the [`peak_insolation`] everyone looking this step
/// shares.
fn observe_under(
    ctx: &RegionalHumanContext<'_>,
    positions: &HumanEstatePositions,
    occupancy: &Occupancy,
    tick: u64,
    position: &GridPosition,
    agent_id: &str,
    peak_insolation_w_m2: f64,
) -> AgentWorldObservation {
    let domain = ctx.domain;
    let medium = DomainLevel::Medium;
    let (rows, cols) = (domain.rows(medium), domain.cols(medium));
    let r = position.row.clamp(0, rows as i32 - 1) as usize;
    let c = position.col.clamp(0, cols as i32 - 1) as usize;
    let physical = ctx.physical;
    let coarse = |grid: &Grid2<f64>| sample_coarse_at_medium(|a, b| *grid.get(a, b), domain, r, c);

    let temperature_k =
        coarse(&physical.climate.surface_temperature) + coarse(&physical.diurnal_offset_k);
    let biome = Some(*ctx.ecology.biome_grid.get(r, c));
    let aquatic = biome.is_some_and(|b| b.is_aquatic());
    let hydration = if aquatic {
        0.0
    } else {
        let hydro = &physical.hydrology;
        let rain = coarse(&physical.weather.precipitation);
        let chances = [
            saturating(
                *hydro.surface_water.get(r, c),
                SURFACE_WATER_HALF_SATURATION_MM,
            ),
            saturating(*hydro.runoff.get(r, c), RUNOFF_HALF_SATURATION_MM_DAY),
            saturating(rain, PRECIPITATION_HALF_SATURATION_MM_DAY),
            hydro.soil_water.get(r, c).moisture_fraction.clamp(0.0, 1.0),
        ];
        (1.0 - chances.iter().map(|p| 1.0 - p).product::<f64>()).clamp(0.0, 1.0)
    };
    let npp = ctx.ecology.npp_kgc_m2_yr.get(r, c).max(0.0);
    let abundance = if npp > 0.0 {
        npp / (npp + FORAGE_HALF_SATURATION_NPP_KGC_M2_YR)
    } else {
        0.0
    };

    // Inside the estate, the building around the human shelters them and
    // the computer room is where the computer can be used.
    // Somebody who has just walked off the estate is still down as in the
    // room they left until the end of this step; it does not cover them
    // where they now are, and where they now are is not their home.
    let here = positions.0.get(agent_id).filter(|p| {
        let at = medium_cell_of(ctx.domain, p.position_m);
        (at.row as usize, at.col as usize) == (r, c)
    });
    let building_shelter = here.and_then(|p| match p.space {
        Space::Inside(id) => {
            let space = ctx.layout.spaces.iter().find(|s| s.id == id)?;
            let estate = founders_estate(ctx.property)?;
            estate
                .buildings
                .iter()
                .find(|b| b.id == space.building_id)
                .map(|b| b.kind.shelter_quality())
        }
        Space::Outdoors => None,
    });
    let in_computer_room = here.is_some_and(|p| match p.space {
        Space::Inside(id) => ctx
            .layout
            .spaces
            .iter()
            .any(|s| s.id == id && s.kind == SpaceKind::Room && s.label == "Computer Room"),
        Space::Outdoors => false,
    });
    let gate = founders_estate(ctx.property).is_some_and(|p| property_grants_computer(p, agent_id));
    let powered = ctx.energy.has_stored_supply(ctx.solar_kw);
    // In the house, daylight comes through the windows and a lamp is
    // there after dark while the estate has supply (the hourly energy step
    // switches and charges it); at bedtime the room can be made dark.
    // Elsewhere -- outdoors, and the working buildings with their wide
    // doors -- the light is the day's.
    let house_room = here.and_then(|p| match p.space {
        Space::Inside(id) if ctx.energy.is_wired(id) => {
            ctx.layout.spaces.iter().find(|s| s.id == id)
        }
        _ => None,
    });
    let coarse_r =
        ((domain.cell_center_m(medium, r, c).1) / domain.cell_size_m(DomainLevel::Coarse)) as usize;
    let coarse_c =
        ((domain.cell_center_m(medium, r, c).0) / domain.cell_size_m(DomainLevel::Coarse)) as usize;
    let job = ctx.jobs.get(agent_id);
    // A townsperson on their home's cell can go indoors.
    let town_shelter = if ctx
        .town_homes
        .is_some_and(|homes| homes.get(agent_id) == Some(&(r, c)))
    {
        PropertyBuildingKind::House.shelter_quality()
    } else {
        0.0
    };
    let own_roof = ctx.roofs.over(agent_id, (r, c));
    // At home elsewhere than the founders' house: walls, curtains, and a lamp
    // where the power is on.
    let settled_at_home = ctx.settled.contains(agent_id)
        && (town_shelter > 0.0 || own_roof >= crate::humans::autonomy::SEEK_SATISFIED_ACCESS);
    let lit = if house_room.is_some() {
        powered
    } else {
        settled_at_home
            && town_shelter > 0.0
            && ctx
                .heating
                .town_lit
                .is_some_and(|homes| homes.contains(agent_id))
    };
    let lamp_lux = if lit { ROOM_LIGHT_LUX } else { 0.0 };
    let daylight_factor = match house_room {
        Some(room) => room_daylight_factor(&room.label),
        None if settled_at_home => LIVING_ROOM_DAYLIGHT_FACTOR,
        None => 1.0,
    };
    // The air on them: the weather's, with trees breaking the wind as far as
    // they cover the ground; still under a roof; and warm in a heated room.
    let outdoors_c = temperature_k - KELVIN_TO_CELSIUS_OFFSET;
    let by_the_burner = house_room.is_some_and(|room| room.label == FIRE_ROOM);
    let in_town_home = town_shelter > 0.0;
    let roofed = building_shelter.is_some() || in_town_home || own_roof > 0.0;
    let heated_c = if by_the_burner {
        ctx.heating.lounge_c
    } else {
        ctx.heating
            .town
            .filter(|(_, homes)| in_town_home && homes.contains(agent_id))
            .map(|(c, _)| c)
    };
    let canopy = biome.map_or(0.0, |b| mk_core::biomes::biome_properties(b).canopy_cover);
    let wind_m_s = if roofed {
        0.0
    } else {
        let wind = &physical.weather.wind;
        let east = sample_coarse_at_medium(|a, b| wind.get(a, b).u_east, domain, r, c);
        let north = sample_coarse_at_medium(|a, b| wind.get(a, b).v_north, domain, r, c);
        east.hypot(north) * WIND_AT_BODY_HEIGHT * (1.0 - biome_shelter_quality(biome))
    };
    let temperature_c = heated_c.map_or(outdoors_c, |c| c.max(outdoors_c));
    // Warming a room leaves its vapour as it was, so it is drier.
    let (cr, cc) = super::levels::coarse_of_medium(domain, r, c);
    let humidity = super::weather::relative_humidity_at(
        ctx.canon,
        &physical.weather,
        physical.vapour_remaining.as_ref(),
        temperature_c + KELVIN_TO_CELSIUS_OFFSET,
        cr,
        cc,
    );
    let air = Air {
        temperature_c,
        humidity,
        wind_m_s,
        roofed,
        // A hut is not heated, but there is nowhere warmer for them to go.
        at_the_fire: by_the_burner
            || in_town_home
            || own_roof >= crate::humans::autonomy::SEEK_SATISFIED_ACCESS,
        sun_w_m2: if roofed {
            0.0
        } else {
            sunshine_at(ctx, (r, c), canopy).on_a_body_w_m2()
        },
        // Any tree will do, or the side of a building.
        shade_near: canopy > 0.0
            || here.is_some()
            || ctx
                .town_homes
                .is_some_and(|homes| homes.values().any(|cell| *cell == (r, c))),
    };
    let mut observation = build_observation(&ObservationFacts {
        tick,
        air: Some(air),
        ambient_temperature_c: outdoors_c,
        hydration_access: hydration,
        resource_abundance: abundance,
        shelter_quality: biome_shelter_quality(biome)
            .max(building_shelter.unwrap_or(0.0))
            .max(town_shelter)
            .max(own_roof),
        social_density: occupancy.social_density(*position, true),
        daylight_fraction: daylight_fraction_of_peak(
            &physical.insolation,
            peak_insolation_w_m2,
            coarse_r,
            coarse_c,
        ),
        biome,
        computer_access: gate && in_computer_room && powered,
        // Two separate affordances, and upstream is explicit about why:
        // `computer_access` is this human being at a machine of their own
        // in a powered room, and this is the world having a way out to
        // the internet at all. `Code` needs only the first; a web search
        // or an email needs both.
        computer_bridge_available: if ctx.computer_bridge.is_some() {
            1.0
        } else {
            0.0
        },
        lamp_lux,
        daylight_factor,
        indoors: house_room.is_some() || settled_at_home,
    });
    // Where the ground is on fire a stroll never goes well.
    if ctx.wildfires.burns_at((r, c)) {
        observation.hazard_index = 1.0;
    }
    observation.laden_walking_met = ctx.laden.get(agent_id).copied();
    observation.work_pull = ctx.work_pull.get(agent_id).copied();
    observation.wage_need = job.map_or(0.0, |j| j.wage_need);
    observation.way_to_work = job
        .map(|j| j.workplace)
        .filter(|w| *w != (r, c))
        .map(|w| (w.0 as i32, w.1 as i32));
    if let Some(food) = &ctx.counted_food {
        observation.meals_are_counted = true;
        observation.at_a_meal = food.at_a_meal.contains(agent_id);
        observation.friend_hunger = food.hungry_friends.get(agent_id).copied().unwrap_or(0.0);
        observation.caloric_access = food.access(ctx.ecology, agent_id, (r, c), abundance);
    }
    observation
}

/// Step the humans by `dt_seconds` through upstream's `HumanSystem::step_on`
/// on the island's medium topology, then reconcile the estate side-table:
/// a human whose cell is outside the estate block loses their entry; one
/// who moved to another block cell stands outdoors at its centre.
#[allow(clippy::too_many_arguments)]
pub fn step_regional_humans(
    humans: &mut HumanSystem,
    positions: &mut HumanEstatePositions,
    economy: &mut ResourceEconomyState,
    ctx: &RegionalHumanContext<'_>,
    topology: &GridTopology,
    tick: u64,
    dt_seconds: u64,
    rng: &RngRegistry,
) {
    step_regional_humans_with_decisions(
        humans,
        positions,
        economy,
        ctx,
        topology,
        tick,
        dt_seconds,
        rng,
        |_, _, _| None,
    );
}

/// [`step_regional_humans`] with an optional external cognition-provider hook.
#[allow(clippy::too_many_arguments)]
pub fn step_regional_humans_with_decisions(
    humans: &mut HumanSystem,
    positions: &mut HumanEstatePositions,
    economy: &mut ResourceEconomyState,
    ctx: &RegionalHumanContext<'_>,
    topology: &GridTopology,
    tick: u64,
    dt_seconds: u64,
    rng: &RngRegistry,
    external_decision_for: impl Fn(
        &crate::humans::HumanBeing,
        &AgentWorldObservation,
        u64,
    ) -> Option<crate::agents::AgentAction>,
) {
    if dt_seconds == 0 {
        return;
    }
    let before: BTreeMap<String, GridPosition> = humans
        .registry
        .iter()
        .map(|h| (h.agent_id().to_string(), h.position))
        .collect();
    let peak = peak_insolation(&ctx.physical.insolation);
    let occupancy = Occupancy::new_on(
        topology,
        humans
            .registry
            .iter()
            .filter(|h| matches!(h.profile.status, mk_core::human::HumanStatus::Alive))
            .map(|h| h.position),
    );
    let positions_ro = positions.clone();
    let dt_years = dt_seconds as f64 / (365.25 * 86_400.0);
    humans.step_on_with_decisions(
        dt_years,
        tick,
        rng,
        topology,
        economy,
        &ctx.physical.geophysics.elevation_m,
        |position, agent_id| {
            observe_under(
                ctx,
                &positions_ro,
                &occupancy,
                tick,
                position,
                agent_id,
                peak,
            )
        },
        ctx.computer_bridge,
        external_decision_for,
    );

    let patch = &ctx.layout.patch;
    let size = ctx.domain.cell_size_m(DomainLevel::Medium);
    let (row0, col0) = (
        (patch.origin_y_m / size).round() as i32,
        (patch.origin_x_m / size).round() as i32,
    );
    // Reconcile the estate side-table with where everyone now stands. A
    // human outside the estate block has no estate position. One inside it
    // who is asleep, at bedtime by their own clock, or seeking shelter goes
    // to their own bedroom -- going home to bed, which is what lets the
    // house's curtains and lamps (D23) reach them at all; anyone else in
    // the block stands outdoors at their cell's centre. A human who walked
    // out and came back is let back in: the table used to keep out anyone
    // who had once left it, so after a founder's first walk the house
    // stopped existing for them.
    let mut moves: Vec<(String, GridPosition, EstatePosition)> = Vec::new();
    let mut leaving: Vec<String> = Vec::new();
    for human in humans.registry.iter() {
        let id = human.agent_id();
        let now = human.position;
        let in_block = (row0..row0 + 2).contains(&now.row) && (col0..col0 + 2).contains(&now.col);
        // The dead stand nowhere: without this a body in the block would be
        // put back in the estate (and in their bedroom) every substep.
        let alive = matches!(human.profile.status, mk_core::human::HumanStatus::Alive);
        if !in_block || !alive {
            leaving.push(id.to_string());
            continue;
        }
        let bedtime = human.circadian.asleep || human.circadian.is_bedtime(human.needs.fatigue);
        let to_bed = bedtime || human.economy_action.kind == crate::humans::ActionKind::SeekShelter;
        let bedroom = to_bed
            .then(|| {
                // The cold go to the fire, not to bed; but only the household
                // whose fire it is.
                let theirs = human.house_ground.is_some();
                let label = if theirs && human.needs.cold > 0.0 && !bedtime {
                    FIRE_ROOM.to_string()
                } else {
                    format!("{id}'s Bedroom")
                };
                ctx.layout.spaces.iter().find(|s| s.label == label)
            })
            .flatten();
        let current = positions.0.get(id).map(|p| p.space);
        if let Some(room) = bedroom {
            if current != Some(Space::Inside(room.id)) {
                let at = centre(&room.rect_m);
                moves.push((
                    id.to_string(),
                    medium_cell_of(ctx.domain, at),
                    EstatePosition {
                        space: Space::Inside(room.id),
                        position_m: at,
                    },
                ));
            }
        } else if current.is_none() || before.get(id) != Some(&now) {
            let (x, y) =
                ctx.domain
                    .cell_center_m(DomainLevel::Medium, now.row as usize, now.col as usize);
            moves.push((
                id.to_string(),
                now,
                EstatePosition {
                    space: Space::Outdoors,
                    position_m: (x, y),
                },
            ));
        }
    }
    for id in leaving {
        positions.0.remove(&id);
    }
    for (id, cell, place) in moves {
        if let Some(human) = humans.registry.get_human_mut(&id) {
            human.set_runtime_position(cell);
        }
        positions.0.insert(id, place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk_core::human::astrology::GeoCoordinates;
    use mk_core::human::BiologicalSex;

    fn newcomer(id: &str, sex: BiologicalSex, age_years: f64) -> Newcomer {
        Newcomer {
            agent_id: id.to_string(),
            sex,
            age_years,
        }
    }

    fn settle(people: &[Newcomer]) -> HumanSystem {
        let mut humans = HumanSystem::new();
        let now = chrono::DateTime::from_timestamp(1_800_000_000, 0).expect("a valid time");
        let here = GeoCoordinates {
            latitude: -37.2,
            longitude: 174.9,
        };
        settle_in_town(
            &mut humans,
            &RngRegistry::new([7; 32]),
            0,
            now,
            here,
            (4, 9),
            people,
        )
        .expect("the newcomers settle");
        humans
    }

    #[test]
    fn newcomers_settle_on_the_town_cell_at_their_age_and_the_same_seed_settles_the_same_people() {
        let people = [
            newcomer("gp-1", BiologicalSex::Female, 41.0),
            newcomer("gp-1-child-1", BiologicalSex::Male, 9.0),
        ];
        let a = settle(&people);
        assert_eq!(a.registry.count(), 2);
        for person in &people {
            let human = a.registry.get_human(&person.agent_id).expect("settled");
            assert_eq!(human.development.age_years, person.age_years);
            assert_eq!(human.profile.core_identity.biological_sex, person.sex);
            assert_eq!(human.position, GridPosition::new(4, 9));
        }
        let b = settle(&people);
        let json =
            |h: &HumanSystem| serde_json::to_string(h.registry.get_all_humans()).expect("json");
        assert_eq!(json(&a), json(&b));
    }

    #[test]
    fn someone_already_living_is_not_settled_twice() {
        let people = [newcomer("gp-1", BiologicalSex::Female, 41.0)];
        let mut humans = settle(&people);
        let now = chrono::DateTime::from_timestamp(1_800_000_000, 0).expect("a valid time");
        let here = GeoCoordinates {
            latitude: 0.0,
            longitude: 0.0,
        };
        settle_in_town(
            &mut humans,
            &RngRegistry::new([7; 32]),
            5,
            now,
            here,
            (0, 0),
            &people,
        )
        .expect("nothing to do");
        assert_eq!(humans.registry.count(), 1);
        let human = humans.registry.get_human("gp-1").expect("still there");
        assert_eq!(human.position, GridPosition::new(4, 9));
    }
}
