//! Roofs people put up for themselves (R14, D92).
//!
//! What somebody builds with their own timber shelters them and whoever they
//! live with, on the cell where it stands. It keeps the rain, the wind and
//! the sun off; nothing heats it.
//!
//! A close friend with a home takes in people who were put out of theirs.
//! Somebody from the town with nobody to do that, who has had enough of being
//! out in the weather, builds one: they walk to the nearest ground nobody
//! has taken where there are trees, cut the wood, and put up a hut. Each of
//! those is a job of its own that takes its real time, and they take up the
//! next only when they choose shelter or building over whatever else they
//! want, so it can take them days. The rest of their household, and friends
//! at a loose end, come and lend a hand.

use std::collections::{BTreeMap, BTreeSet};

use mk_core::human::HumanStatus;
use mk_island::DomainLevel;

use super::actions::{
    is_adjacent, min_structure_wood_kg, ActiveTimedActionKind, NativeTimedActionCommand,
    TimedActionRequest,
};
use super::embodiment::{CognitionProvider, MINIMUM_ADULT_CONSENT_AGE_YEARS};
use super::geophysics::is_buildable_cell;
use super::housing::SECONDS_PER_YEAR;
use super::labour::LabourError;
use super::life::{IslandLife, IslandLifeError};
use super::materials::Material;
use crate::humans::bonds::Closeness;
use crate::humans::{feelings, ActionKind};
use crate::resource_economy::{structure_shelter_quality, RecipeId};
use crate::validation::ReferenceDomain;

type Cell = (usize, usize);

/// What somebody is about when nothing presses, and a friend could do with a
/// hand: company, building, or wandering about. A choice.
const AT_A_LOOSE_END: [ActionKind; 3] = [
    ActionKind::SocialApproach,
    ActionKind::Build,
    ActionKind::Explore,
];

/// How far (cells) somebody goes to look for ground to build on.
const SEARCH_CELLS: usize = 5;

/// The roofs people have built, and whom each covers.
#[derive(Debug, Clone, Default)]
pub struct Roofs {
    /// Those nobody in particular built.
    open: BTreeMap<Cell, f64>,
    of: BTreeMap<String, BTreeMap<Cell, f64>>,
}

impl Roofs {
    /// How well a roof of theirs, or of nobody's, covers `id` at `cell`: 0
    /// to 1, and 0 where there is none.
    pub fn over(&self, id: &str, cell: Cell) -> f64 {
        let theirs = self.of.get(id).and_then(|cells| cells.get(&cell));
        let open = self.open.get(&cell);
        theirs
            .copied()
            .unwrap_or(0.0)
            .max(open.copied().unwrap_or(0.0))
    }
}

impl IslandLife {
    /// Who `id` lives with, by name: their household in the town, or
    /// themselves.
    fn lives_with(&self, id: &str) -> String {
        self.town_household(id).unwrap_or_else(|| id.to_string())
    }

    /// The roofs people have built, and whom each covers.
    pub fn built_roofs(&self) -> Roofs {
        let mut roofs = Roofs::default();
        if self.economy.structures.is_empty() {
            return roofs;
        }
        let mut by_household: BTreeMap<String, BTreeMap<Cell, f64>> = BTreeMap::new();
        for s in &self.economy.structures {
            let (Some(quality), Ok(row), Ok(col)) = (
                structure_shelter_quality(s.recipe),
                usize::try_from(s.position.row),
                usize::try_from(s.position.col),
            ) else {
                continue;
            };
            let cells = match self.builders.get(&s.id) {
                Some(builder) => by_household.entry(self.lives_with(builder)).or_default(),
                None => &mut roofs.open,
            };
            let best = cells.entry((row, col)).or_insert(0.0);
            *best = best.max(quality);
        }
        if !by_household.is_empty() {
            for human in self.humans.registry.iter() {
                let id = human.agent_id();
                if let Some(cells) = by_household.get(&self.lives_with(id)) {
                    roofs.of.insert(id.to_string(), cells.clone());
                }
            }
        }
        roofs
    }

    /// What people have built rots for `dt_s`: its wood goes out of use as
    /// fast as sawn wood does (D107), into the soil of the town's cell.
    /// Nothing happens while nobody has built anything.
    pub(super) fn buildings_rot(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        if self.materials.structure_count() == 0 {
            return Ok(());
        }
        const HALF_LIFE: &str = "sawn_wood_half_life";
        let half_life_years = self
            .labour
            .library()
            .item(ReferenceDomain::Industry, HALF_LIFE)
            .and_then(|i| i.point())
            .ok_or_else(|| {
                IslandLifeError::Labour(LabourError::MissingReference(HALF_LIFE.into()))
            })?;
        let (row, col) = self.town_cell.unwrap_or(self.food_cell);
        let area_m2 = self.domain.cell_area_m2(DomainLevel::Medium);
        let i = row * self.domain.cols(DomainLevel::Medium) + col;
        self.audited(|life, ledger| {
            let lost_kgc =
                life.materials
                    .decay_structures(dt_s / SECONDS_PER_YEAR, half_life_years, ledger);
            let biome = *life.ecology.biome_grid.get(row, col);
            if let Some(soil) = life.ecology.soil.as_mut() {
                soil.receive_plants(i, biome, lost_kgc / area_m2);
            }
        })
    }

