//! Fuel and electricity for the estate (Phase 3 Task 4b).
//!
//! Upstream property has vehicles, power tools and computers but nothing
//! that runs them. Here every load needs energy:
//!
//! - **Electricity**: loads draw rated power only while in use. Supply is
//!   the river's micro-hydro plant (Phase 4b: its output from the river's
//!   flow at the intake, less the line's losses on the way to the house),
//!   then solar (from the regional insolation and cloud at the estate),
//!   then the battery, then the generator burning fuel. When supply runs
//!   out the loads stop (a computer loses power, so loses access).
//! - **Vehicles** carry a tank. Road vehicles burn fuel per km at the
//!   reference 4WD figures for the surface (EPA, `fixtures/reference/
//!   labour`); tractors and the excavator burn fuel per engine-hour at the
//!   reference specific consumption of 0.27 L/kWh. An empty tank does not
//!   move.
//! - **Burning fuel** books carbon (crust → atmosphere, kg C) and the free
//!   oxygen it binds into CO₂ (kg O₂) in the flux ledger, from the fuel's
//!   stoichiometry. The hydrogen's water is not booked until Task 3's
//!   material ledger exists.
//!
//! - **Lighting**: every room of the house is wired for lamps, sized by
//!   the lumen method to give ordinary room light (Gooley et al. 2011's
//!   < 200 lux) over the room's own floor. A room's lamps are on while
//!   someone is awake in it and daylight is dimmer than they are, and
//!   draw from the same supply as everything else.
//!
//! There is no refinery: fuel is finite until Phase 4b's production route
//! (deviation D16).

use std::collections::BTreeSet;

use super::climate::CLEAR_SKY_TRANSMITTANCE;
use super::estate_layout::{EstateLayout, SpaceId};
use super::industry::grid::Line;
use super::industry::hydro_sites::HydroSite;

use mk_core::flux::{FluxEntry, FluxKind, Ledger, Reservoir};
use mk_island::EstateEnergyConfig;
use serde::{Deserialize, Serialize};

use crate::conservation::O2_PER_CARBON;
use crate::organisms::property::{PropertyBuildingKind, PropertyItemKind, StarterProperty};

/// Lower heating value of diesel (kWh per litre): 35.9 MJ/L.
pub const DIESEL_KWH_PER_LITRE: f64 = 9.97;
/// Shaft-to-electric efficiency of a small diesel genset at working load.
pub const GENERATOR_EFFICIENCY: f64 = 0.30;
/// Round-trip losses are split evenly between charging and discharging.
const BATTERY_ONE_WAY_EFFICIENCY: f64 = 0.95;
/// Cloud's reduction of surface irradiance at full cover.
const OVERCAST_REDUCTION: f64 = 0.75;
/// Standard-test-condition irradiance of a panel rating (W/m²).
const STC_IRRADIANCE_W_M2: f64 = 1_000.0;
/// Panel plus inverter and wiring efficiency in the field.
const SOLAR_SYSTEM_EFFICIENCY: f64 = 0.85;
/// Fraction of its tank a vehicle starts with, drawn from the fuel store,
/// so the vehicles do not empty the store the generator needs.
const INITIAL_TANK_FRACTION: f64 = 0.25;
/// Rated power (kW) while in use of each load class.
const COMPUTER_KW: f64 = 0.2;
const POWER_TOOL_KW: f64 = 1.5;
/// Illuminance of ordinary room light at the eye (lux): the room-light
/// condition of Gooley et al. (2011), J. Clin. Endocrinol. Metab. 96:E463,
/// "< 200 lux", at its upper bound (`fixtures/reference/humans`,
/// `room_light_illuminance`).
pub const ROOM_LIGHT_LUX: f64 = 200.0;
/// Luminous efficacy of the lamps (lm/W): the ENERGY STAR Lamps v2.0
/// minimum for an omnidirectional LED lamp (`fixtures/reference/labour`,
/// `led_lamp_efficacy`).
pub const LED_LAMP_LUMENS_PER_W: f64 = 80.0;
/// Fraction of lamp output that reaches the working plane of a small
/// domestic room: the lumen method's utilisation factor, CIBSE (2012)
/// typical 0.5 (`room_utilisation_factor`).
pub const ROOM_UTILISATION_FACTOR: f64 = 0.5;

/// Electric power (kW) of lamps giving [`ROOM_LIGHT_LUX`] over `floor_m2`:
/// the lumen method, `E A = F UF`, at the lamps' efficacy.
pub fn room_lighting_kw(floor_m2: f64) -> f64 {
    ROOM_LIGHT_LUX * floor_m2.max(0.0) / (LED_LAMP_LUMENS_PER_W * ROOM_UTILISATION_FACTOR) / 1_000.0
}

/// Diesel density and composition (average C₁₂H₂₃) and petrol (C₈H₁₅).
const MOLAR_MASS_C: f64 = 12.011;
const MOLAR_MASS_H: f64 = 1.008;
const MOLAR_MASS_O2: f64 = 31.998;
const MOLAR_MASS_CO2: f64 = 44.009;
const MOLAR_MASS_H2O: f64 = 18.015;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FuelKind {
    Diesel,
    Petrol,
}

impl FuelKind {
    /// Density (kg per litre).
    pub fn kg_per_litre(self) -> f64 {
        self.composition().2
    }

