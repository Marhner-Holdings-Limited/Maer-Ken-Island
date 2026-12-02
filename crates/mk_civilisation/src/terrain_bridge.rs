//! Read-only geographic overlay using the original island's canonical wire format.
use crate::{Error, ParcelView, World};
use mk_island_api::Terrain;
use serde::Serialize;

#[derive(Clone, Serialize)]
pub struct LocatedParcel {
    pub parcel: ParcelView,
    pub row: usize,
    pub col: usize,
    pub east_m: f64,
    pub north_m: f64,
    pub elevation_m: f32,
}
#[derive(Clone, Serialize)]
pub struct TerrainOverlay {
    pub terrain_digest: String,
    pub origin_row: usize,
    pub origin_col: usize,
    pub cell_size_m: f32,
    pub parcels: Vec<LocatedParcel>,
}
impl TerrainOverlay {
    pub fn from_bytes(
        bytes: &[u8],
        origin_row: usize,
        origin_col: usize,
        world: &World,
    ) -> Result<Self, Error> {
        let terrain = Terrain::parse(bytes).map_err(|_| Error::Invalid)?;
        if !terrain.cell_size_m.is_finite() || terrain.cell_size_m <= 0.0 {
            return Err(Error::Invalid);
        }
        for row_offset in 0..5 {
            for col_offset in 0..5 {
                let row = origin_row.checked_add(row_offset).ok_or(Error::Invalid)?;
                let col = origin_col.checked_add(col_offset).ok_or(Error::Invalid)?;
                if !terrain.is_land(row, col).ok_or(Error::Invalid)? {
                    return Err(Error::Forbidden);
                }
            }
        }
        Self {
            terrain_digest: blake3::hash(bytes).to_hex().to_string(),
            origin_row,
            origin_col,
            cell_size_m: terrain.cell_size_m,
            parcels: Vec::new(),
        }
        .project(&terrain, world)
    }

    pub(crate) fn project(&self, terrain: &Terrain, world: &World) -> Result<Self, Error> {
        let mut parcels = Vec::new();
        for parcel in world.parcels() {
            let (row, col) = if world.has_authoritative_terrain() {
                (
                    usize::from(parcel.position.y),
                    usize::from(parcel.position.x),
                )
            } else {
                (
                    self.origin_row
                        .checked_add(usize::from(parcel.position.y))
                        .ok_or(Error::Invalid)?,
                    self.origin_col
                        .checked_add(usize::from(parcel.position.x))
                        .ok_or(Error::Invalid)?,
                )
            };
            if !terrain.is_land(row, col).ok_or(Error::Invalid)? {
                return Err(Error::Forbidden);
            }
            let elevation_m = terrain.elevation_at(row, col).ok_or(Error::Invalid)?;
            if !elevation_m.is_finite() {
                return Err(Error::Invalid);
            }
            let (east_m, north_m) = terrain.centre_m(row, col);
            parcels.push(LocatedParcel {
                parcel,
                row,
                col,
                east_m,
                north_m,
                elevation_m,
            });
        }
        Ok(Self {
            terrain_digest: self.terrain_digest.clone(),
            origin_row: self.origin_row,
            origin_col: self.origin_col,
            cell_size_m: self.cell_size_m,
            parcels,
        })
    }
}
