//! Gem Forestry: one worker who fells the town's trees, keeps the founders'
//! woodstore and every home's stocked with firewood, and builds the town another home when somebody needs
//! one (owner, 2026-10-13; D101).
//!
//! Each tree takes its real time with an axe and leaves the living biomass
//! of the cell. A home takes the timber in the reference house's wall frames
//! and the hours to put it up; what the saw leaves over is firewood. The
//! home belongs to Gem Homes, which lets it like the others.

use mk_island::DomainLevel;

use super::actions::REFERENCE_30CM_TREE_WOOD_KG;
use super::bottled_gas::HomeGas;
use super::economy::island::Tenancy;
use super::economy::market::Meters;
use super::economy::money::BillingAccount;
use super::home_fires::HomeFire;
use super::housing::{TownHome, TownKitchen};
use super::industry::construction::HouseModel;
use super::labour::{LabourError, LabourTool};
use super::life::{IslandLife, IslandLifeError};
use super::materials::Material;
use super::skills::Task;
use super::town;
use crate::humans::bonds::Closeness;
use crate::validation::ReferenceDomain;

/// Days of cooking the founders' woodstore is kept stocked for. A choice.
const WOODSTORE_DAYS: f64 = 56.0;
/// Putting up a home once its timber is felled, sawing included (h). A
/// choice: published hours are for single jobs, not for a whole house.
const HOUSE_H: f64 = 1_200.0;
/// Bedrooms in a home the town builds. A choice.
const BEDROOMS: u8 = 3;

/// Timber for one home.
struct Timber {
    /// Wood to fell for it (kg).
    felled_kg: f64,
    /// Of that, what ends up in its walls (kg).
    in_the_walls_kg: f64,
}

impl IslandLife {
    fn timber_for_a_home(&self) -> Result<Timber, IslandLifeError> {
        let missing =
            |key: &str| IslandLifeError::Labour(LabourError::MissingReference(key.to_string()));
        let library = self.labour.library();
        let house = HouseModel::from_reference(library).map_err(|e| missing(&e.0))?;
        const LOGS: &str = "softwood_roundwood_per_sawnwood_nz";
        let logs_per_sawn = library
            .item(ReferenceDomain::Industry, LOGS)
            .and_then(|i| i.point())
            .ok_or_else(|| missing(LOGS))?;
        let kg_per_m3 = library
            .item(ReferenceDomain::Geology, "material_density_intrinsic")
            .and_then(|i| i.table())
            .and_then(|t| t.get("wood", "density_kg_m3"))
            .ok_or_else(|| missing("material_density_intrinsic/wood"))?;
        let in_the_walls_kg = house.wall_framing_m3() * kg_per_m3;
        Ok(Timber {
            felled_kg: in_the_walls_kg * logs_per_sawn,
            in_the_walls_kg,
        })
    }

    /// Hours an experienced hand takes to fell a kilogram of wood.
    fn felling_h_per_kg(&self) -> Result<f64, IslandLifeError> {
        let tree = self
            .labour
            .fell_tree(LabourTool::SteelAxe, 30.0)
            .map_err(IslandLifeError::Labour)?;
        Ok(tree.duration_s / 3_600.0 / REFERENCE_30CM_TREE_WOOD_KG)
    }

    /// Hours it takes to split a kilogram of firewood.
    fn splitting_h_per_kg(&self) -> Result<f64, IslandLifeError> {
        let (h_per_m3, density) = self.splitting_h_per_m3_and_density()?;
        Ok(h_per_m3 / density)
    }

    /// Firewood the founders' woodstore holds when it is full (kg).
    fn full_woodstore_kg(&self) -> f64 {
        let household = self.founders_household().len() as f64;
        self.wood_burner
            .as_ref()
            .map_or(0.0, |b| b.spec.cooking_kg(household * WOODSTORE_DAYS))
    }

    /// Whether the founders' woodstore is under half full.
    pub(super) fn woodstore_is_low(&self) -> bool {
        self.woodstore_short_kg() > 0.5 * self.full_woodstore_kg()
    }

    /// Firewood the founders' woodstore is short of (kg). Nobody else's wood
    /// is in it.
    fn woodstore_short_kg(&self) -> f64 {
        (self.full_woodstore_kg() - self.founders_wood_kg()).max(0.0)
    }