    /// (carbon atoms, hydrogen atoms, density kg/L) of the average molecule.
    fn composition(self) -> (f64, f64, f64) {
        match self {
            FuelKind::Diesel => (12.0, 23.0, 0.832),
            FuelKind::Petrol => (8.0, 15.0, 0.745),
        }
    }

    fn mol_per_litre(self) -> f64 {
        let (c, h, density) = self.composition();
        1000.0 * density / (c * MOLAR_MASS_C + h * MOLAR_MASS_H)
    }

    /// Carbon in a litre of fuel (kg C).
    pub fn carbon_kg_per_litre(self) -> f64 {
        self.mol_per_litre() * self.composition().0 * MOLAR_MASS_C / 1000.0
    }

    /// CO₂ a litre makes (kg).
    pub fn co2_kg_per_litre(self) -> f64 {
        self.mol_per_litre() * self.composition().0 * MOLAR_MASS_CO2 / 1000.0
    }

    /// Oxygen a litre consumes (kg): `x + y/4` mol O₂ per mol fuel.
    pub fn o2_kg_per_litre(self) -> f64 {
        let (c, h, _) = self.composition();
        self.mol_per_litre() * (c + h / 4.0) * MOLAR_MASS_O2 / 1000.0
    }

    /// Water a litre makes (kg): `y/2` mol H₂O per mol fuel.
    pub fn water_kg_per_litre(self) -> f64 {
        let (_, h, _) = self.composition();
        self.mol_per_litre() * (h / 2.0) * MOLAR_MASS_H2O / 1000.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FuelStore {
    pub fuel: FuelKind,
    pub litres: f64,
    /// How much of `litres` the island refined itself.
    #[serde(default)]
    pub island: IslandFuel,
}

/// The share of a tank's fuel the island refined itself (Phase 4b Task 4's
/// depot): its litres, and its carbon (kg C), which is material carbon
/// rather than the crust's. Whatever is drawn from a tank takes island fuel
/// in proportion to what the tank holds.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct IslandFuel {
    pub litres: f64,
    pub kgc: f64,
}

impl IslandFuel {
    /// The island's part of `litres` drawn from a tank holding `held`
    /// litres in all, taken out of this share.
    pub fn draw(&mut self, held: f64, litres: f64) -> IslandFuel {
        if self.litres <= 0.0 || held <= 0.0 || litres <= 0.0 {
            return IslandFuel::default();
        }
        let f = (litres / held).min(1.0);
        let out = IslandFuel {
            litres: self.litres * f,
            kgc: self.kgc * f,
        };
        self.litres -= out.litres;
        self.kgc -= out.kgc;
        out
    }