    /// The grown townspeople who have no home in the town, their own or a
    /// friend's, and no hut of their household's.
    fn without_a_roof(&self) -> Vec<String> {
        let housed = self.housed_in_town();
        let huts: BTreeSet<String> = self
            .economy
            .structures
            .iter()
            .filter(|s| makes_a_home(s.recipe))
            .filter_map(|s| self.builders.get(&s.id))
            .map(|builder| self.lives_with(builder))
            .collect();
        self.townsfolk
            .iter()
            .filter(|id| !housed.contains_key(*id))
            .filter(|id| {
                self.humans.registry.get_human(id).is_some_and(|h| {
                    matches!(h.profile.status, HumanStatus::Alive)
                        && h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS
                })
            })
            .filter(|id| !huts.contains(&self.lives_with(id)))
            .cloned()
            .collect()
    }

    /// Close friends take in people who were put out of their home. Once a
    /// day whoever is staying with somebody moves on if they have a home of
    /// their own again or their hosts have none, and a household with no
    /// roof is asked in by the closest friend one of its grown-ups has among
    /// those with a home and no other guests.
    pub(super) fn take_people_in(&mut self) {
        let Some(housing) = self.housing.as_ref() else {
            return;
        };
        if housing.homes.iter().all(|h| !h.tenancy.evicted) && housing.guests.is_empty() {
            return;
        }
        let households = self.town_households();
        let has_home: BTreeSet<&str> = housing
            .homes
            .iter()
            .filter(|h| !h.tenancy.evicted && households.contains_key(&h.household))
            .map(|h| h.household.as_str())
            .collect();
        let mut guests = housing.guests.clone();
        guests.retain(|guest, host| {
            households.contains_key(guest)
                && !has_home.contains(guest.as_str())
                && has_home.contains(host.as_str())
        });
        let has_home: BTreeSet<String> = has_home.into_iter().map(String::from).collect();
        let staying = |guests: &BTreeMap<String, String>| guests.values().cloned().collect();
        let mut asked_in = Vec::new();
        for person in self.without_a_roof() {
            let Some(household) = self.town_household(&person) else {
                continue;
            };
            if guests.contains_key(&household) {
                continue;
            }
            let full: BTreeSet<String> = staying(&guests);
            let friend = has_home
                .iter()
                .filter(|home| !full.contains(*home))
                .flat_map(|home| households[home].iter().map(move |id| (home, id)))
                .filter_map(|(home, id)| Some((home, self.would_take_in(id, &person)?)))
                .max_by(|(a, x), (b, y)| x.1.total_cmp(&y.1).then_with(|| b.cmp(a)));
            if let Some((home, (host, _))) = friend {
                guests.insert(household.clone(), home.clone());
                asked_in.push((household, host));
            }
        }
        if let Some(housing) = self.housing.as_mut() {
            housing.guests = guests;
        }
        for (household, host) in asked_in {
            self.moves(&host, feelings::GAVE_SOMETHING);
            for guest in &households[&household] {
                self.moves(guest, feelings::TAKEN_IN);
            }
        }
    }

    /// `host`, and how long they have known `person`, if they would take
    /// them into their home: a close friend.
    fn would_take_in(&self, host: &str, person: &str) -> Option<(String, f64)> {
        let human = self.humans.registry.get_human(host)?;
        let willing = self.would_help(host, person, Closeness::CloseFriend);
        let hours = human.time_together.get(person).copied().unwrap_or(0.0);
        willing.then(|| (host.to_string(), hours))
    }

    /// Whether `helper` would put themselves out for `person`: a grown-up of
    /// their own mind who is at least this close to them and does not hold
    /// much against them.
    pub(super) fn would_help(&self, helper: &str, person: &str, at_least: Closeness) -> bool {
        matches!(self.cognition_provider(helper), CognitionProvider::Native)
            && self.humans.registry.get_human(helper).is_some_and(|h| {
                h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS
                    && h.closeness_to(person) >= at_least
                    && h.grudge_against(person) < feelings::KEEPS_AWAY
            })
    }