    /// Whether the town is short of a home: none stands empty, and a home is
    /// full past its beds or partners have to live apart; or somebody who
    /// works on the estate has no cottage there.
    pub fn a_home_is_wanted(&self) -> bool {
        self.a_cottage_is_wanted()
            || self.empty_home(1).is_none()
                && (self.a_home_is_too_full()
                    || self.townsfolk.iter().any(|a| {
                        self.partner_of(a).is_some_and(|b| {
                            let (of_a, of_b) = (self.town_household(a), self.town_household(&b));
                            of_a.is_some()
                                && of_b.is_some()
                                && of_a != of_b
                                && self.would_help(a, &b, Closeness::CloseFriend)
                                && self.would_help(&b, a, Closeness::CloseFriend)
                        })
                    }))
    }

    /// Hours of work waiting for the forester.
    pub fn forestry_hours_waiting(&self) -> Result<f64, IslandLifeError> {
        let Some(housing) = self.housing.as_ref() else {
            return Ok(0.0);
        };
        let per_kg = self.felling_h_per_kg()?;
        let mut hours = self.woodstore_short_kg() * per_kg
            + self.homes_short_of_firewood_kg()? * (per_kg + self.splitting_h_per_kg()?);
        if housing.home_built_h > 0.0 || self.a_home_is_wanted() {
            let has_kg = self.society.holding(town::FORESTRY, Material::Wood);
            let timber = self.timber_for_a_home()?;
            hours += (timber.felled_kg - has_kg).max(0.0) * per_kg + HOUSE_H - housing.home_built_h;
        }
        Ok(hours)
    }

    /// `id`, at work for Gem Forestry, gets on with it for up to `hours`.
    /// Returns how long there was something to do.
    pub(super) fn forestry_work(&mut self, id: &str, hours: f64) -> Result<f64, IslandLifeError> {
        let waiting = self.forestry_hours_waiting()?;
        let hours = hours.min(waiting);
        if hours <= 0.0 {
            return Ok(0.0);
        }
        let short_kg = self.woodstore_short_kg();
        if short_kg > 0.0 {
            self.fell_for(id, None, short_kg, hours)?;
            return Ok(hours);
        }
        let mut left = hours;
        while let Some((home, room_kg)) = self.next_for_firewood()? {
            let used = self.firewood_for(id, &home, room_kg, left)?;
            left = (left - used).max(0.0);
            // Out of time, or of trees.
            if used <= 0.0 || left <= 0.0 {
                break;
            }
        }
        let building = self.housing.as_ref().is_some_and(|h| h.home_built_h > 0.0);
        if left <= 0.0 || !(building || self.a_home_is_wanted()) {
            return Ok(hours - left);
        }
        let timber = self.timber_for_a_home()?;
        let has_kg = self.society.holding(town::FORESTRY, Material::Wood);
        if !building && has_kg < timber.felled_kg {
            self.fell_for(id, Some(town::FORESTRY), timber.felled_kg - has_kg, left)?;
            return Ok(hours);
        }
        self.build_a_home(id, left, &timber)?;
        Ok(hours)
    }

    /// `id` fells and splits up to `kg` of firewood for `home` in `hours`.
    /// Returns how long it took (h).
    fn firewood_for(
        &mut self,
        id: &str,
        home: &str,
        kg: f64,
        hours: f64,
    ) -> Result<f64, IslandLifeError> {
        let now_s = self.sim_time_s as f64;
        let slower = |task| self.skills.time_factor(&self.learning, id, task, now_s);
        let felling = self.felling_h_per_kg()? * slower(Task::Felling);
        let splitting = self.splitting_h_per_kg()? * slower(Task::Splitting);
        let (_, density) = self.splitting_h_per_m3_and_density()?;
        let kg = kg.min(hours / (felling + splitting));
        let felled_kg = self.fell_for(id, Some(home), kg, kg * felling)?;
        self.skills.practise(
            &self.learning,
            id,
            Task::Splitting,
            felled_kg / density,
            now_s,
        );
        let met = self
            .labour
            .met("chopping_splitting_wood")
            .map_err(IslandLifeError::Labour)?;
        self.works_hard(id, met, felled_kg * splitting)?;
        Ok(felled_kg * (felling + splitting))
    }