    pub fn add(&mut self, other: IslandFuel) {
        self.litres += other.litres;
        self.kgc += other.kgc;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Generator {
    pub rated_kw: f64,
    pub fuel: FuelKind,
    pub litres_per_kwh: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolarArray {
    pub rated_kw: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Battery {
    pub capacity_kwh: f64,
    pub charge_kwh: f64,
}

/// The estate's run-of-river plant and the line that brings its power to
/// the house (Phase 4b Task 3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HydroSupply {
    pub site: HydroSite,
    pub line: Line,
    /// The river's flow at the intake (m^3/s), as last measured.
    pub river_m3_s: f64,
}

impl HydroSupply {
    /// Water the plant takes now (m^3/s), leaving the environmental flow.
    pub fn diverted_m3_s(&self) -> f64 {
        self.site
            .design
            .diverted_m3_s(self.river_m3_s, self.site.environmental_flow_m3_s)
    }

    /// Generator output now (kW).
    pub fn generated_kw(&self) -> f64 {
        self.site.design.output_kw(self.diverted_m3_s())
    }

    /// Power arriving at the house now (kW).
    pub fn delivered_kw(&self) -> f64 {
        self.line.delivered_kw(self.generated_kw())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Load {
    pub item_id: u64,
    pub name: String,
    pub kw: f64,
    pub in_use: bool,
}

/// One room's lamps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomLighting {
    pub space: SpaceId,
    pub label: String,
    pub kw: f64,
    pub in_use: bool,
}

/// What draws in a step: an item, or a room's lamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Draw {
    Item(u64),
    Room(SpaceId),
}

/// How a vehicle burns fuel.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum VehicleEngine {
    /// Per km, at `class_factor` times the reference light-4WD figure for
    /// the surface.
    Road { class_factor: f64 },
    /// Per engine-hour, at the reference specific consumption over
    /// `rated_kw × load_fraction`.
    Work { rated_kw: f64, load_fraction: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EstateVehicle {
    pub item_id: u64,
    pub name: String,
    pub fuel: FuelKind,
    pub tank_litres: f64,
    pub litres: f64,
    pub engine: VehicleEngine,
    /// How much of `litres` the island refined itself.
    #[serde(default)]
    pub island: IslandFuel,
    /// Where it was last driven to (domain metres), or None while it is
    /// still in the garage it came with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stands_at_m: Option<(f64, f64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    SealedRoad,
    GravelRoad,
    OffRoadTrack,
}

/// Reference light-4WD fuel consumption (L/100 km): the midpoints of the
/// EPA-based ranges in `fixtures/reference/labour` (sealed 9-14, gravel
/// 11-18, off-road 15-30).
pub fn reference_l_per_100km(surface: Surface) -> f64 {
    match surface {
        Surface::SealedRoad => 11.5,
        Surface::GravelRoad => 14.5,
        Surface::OffRoadTrack => 22.5,
    }
}

/// Reference specific fuel consumption of a diesel engine at work (L/kWh):
/// the typical value in `fixtures/reference/labour` (0.22-0.4).
pub const WORK_L_PER_KWH: f64 = 0.27;

/// Fuel, tank and engine of a named estate vehicle, or `None` for towed
/// trailers and the like. Tank sizes and engine ratings are the
/// manufacturers' published figures, rounded; consumption comes from the
/// reference pack.
fn vehicle_spec(name: &str) -> Option<(FuelKind, f64, VehicleEngine)> {
    use FuelKind::*;
    use VehicleEngine::*;
    Some(match name {
        "Polaris RZR 1000 Turbo" | "Polaris RZR 2000 PRO R" => {
            (Petrol, 38.0, Road { class_factor: 0.9 })
        }
        "Ford Raptor 4x4 Ute" => (Petrol, 136.0, Road { class_factor: 1.2 }),
        "Golf Cart" => (Petrol, 10.0, Road { class_factor: 0.25 }),
        "Fendt 900 Vario" => (
            Diesel,
            600.0,
            Work {
                rated_kw: 220.0,
                load_fraction: 0.5,
            },
        ),
        "Fendt 1000 Vario" => (
            Diesel,
            800.0,
            Work {
                rated_kw: 300.0,
                load_fraction: 0.5,
            },
        ),
        "30-Ton Excavator (CAT 330)" => (
            Diesel,
            600.0,
            Work {
                rated_kw: 200.0,
                load_fraction: 0.6,
            },
        ),
        _ => return None,
    })
}

/// Burn of a fuel: litres and what it made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Burn {
    pub fuel: FuelKind,
    pub litres: f64,
}

impl Burn {
    pub fn co2_kg(&self) -> f64 {
        self.litres * self.fuel.co2_kg_per_litre()
    }
}

/// Book a burn: carbon crust → atmosphere (kg C) and the free oxygen bound
/// into that CO₂ (kg O₂).
pub fn book_burn(ledger: &mut Ledger, burn: Burn) {
    if burn.litres <= 0.0 {
        return;
    }
    book_fossil_carbon(ledger, burn.litres * burn.fuel.carbon_kg_per_litre());
}

/// Book a burn of which `island` was refined on the island: its carbon goes
/// from material to the air, the rest from the crust, each binding the free
/// oxygen its CO₂ takes.
pub fn book_island_burn(ledger: &mut Ledger, burn: Burn, island: IslandFuel) {
    if burn.litres <= 0.0 {
        return;
    }
    let imported = (burn.litres - island.litres).max(0.0);
    book_fossil_carbon(ledger, imported * burn.fuel.carbon_kg_per_litre());
    if island.kgc > 0.0 {
        ledger.push(FluxEntry::new(
            Reservoir::MaterialCarbon,
            Reservoir::AtmosCO2,
            island.kgc,
            FluxKind::Carbon,
        ));
        ledger.push(FluxEntry::new(
            Reservoir::AtmosO2,
            Reservoir::AtmosCO2,
            island.kgc * O2_PER_CARBON,
            FluxKind::Oxygen,
        ));
    }
}

/// Book `carbon` kg of fossil fuel's carbon burned: crust → atmosphere as
/// CO₂, binding the free oxygen that takes.
pub fn book_fossil_carbon(ledger: &mut Ledger, carbon: f64) {
    if carbon <= 0.0 {
        return;
    }
    ledger.push(FluxEntry::new(
        Reservoir::CrustCarbon,
        Reservoir::AtmosCO2,
        carbon,
        FluxKind::Carbon,
    ));
    ledger.push(FluxEntry::new(
        Reservoir::AtmosO2,
        Reservoir::AtmosCO2,
        carbon * O2_PER_CARBON,
        FluxKind::Oxygen,
    ));
}

/// Top-of-atmosphere insolation and cloud to a panel array's output (kW).
pub fn solar_output_kw(rated_kw: f64, toa_w_m2: f64, cloud_fraction: f64) -> f64 {
    let surface = toa_w_m2.max(0.0)
        * CLEAR_SKY_TRANSMITTANCE
        * (1.0 - OVERCAST_REDUCTION * cloud_fraction.clamp(0.0, 1.0));
    (rated_kw.max(0.0) * surface / STC_IRRADIANCE_W_M2 * SOLAR_SYSTEM_EFFICIENCY)
        .min(rated_kw.max(0.0))
}

/// What one electricity step did.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EnergyStep {
    pub demand_kwh: f64,
    /// Hydro energy that served loads or charged the batteries.
    pub hydro_used_kwh: f64,
    /// Hydro energy nothing could take, dumped to the plant's ballast load
    /// (a run-of-river plant runs on whatever the river gives).
    pub hydro_dumped_kwh: f64,
    /// Lost in the line from the powerhouse.
    pub line_loss_kwh: f64,
    pub solar_used_kwh: f64,
    pub solar_curtailed_kwh: f64,
    pub battery_discharged_kwh: f64,
    pub generator_kwh: f64,
    pub fuel_burned_litres: f64,
    pub unmet_kwh: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EstateEnergy {
    pub fuel_stores: Vec<FuelStore>,
    pub generators: Vec<Generator>,
    pub solar: Vec<SolarArray>,
    pub batteries: Vec<Battery>,
    pub loads: Vec<Load>,
    pub vehicles: Vec<EstateVehicle>,
    /// The house's lamps, room by room. `#[serde(default)]`: an estate
    /// saved before lighting was wired had none.
    #[serde(default)]
    pub lighting: Vec<RoomLighting>,
    /// Run-of-river plants feeding the house, first in the supply order.
    /// `#[serde(default)]`: an estate saved before Phase 4b had none.
    #[serde(default)]
    pub hydro: Vec<HydroSupply>,
    /// Loads fully served in the last step.
    powered: BTreeSet<u64>,
    /// Rooms whose lamps were fully served in the last step.
    #[serde(default)]
    lit: BTreeSet<SpaceId>,
}

/// Whether a tool or machine of this name draws electricity. Named by what
/// powers it, so a hand tool that shares a word with a powered one (a
/// crosscut saw and a circular saw) is not wired to the grid.
fn is_powered_tool(name: &str) -> bool {
    let name = name.to_lowercase();
    ["power", "drill", "welder", "circular saw", "chainsaw"]
        .iter()
        .any(|word| name.contains(word))
}

impl EstateEnergy {
    /// The estate's supply from the scenario's config and its loads and
    /// vehicles from the property's items. Batteries start full.
    pub fn from_config(config: &EstateEnergyConfig, property: &StarterProperty) -> Self {
        let mut loads = Vec::new();
        let mut vehicles = Vec::new();
        for item in &property.items {
            match item.kind {
                PropertyItemKind::Computer => loads.push(Load {
                    item_id: item.id,
                    name: item.name.clone(),
                    kw: COMPUTER_KW,
                    in_use: false,
                }),
                PropertyItemKind::BuildingEquipment | PropertyItemKind::ShedTool
                    if is_powered_tool(&item.name) =>
                {
                    loads.push(Load {
                        item_id: item.id,
                        name: item.name.clone(),
                        kw: POWER_TOOL_KW,
                        in_use: false,
                    })
                }
                PropertyItemKind::Vehicle => {
                    if let Some((fuel, tank, engine)) = vehicle_spec(&item.name) {
                        vehicles.push(EstateVehicle {
                            item_id: item.id,
                            name: item.name.clone(),
                            fuel,
                            tank_litres: tank,
                            litres: 0.0,
                            engine,
                            island: IslandFuel::default(),
                            stands_at_m: None,
                        });
                    }
                }
                _ => {}
            }
        }
        let mut energy = Self {
            fuel_stores: vec![
                FuelStore {
                    fuel: FuelKind::Diesel,
                    litres: config.diesel_litres,
                    island: IslandFuel::default(),
                },
                FuelStore {
                    fuel: FuelKind::Petrol,
                    litres: config.petrol_litres,
                    island: IslandFuel::default(),
                },
            ],
            generators: vec![Generator {
                rated_kw: config.generator_rated_kw,
                fuel: FuelKind::Diesel,
                litres_per_kwh: 1.0 / (DIESEL_KWH_PER_LITRE * GENERATOR_EFFICIENCY),
            }],
            solar: vec![SolarArray {
                rated_kw: config.solar_rated_kw,
            }],
            batteries: vec![Battery {
                capacity_kwh: config.battery_kwh,
                charge_kwh: config.battery_kwh,
            }],
            loads,
            vehicles,
            lighting: Vec::new(),
            hydro: Vec::new(),
            powered: BTreeSet::new(),
            lit: BTreeSet::new(),
        };
        // Vehicles start part-filled, drawn from the store.
        let ids: Vec<u64> = energy.vehicles.iter().map(|v| v.item_id).collect();
        for id in ids {
            let want = energy
                .vehicles
                .iter()
                .find(|v| v.item_id == id)
                .map_or(0.0, |v| v.tank_litres * INITIAL_TANK_FRACTION);
            energy.refuel(id, want);
        }
        energy
    }

    /// Wire lamps into every space of the house (its rooms, its hall and
    /// the computer room inside it), each sized by [`room_lighting_kw`]
    /// from the space's floor in `layout`. Other buildings are workplaces
    /// and stores, used by day, and are left unwired.
    pub fn wire_lighting(&mut self, layout: &EstateLayout, property: &StarterProperty) {
        self.lighting = layout
            .spaces
            .iter()
            .filter(|space| {
                property.buildings.iter().any(|b| {
                    b.id == space.building_id
                        && matches!(
                            b.kind,
                            PropertyBuildingKind::House | PropertyBuildingKind::ComputerRoom
                        )
                })
            })
            .map(|space| RoomLighting {
                space: space.id,
                label: space.label.clone(),
                kw: room_lighting_kw(
                    (space.rect_m.x1 - space.rect_m.x0) * (space.rect_m.y1 - space.rect_m.y0),
                ),
                in_use: false,
            })
            .collect();
        self.lit.clear();
    }

    /// Whether `space` has lamps.
    pub fn is_wired(&self, space: SpaceId) -> bool {
        self.lighting.iter().any(|l| l.space == space)
    }

    /// Switch a room's lamps on or off. A space without lamps is ignored.
    pub fn set_lit(&mut self, space: SpaceId, on: bool) {
        if let Some(room) = self.lighting.iter_mut().find(|l| l.space == space) {
            room.in_use = on;
        }
    }

    /// Whether a room's lamps are on and were fully served in the last step.
    pub fn is_lit(&self, space: SpaceId) -> bool {
        self.lighting.iter().any(|l| l.space == space && l.in_use) && self.lit.contains(&space)
    }

    fn store_mut(&mut self, fuel: FuelKind) -> Option<&mut FuelStore> {
        self.fuel_stores.iter_mut().find(|s| s.fuel == fuel)
    }

    /// Fuel in store (litres).
    pub fn stored_litres(&self, fuel: FuelKind) -> f64 {
        self.fuel_stores
            .iter()
            .filter(|s| s.fuel == fuel)
            .map(|s| s.litres)
            .sum()
    }

    pub fn set_in_use(&mut self, item_id: u64, in_use: bool) {
        if let Some(load) = self.loads.iter_mut().find(|l| l.item_id == item_id) {
            load.in_use = in_use;
        }
    }

    /// Whether the estate can supply a load right now: charge in a battery,
    /// fuel for a generator, or sun on the panels (`solar_kw`).
    pub fn has_stored_supply(&self, solar_kw: f64) -> bool {
        solar_kw > 0.0
            || self.batteries.iter().any(|b| b.charge_kwh > 1e-9)
            || self
                .generators
                .iter()
                .any(|g| self.stored_litres(g.fuel) > 0.0 && g.rated_kw > 0.0)
    }

    /// Whether a load is running: in use and fully served in the last step.
    pub fn has_power(&self, item_id: u64) -> bool {
        self.loads.iter().any(|l| l.item_id == item_id && l.in_use)
            && self.powered.contains(&item_id)
    }

    /// Connect the run-of-river plant at `site` to the house, `length_km`
    /// of overhead line away; the line is designed for the plant's rating.
    pub fn attach_hydro(&mut self, site: HydroSite, length_km: f64) {
        let line = Line::design(0, 1, site.design.rated_kw, length_km);
        self.hydro.push(HydroSupply {
            site,
            line,
            river_m3_s: 0.0,
        });
    }

    /// Supply the in-use loads for `dt_seconds`: hydro (from each plant's
    /// last measured river flow), solar (`solar_kw` available), then
    /// battery, then the generator. Item loads are served
    /// in item order, then the lit rooms in space order; one the supply
    /// cannot cover stops. Fuel burned is
    /// booked in `ledger`.
    pub fn step(&mut self, dt_seconds: f64, solar_kw: f64, ledger: &mut Ledger) -> EnergyStep {
        self.powered.clear();
        self.lit.clear();
        if !(dt_seconds.is_finite() && dt_seconds > 0.0) {
            return EnergyStep::default();
        }
        let hours = dt_seconds / 3_600.0;
        let mut active: Vec<(Draw, f64)> = self
            .loads
            .iter()
            .filter(|l| l.in_use)
            .map(|l| (Draw::Item(l.item_id), l.kw * hours))
            .chain(
                self.lighting
                    .iter()
                    .filter(|l| l.in_use)
                    .map(|l| (Draw::Room(l.space), l.kw * hours)),
            )
            .collect();
        active.sort_by_key(|(draw, _)| *draw);
        let demand_kwh: f64 = active.iter().map(|(_, kwh)| kwh).sum();
        let active_ids = active;

        // Hydro first: the plant runs on what the river gives and its whole
        // output goes down the line.
        let generated_kwh: f64 = self.hydro.iter().map(|h| h.generated_kw()).sum::<f64>() * hours;
        let hydro_kwh: f64 = self.hydro.iter().map(|h| h.delivered_kw()).sum::<f64>() * hours;
        let line_loss_kwh = generated_kwh - hydro_kwh;
        let hydro_to_load = hydro_kwh.min(demand_kwh);
        let mut hydro_surplus = hydro_kwh - hydro_to_load;
        let mut deficit = demand_kwh - hydro_to_load;

        let solar_kwh = solar_kw.max(0.0) * hours;
        let solar_used = solar_kwh.min(deficit);
        let mut surplus = solar_kwh - solar_used;
        deficit -= solar_used;

        // Surplus hydro, then surplus solar, charges the batteries.
        for b in &mut self.batteries {
            for spare in [&mut hydro_surplus, &mut surplus] {
                if *spare <= 0.0 {
                    continue;
                }
                let stored =
                    (*spare * BATTERY_ONE_WAY_EFFICIENCY).min(b.capacity_kwh - b.charge_kwh);
                b.charge_kwh += stored;
                *spare -= stored / BATTERY_ONE_WAY_EFFICIENCY;
            }
        }
        let curtailed = surplus.max(0.0);
        let hydro_dumped = hydro_surplus.max(0.0);

        // The deficit comes from the batteries...
        let mut battery_out = 0.0;
        for b in &mut self.batteries {
            if deficit <= 0.0 {
                break;
            }
            let take = deficit.min(b.charge_kwh * BATTERY_ONE_WAY_EFFICIENCY);
            b.charge_kwh -= take / BATTERY_ONE_WAY_EFFICIENCY;
            deficit -= take;
            battery_out += take;
        }

        // ...then from the generator, limited by rating and fuel.
        let (mut generator_kwh, mut burned) = (0.0, 0.0);
        let gens: Vec<Generator> = self.generators.clone();
        for g in gens {
            if deficit <= 1e-12 {
                break;
            }
            let available = self.stored_litres(g.fuel);
            let kwh = deficit
                .min(g.rated_kw * hours)
                .min(available / g.litres_per_kwh.max(f64::MIN_POSITIVE));
            if kwh <= 0.0 {
                continue;
            }
            let litres = kwh * g.litres_per_kwh;
            let mut island = IslandFuel::default();
            if let Some(store) = self.store_mut(g.fuel) {
                island = store.island.draw(store.litres, litres);
                store.litres = (store.litres - litres).max(0.0);
            }
            book_island_burn(
                ledger,
                Burn {
                    fuel: g.fuel,
                    litres,
                },
                island,
            );
            deficit -= kwh;
            generator_kwh += kwh;
            burned += litres;
        }

        // Serve loads in order while the supply lasts.
        let supplied = demand_kwh - deficit.max(0.0);
        let mut left = supplied;
        for (draw, need) in active_ids {
            if need <= left + 1e-12 {
                left -= need;
                match draw {
                    Draw::Item(id) => {
                        self.powered.insert(id);
                    }
                    Draw::Room(space) => {
                        self.lit.insert(space);
                    }
                }
            }
        }
        EnergyStep {
            demand_kwh,
            hydro_used_kwh: hydro_kwh - hydro_dumped,
            hydro_dumped_kwh: hydro_dumped,
            line_loss_kwh,
            solar_used_kwh: solar_used,
            solar_curtailed_kwh: curtailed,
            battery_discharged_kwh: battery_out,
            generator_kwh,
            fuel_burned_litres: burned,
            unmet_kwh: deficit.max(0.0),
        }
    }

    /// Move fuel from the store into a vehicle's tank, up to `litres`;
    /// returns what was transferred.
    pub fn refuel(&mut self, vehicle_id: u64, litres: f64) -> f64 {
        let Some(i) = self.vehicles.iter().position(|v| v.item_id == vehicle_id) else {
            return 0.0;
        };
        let (fuel, room) = (
            self.vehicles[i].fuel,
            self.vehicles[i].tank_litres - self.vehicles[i].litres,
        );
        let available = self.stored_litres(fuel);
        let moved = litres.max(0.0).min(room).min(available);
        let mut island = IslandFuel::default();
        if let Some(store) = self.store_mut(fuel) {
            island = store.island.draw(store.litres, moved);
            store.litres -= moved;
        }
        self.vehicles[i].litres += moved;
        self.vehicles[i].island.add(island);
        moved
    }

    /// Fill a fuel store with fuel the island refined: `litres` holding
    /// `kgc` of material carbon. The caller has taken that carbon out of
    /// wherever it was held (the refinery's store), so it stays material.
    pub fn deliver_island_fuel(&mut self, fuel: FuelKind, litres: f64, kgc: f64) {
        if litres <= 0.0 {
            return;
        }
        if let Some(store) = self.store_mut(fuel) {
            store.litres += litres;
            store.island.add(IslandFuel { litres, kgc });
        }
    }

    /// Burn up to `litres` out of the fuel store, for a machine worked
    /// straight from it, and book it. Returns how much there was to burn.
    pub fn burn_from_store(&mut self, fuel: FuelKind, litres: f64, ledger: &mut Ledger) -> f64 {
        let Some(store) = self.store_mut(fuel) else {
            return 0.0;
        };
        let litres = litres.min(store.litres).max(0.0);
        let island = store.island.draw(store.litres, litres);
        store.litres -= litres;
        book_island_burn(ledger, Burn { fuel, litres }, island);
        litres
    }

    /// Material carbon in island-refined fuel, in the stores and the
    /// vehicles' tanks (kg C).
    pub fn island_fuel_kgc(&self) -> f64 {
        self.fuel_stores.iter().map(|s| s.island.kgc).sum::<f64>()
            + self.vehicles.iter().map(|v| v.island.kgc).sum::<f64>()
    }

    /// Drive a road vehicle `km` on `surface`: the distance it actually
    /// covers before the tank empties. Fuel burned is booked.
    pub fn drive_km(
        &mut self,
        vehicle_id: u64,
        surface: Surface,
        km: f64,
        ledger: &mut Ledger,
    ) -> f64 {
        let Some(v) = self.vehicles.iter_mut().find(|v| v.item_id == vehicle_id) else {
            return 0.0;
        };
        let VehicleEngine::Road { class_factor } = v.engine else {
            return 0.0;
        };
        let per_km = reference_l_per_100km(surface) * class_factor / 100.0;
        let driven = km.max(0.0).min(v.litres / per_km.max(f64::MIN_POSITIVE));
        let litres = driven * per_km;
        let island = v.island.draw(v.litres, litres);
        v.litres -= litres;
        book_island_burn(
            ledger,
            Burn {
                fuel: v.fuel,
                litres,
            },
            island,
        );
        driven
    }

    /// A road vehicle's fuel burn (L/km) on `surface`, or `None` for a
    /// vehicle that is not one.
    pub fn litres_per_km(&self, vehicle_id: u64, surface: Surface) -> Option<f64> {
        let v = self.vehicles.iter().find(|v| v.item_id == vehicle_id)?;
        match v.engine {
            VehicleEngine::Road { class_factor } => {
                Some(reference_l_per_100km(surface) * class_factor / 100.0)
            }
            VehicleEngine::Work { .. } => None,
        }
    }

    /// A working machine's fuel burn (L/h), or `None` for one that is not.
    pub fn litres_per_hour(&self, vehicle_id: u64) -> Option<f64> {
        let v = self.vehicles.iter().find(|v| v.item_id == vehicle_id)?;
        match v.engine {
            VehicleEngine::Work {
                rated_kw,
                load_fraction,
            } => Some(rated_kw * load_fraction * WORK_L_PER_KWH),
            VehicleEngine::Road { .. } => None,
        }
    }

    /// The estate vehicle called `name`, if there is one.
    pub fn vehicle_named(&self, name: &str) -> Option<&EstateVehicle> {
        self.vehicles.iter().find(|v| v.name == name)
    }

    /// Leave a vehicle standing at `at_m` (domain metres).
    pub fn leave_vehicle(&mut self, vehicle_id: u64, at_m: (f64, f64)) {
        if let Some(v) = self.vehicles.iter_mut().find(|v| v.item_id == vehicle_id) {
            v.stands_at_m = Some(at_m);
        }
    }

    /// Run a working machine for `hours`: the hours it actually runs
    /// before the tank empties.
    pub fn run_engine_hours(&mut self, vehicle_id: u64, hours: f64, ledger: &mut Ledger) -> f64 {
        let Some(v) = self.vehicles.iter_mut().find(|v| v.item_id == vehicle_id) else {
            return 0.0;
        };
        let VehicleEngine::Work {
            rated_kw,
            load_fraction,
        } = v.engine
        else {
            return 0.0;
        };
        let per_hour = rated_kw * load_fraction * WORK_L_PER_KWH;
        let run = hours
            .max(0.0)
            .min(v.litres / per_hour.max(f64::MIN_POSITIVE));
        let litres = run * per_hour;
        let island = v.island.draw(v.litres, litres);
        v.litres -= litres;
        book_island_burn(
            ledger,
            Burn {
                fuel: v.fuel,
                litres,
            },
            island,
        );
        run
    }
}

#[cfg(test)]
mod lighting_tests {
    use super::*;

    #[test]
    fn a_hand_saw_is_not_wired_to_the_grid() {
        assert!(super::is_powered_tool("Circular Saw"));
        assert!(super::is_powered_tool("Power Drill"));
        assert!(!super::is_powered_tool("Crosscut Saw"));
        assert!(!super::is_powered_tool("Felling Axe"));
    }
    use crate::regional::estate_layout::{Rect, SpaceKind, SpaceLayout};
    use mk_core::flux::Ledger;

    fn building(property: &StarterProperty, kind: PropertyBuildingKind) -> u64 {
        property
            .buildings
            .iter()
            .find(|b| b.kind == kind)
            .unwrap_or_else(|| panic!("the estate has a {kind:?}"))
            .id
    }

    fn space(id: u32, building_id: u64, label: &str, w: f64, h: f64) -> SpaceLayout {
        SpaceLayout {
            id: SpaceId(id),
            building_id,
            label: label.to_string(),
            kind: SpaceKind::Room,
            rect_m: Rect {
                x0: 0.0,
                y0: 0.0,
                x1: w,
                y1: h,
            },
        }
    }

    /// The founders' estate with a house of a 5 x 5 m lounge, the 5 x 5 m
    /// computer room inside it, and a shed.
    fn wired() -> (EstateEnergy, StarterProperty) {
        let property = StarterProperty::founders_estate((0, 0));
        let house = building(&property, PropertyBuildingKind::House);
        let computers = building(&property, PropertyBuildingKind::ComputerRoom);
        let shed = building(&property, PropertyBuildingKind::Shed);
        let layout = EstateLayout {
            property_id: 0,
            patch: mk_island::LocalPatchSpec {
                origin_x_m: 0.0,
                origin_y_m: 0.0,
                width_m: 5.0,
                height_m: 5.0,
                cell_size_m: 5.0,
                rows: 1,
                cols: 1,
            },
            terrain_m: mk_core::grid::Grid2::new(&mk_core::grid::GridSpec::new(1, 1), 0.0),
            buildings: Vec::new(),
            spaces: vec![
                space(1, house, "Lounge", 5.0, 5.0),
                space(2, computers, "Computer Room", 5.0, 5.0),
                space(3, shed, "Digging Tools", 4.0, 6.0),
            ],
            doors: Vec::new(),
            items: Vec::new(),
            yard: Rect {
                x0: 0.0,
                y0: 0.0,
                x1: 1.0,
                y1: 1.0,
            },
        };
        let mut energy = EstateEnergy::from_config(&EstateEnergyConfig::default(), &property);
        energy.wire_lighting(&layout, &property);
        (energy, property)
    }

    #[test]
    fn a_room_is_lit_by_the_lumen_method() {
        // 200 lux over 25 m^2 is 5,000 lm on the floor; at a utilisation
        // factor of 0.5 the lamps emit 10,000 lm, which at 80 lm/W is
        // 125 W.
        assert!((room_lighting_kw(25.0) - 0.125).abs() < 1e-12);
        assert_eq!(room_lighting_kw(-1.0), 0.0);
    }

    #[test]
    fn the_house_is_wired_and_the_shed_is_not() {
        let (energy, _) = wired();
        assert!(energy.is_wired(SpaceId(1)), "the lounge has lamps");
        assert!(
            energy.is_wired(SpaceId(2)),
            "the computer room is a room of the house"
        );
        assert!(!energy.is_wired(SpaceId(3)), "the shed is worked by day");
        assert!(energy.lighting.iter().all(|l| (l.kw - 0.125).abs() < 1e-12));
    }

    #[test]
    fn a_lit_room_draws_its_lamps_from_the_supply() {
        let (mut energy, _) = wired();
        let mut ledger = Ledger::new();
        energy.set_lit(SpaceId(1), true);
        energy.set_lit(SpaceId(3), true); // not wired: ignored
        let night = energy.step(3_600.0, 0.0, &mut ledger);
        assert!((night.demand_kwh - 0.125).abs() < 1e-12, "{night:?}");
        assert!((night.battery_discharged_kwh - 0.125).abs() < 1e-12);
        assert!(energy.is_lit(SpaceId(1)));
        assert!(!energy.is_lit(SpaceId(2)), "nobody switched it on");
        energy.set_lit(SpaceId(1), false);
        let dark = energy.step(3_600.0, 0.0, &mut ledger);
        assert_eq!(dark.demand_kwh, 0.0);
        assert!(!energy.is_lit(SpaceId(1)));
    }

    #[test]
    fn with_no_supply_left_the_lamps_go_out() {
        let (mut energy, _) = wired();
        let mut ledger = Ledger::new();
        for b in &mut energy.batteries {
            b.charge_kwh = 0.0;
        }
        for s in &mut energy.fuel_stores {
            s.litres = 0.0;
        }
        energy.set_lit(SpaceId(1), true);
        let step = energy.step(3_600.0, 0.0, &mut ledger);
        assert!((step.unmet_kwh - 0.125).abs() < 1e-12, "{step:?}");
        assert!(!energy.is_lit(SpaceId(1)));
    }

    #[test]
    fn an_estate_saved_before_lamps_reads_with_none() {
        let (energy, _) = wired();
        let mut json = serde_json::to_value(&energy).unwrap();
        let object = json.as_object_mut().unwrap();
        object.remove("lighting");
        object.remove("lit");
        let old: EstateEnergy = serde_json::from_value(json).unwrap();
        assert!(old.lighting.is_empty());
    }

    #[test]
    fn energy_ledger_audits_per_module_conservation() {
        let mut ledger = EnergyLedger::new();
        ledger
            .record("solar_array", 10_000.0, 1_800.0, 8_200.0)
            .unwrap();
        ledger
            .record("hydro_plant", 50_000.0, 40_000.0, 10_000.0)
            .unwrap();
        ledger.audit(1e-6).unwrap();

        ledger.record("leaky_module", 1_000.0, 500.0, 0.0).unwrap();
        assert!(ledger.audit(1e-6).is_err());
    }
}

/// One module's energy balance entry in Joules (D29):
/// `input_j == output_j + stored_delta_j` within tolerance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnergyAuditEntry {
    pub module: String,
    pub input_j: f64,
    pub output_j: f64,
    pub stored_delta_j: f64,
}

impl EnergyAuditEntry {
    pub fn residual_j(&self) -> f64 {
        self.input_j - self.output_j - self.stored_delta_j
    }
}

/// Errors returned by [`EnergyLedger::record`] or [`EnergyLedger::audit`].
#[derive(Debug, Clone, PartialEq)]
pub enum EnergyAuditError {
    NonFinite { module: String },
    Imbalance { module: String, residual_j: f64 },
}

/// Per-module energy conservation ledger (D29).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EnergyLedger {
    entries: Vec<EnergyAuditEntry>,
}

impl EnergyLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(
        &mut self,
        module: impl Into<String>,
        input_j: f64,
        output_j: f64,
        stored_delta_j: f64,
    ) -> Result<(), EnergyAuditError> {
        let module = module.into();
        if !input_j.is_finite() || !output_j.is_finite() || !stored_delta_j.is_finite() {
            return Err(EnergyAuditError::NonFinite { module });
        }
        self.entries.push(EnergyAuditEntry {
            module,
            input_j,
            output_j,
            stored_delta_j,
        });
        Ok(())
    }

    pub fn entries(&self) -> &[EnergyAuditEntry] {
        &self.entries
    }

    pub fn total_residual_j(&self) -> f64 {
        self.entries.iter().map(EnergyAuditEntry::residual_j).sum()
    }

    pub fn audit(&self, tolerance_j: f64) -> Result<(), EnergyAuditError> {
        let tol = tolerance_j.abs();
        for entry in &self.entries {
            let residual_j = entry.residual_j();
            if !residual_j.is_finite() || residual_j.abs() > tol {
                return Err(EnergyAuditError::Imbalance {
                    module: entry.module.clone(),
                    residual_j,
                });
            }
        }
        Ok(())
    }
}