    /// Whether `id` is free just now and has chosen one of these `wishes`.
    fn is_free_and_wants(&self, id: &str, wishes: &[ActionKind]) -> bool {
        matches!(self.cognition_provider(id), CognitionProvider::Native)
            && !self.is_on_an_errand(id)
            && !self.at_table.contains(id)
            && self.humans.registry.get_human(id).is_some_and(|h| {
                matches!(h.profile.status, HumanStatus::Alive)
                    && !h.circadian.asleep
                    && wishes.contains(&h.economy_action.kind)
            })
    }

    /// Friends with a home of their own go and help whoever is building
    /// theirs, when they are at a loose end (R7).
    fn friends_lend_a_hand(&mut self, homeless: &[String], builders: &BTreeSet<String>) {
        for friend in self.townsfolk.clone() {
            if homeless.contains(&friend) || !self.is_free_and_wants(&friend, &AT_A_LOOSE_END) {
                continue;
            }
            let builder = builders
                .iter()
                .find(|b| self.would_help(&friend, b, Closeness::Friend));
            let Some(builder) = builder else {
                continue;
            };
            let Some(request) = self.go_and_help(&friend, builder) else {
                continue;
            };
            let there = matches!(request, TimedActionRequest::LendAHand { .. });
            let started = self.submit_native_timed_action(NativeTimedActionCommand {
                inhabitant_id: friend.clone(),
                request,
            });
            if there && started.is_ok() {
                self.moves(&friend, feelings::GAVE_SOMETHING);
                self.moves(builder, feelings::GIVEN_SOMETHING);
            }
        }
    }

    /// Whoever has no roof and has just chosen shelter or building takes up
    /// the next job towards a hut. One of a household does it, and the
    /// others who want one lend them a hand (R7).
    pub(super) fn take_up_a_roof(&mut self) {
        // Without the town's homes nobody has been put out of one.
        if self.housing.is_none() {
            return;
        }
        let homeless = self.without_a_roof();
        if homeless.is_empty() {
            return;
        }
        let mut building: BTreeMap<String, String> = self
            .actions
            .active
            .iter()
            .filter(|(_, a)| a.kind.shared_task().is_some())
            .map(|(id, _)| (self.lives_with(id), id.clone()))
            .collect();
        let hut_kg = min_structure_wood_kg(RecipeId::WoodenShelter);
        let has_the_wood: BTreeMap<String, String> = homeless
            .iter()
            .filter(|id| self.available_material_for(id, Material::Wood) >= hut_kg)
            .map(|id| (self.lives_with(id), id.clone()))
            .collect();
        for id in homeless.iter().cloned() {
            let household = self.lives_with(&id);
            let willing =
                self.is_free_and_wants(&id, &[ActionKind::SeekShelter, ActionKind::Build]);
            if !willing {
                continue;
            }
            // Whoever has cut the wood is the one to build with it.
            let leader = building
                .get(&household)
                .or_else(|| has_the_wood.get(&household))
                .filter(|leader| **leader != id);
            let request = match leader {
                Some(leader) => self.go_and_help(&id, leader),
                None => self.next_towards_a_hut(&id),
            };
            let Some(request) = request else {
                continue;
            };
            // Refused, they try again when they next want to.
            let _ = self.submit_native_timed_action(NativeTimedActionCommand {
                inhabitant_id: id.clone(),
                request,
            });
            let job = self.actions.active.get(&id);
            if job.is_some_and(|a| a.kind.shared_task().is_some()) {
                building.insert(household, id);
            }
        }
        let builders = homeless
            .iter()
            .filter(|id| {
                let job = self.actions.active.get(*id);
                job.is_some_and(|a| a.kind.shared_task().is_some())
            })
            .cloned()
            .collect();
        self.friends_lend_a_hand(&homeless, &builders);
    }

    /// What `id` does to help `leader`: lend them a hand if they are at it
    /// here, or walk to where they are.
    fn go_and_help(&self, id: &str, leader: &str) -> Option<TimedActionRequest> {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let here = self.standing_cell(id, rows, cols);
        let there = self.standing_cell(leader, rows, cols);
        if self.is_dark_at(here) {
            return None;
        }
        if here == there {
            let to = leader.to_string();
            return self
                .job_to_share(id, leader)
                .map(|_| TimedActionRequest::LendAHand { to });
        }
        let (row, col) = self.way_to(here, |cell| cell == there)?;
        Some(TimedActionRequest::TravelLand {
            dest_row: row,
            dest_col: col,
        })
    }

