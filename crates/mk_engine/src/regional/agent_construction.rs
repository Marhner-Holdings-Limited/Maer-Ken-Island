//! Material-backed construction for trusted agent-world reducers.
pub use crate::agents::{CarryingState, ItemKind};
use crate::{agents::GridPosition, resource_economy::RecipeId};
use mk_island::DomainLevel;

use super::{geophysics::is_buildable_cell, life::IslandLife};

impl IslandLife {
    /// Apply one baseline structure recipe on the original regional grid.
    ///
    /// The caller must authorize the actor, location, and parcel, and must
    /// persist the inventory debit and engine update together. This is not
    /// an operator intervention or an authenticated gateway endpoint.
    pub fn build_agent_structure(
        &mut self,
        actor_id: &str,
        (row, col): (usize, usize),
        recipe: RecipeId,
        supplies: &mut CarryingState,
    ) -> Result<u64, &'static str> {
        if self.scenario.founders_enabled || self.humans.registry.count() != 0 {
            return Err("agent construction requires an unpopulated scenario");
        }
        let geography = &self.physical.geophysics;
        if !is_buildable_cell(
            &geography.elevation_m,
            &geography.land_mask,
            self.domain.cell_size_m(DomainLevel::Medium),
            row,
            col,
        ) {
            return Err("cell is not buildable");
        }
        let row = i32::try_from(row).map_err(|_| "row exceeds construction coordinates")?;
        let col = i32::try_from(col).map_err(|_| "column exceeds construction coordinates")?;
        self.economy.place_agent_structure(
            actor_id,
            recipe,
            GridPosition::new(row, col),
            self.tick,
            supplies,
        )
    }
}