    /// `id` fells up to `kg` of wood for `hours`: `owner`'s, or for the
    /// founders' woodstore. Returns how much (kg).
    fn fell_for(
        &mut self,
        id: &str,
        owner: Option<&str>,
        kg: f64,
        hours: f64,
    ) -> Result<f64, IslandLifeError> {
        let Some(cell) = self.town_cell else {
            return Ok(0.0);
        };
        let now_s = self.sim_time_s as f64;
        let slower = self
            .skills
            .time_factor(&self.learning, id, Task::Felling, now_s);
        let wanted_kg = kg.min(hours / slower / self.felling_h_per_kg()?);
        let area = self.domain.cell_area_m2(DomainLevel::Medium);
        let mut felled_kg = 0.0;
        self.audited(|life, ledger| {
            felled_kg = life
                .materials
                .gather_biotic(
                    Material::Wood,
                    wanted_kg,
                    &mut life.ecology,
                    cell,
                    area,
                    ledger,
                )
                .unwrap_or(0.0);
        })?;
        if let Some(owner) = owner.filter(|_| felled_kg > 0.0) {
            self.society
                .credit_holding(owner, Material::Wood, felled_kg);
        }
        self.skills.practise(
            &self.learning,
            id,
            Task::Felling,
            felled_kg / REFERENCE_30CM_TREE_WOOD_KG,
            now_s,
        );
        let met = self
            .labour
            .fell_tree(LabourTool::SteelAxe, 30.0)
            .map_err(IslandLifeError::Labour)?
            .met;
        self.works_hard(id, met, hours)?;
        Ok(felled_kg)
    }

    /// `id` puts `hours` into the home being built, and lets it be lived in
    /// once it is finished.
    fn build_a_home(
        &mut self,
        id: &str,
        hours: f64,
        timber: &Timber,
    ) -> Result<(), IslandLifeError> {
        let met = self
            .labour
            .met("carpentry_general")
            .map_err(IslandLifeError::Labour)?;
        let now_s = self.sim_time_s as f64;
        let slower = self
            .skills
            .time_factor(&self.learning, id, Task::Building, now_s);
        let started = self.housing.as_ref().is_some_and(|h| h.home_built_h > 0.0);
        if !started {
            // The timber goes into its frame; the offcuts are firewood.
            self.society
                .debit_holding(town::FORESTRY, Material::Wood, timber.felled_kg)
                .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
            self.materials
                .build(Material::Wood, timber.in_the_walls_kg)
                .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
        }
        let on_estate = self.a_cottage_is_wanted();
        let Some(housing) = self.housing.as_mut() else {
            return Ok(());
        };
        housing.home_built_h += hours / slower;
        if housing.home_built_h >= HOUSE_H {
            housing.home_built_h = 0.0;
            housing.homes.push(new_home(&housing.homes, on_estate));
            self.skills
                .practise(&self.learning, id, Task::Building, 1.0, now_s);
        }
        self.works_hard(id, met, hours)
    }

    /// `id` worked at `met` for `hours`, and their body with them.
    fn works_hard(&mut self, id: &str, met: f64, hours: f64) -> Result<(), IslandLifeError> {
        let dt_s = hours * 3_600.0;
        self.stands_cooking(id, met, dt_s, dt_s)?;
        self.physiques
            .record(&self.physique_models, id, met, dt_s, 0.0);
        Ok(())
    }
}

/// The next home, with nobody in it yet: in the town, or a cottage for the
/// estate's staff.
fn new_home(homes: &[TownHome], on_estate: bool) -> TownHome {
    let taken = |n: u32| homes.iter().any(|h| h.household == format!("{BUILT}{n}"));
    let n = (1..).find(|n| !taken(*n)).expect("a number is free");
    TownHome {
        household: format!("{BUILT}{n}"),
        on_estate,
        bedrooms: BEDROOMS,
        tenancy: Tenancy::new(
            format!("New {} {n}", if on_estate { "Cottage" } else { "House" }),
            String::new(),
            0,
        ),
        meters: Meters::default(),
        power_bill: BillingAccount::new(),
        water_bill: BillingAccount::new(),
        school_bill: BillingAccount::new(),
        care_due: 0.0,
        gas: HomeGas::default(),
        fire: HomeFire::default(),
        kitchen: TownKitchen::default(),
        owner: None,
    }
}

/// What the homes the town has built are listed under.
const BUILT: &str = "town-new";