    /// What `id` has to do next to get a hut up: walk to ground that will
    /// do, cut the wood, or build. None in the dark, or with no such ground
    /// near.
    fn next_towards_a_hut(&self, id: &str) -> Option<TimedActionRequest> {
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let here = self.standing_cell(id, rows, cols);
        if self.is_dark_at(here) {
            return None;
        }
        let recipe = RecipeId::WoodenShelter;
        let needs_kg = min_structure_wood_kg(recipe);
        let has_kg = (self.available_material_for(id, Material::Wood)
            - self.actions.reserved_wood_for(id))
        .max(0.0);
        if self.may_build_on(id, here) {
            return Some(if has_kg >= needs_kg {
                TimedActionRequest::ConstructStructure {
                    recipe,
                    row: here.0,
                    col: here.1,
                    wood_kg: needs_kg,
                }
            } else {
                TimedActionRequest::HarvestForest {
                    kg_wanted: needs_kg - has_kg,
                }
            });
        }
        let (row, col) = self.way_to(here, |cell| self.may_build_on(id, cell))?;
        Some(TimedActionRequest::TravelLand {
            dest_row: row,
            dest_col: col,
        })
    }

    /// The first cell to walk to from `here` on the shortest way over land
    /// to one that will do.
    fn way_to(&self, here: Cell, will_do: impl Fn(Cell) -> bool) -> Option<Cell> {
        let land = &self.physical.geophysics.land_mask;
        let mut first_step: BTreeMap<Cell, Cell> = BTreeMap::from([(here, here)]);
        let mut edge = vec![here];
        for _ in 0..SEARCH_CELLS {
            let mut next = Vec::new();
            for at in edge {
                for row in at.0.saturating_sub(1)..=at.0 + 1 {
                    for col in at.1.saturating_sub(1)..=at.1 + 1 {
                        let to = (row, col);
                        if !is_adjacent(at, to)
                            || first_step.contains_key(&to)
                            || land.get_safe(row, col) != Some(&true)
                        {
                            continue;
                        }
                        let first = if at == here { to } else { first_step[&at] };
                        if will_do(to) {
                            return Some(first);
                        }
                        first_step.insert(to, first);
                        next.push(to);
                    }
                }
            }
            edge = next;
        }
        None
    }

    /// Whether `id` may put a hut up on `cell` and would find the wood for
    /// it there: open ground with trees, level enough, that is neither the
    /// town nor the estate nor anybody else's.
    fn may_build_on(&self, id: &str, cell: Cell) -> bool {
        let geophysics = &self.physical.geophysics;
        let taken = |row: i32, col: i32| (row, col) == (cell.0 as i32, cell.1 as i32);
        self.town_cell != Some(cell)
            && !self.on_estate_land(cell)
            && self.grows_trees(cell)
            && self
                .society
                .parcels
                .get(&cell)
                .is_none_or(|parcel| parcel.owner_id == id)
            && !self
                .economy
                .structures
                .iter()
                .any(|s| taken(s.position.row, s.position.col))
            && !self.actions.active.iter().any(|(who, a)| {
                who != id
                    && matches!(&a.kind, ActiveTimedActionKind::ConstructStructure { row, col, .. }
                        if (*row, *col) == cell)
            })
            && is_buildable_cell(
                &geophysics.elevation_m,
                &geophysics.land_mask,
                self.domain.cell_size_m(DomainLevel::Medium),
                cell.0,
                cell.1,
            )
    }
}

impl IslandLife {
    /// Whether wood can be cut at `cell`.
    fn grows_trees(&self, (row, col): Cell) -> bool {
        self.ecology
            .biomass_kgc_m2
            .get_safe(row, col)
            .is_some_and(|kgc| *kgc > 0.0)
            && mk_core::biomes::biome_resources(*self.ecology.biome_grid.get(row, col))
                .iter()
                .any(|r| r.kind == mk_core::biomes::ResourceKind::Wood)
    }
}

/// Whether people can live under it: a workshop or a store keeps the rain
/// off, but is no home.
fn makes_a_home(recipe: RecipeId) -> bool {
    matches!(recipe, RecipeId::WoodenShelter | RecipeId::StoneHouse)
}

#[cfg(test)]
mod tests {
    use super::super::illness::tests::island;
    use super::*;

    /// A wooden building loses a day's share of its half-life every day the
    /// island runs, a stone one nothing, and the books close.
    #[test]
    fn what_people_have_built_of_wood_rots_day_by_day() {
        let mut life = island();
        life.advance(60).unwrap();
        for material in [Material::Wood, Material::Stone] {
            life.audited(|life, ledger| {
                life.materials.inject(material, 1_000.0, ledger).unwrap();
            })
            .unwrap();
            life.materials.build(material, 1_000.0).unwrap();
        }
        let built = |life: &IslandLife| life.materials.structures_kg();
        let before = built(&life);
        life.advance(86_400 - life.sim_time_s).unwrap();
        let lost = before - built(&life);
        let day = 1.0 - (-86_400.0 / SECONDS_PER_YEAR / 35.0).exp2();
        assert!((lost - 1_000.0 * day).abs() < 1e-6, "{lost} kg");
    }
}
