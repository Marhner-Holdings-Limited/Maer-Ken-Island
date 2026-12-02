//! The island's projected marine biomass, in the shared little-endian grid format.
//!
//! This is the upstream species projection in tonnes of live aquatic biomass
//! per medium cell. It is an observation, not a fishery quota or harvestable
//! surplus: downstream worlds must keep their own depletion ledger and must
//! not infer resilience or regrowth from this layer.

use serde::{Deserialize, Serialize};

pub const MAGIC: [u8; 4] = *b"MKIM";
pub const FORMAT: u16 = 1;
pub const HEADER_BYTES: usize = 4 + 2 + 4 + 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarineBiomassError {
    NotMarineBiomass,
    Format { found: u16, expected: u16 },
    Length { expected: usize, found: usize },
    InvalidDimensions,
    InvalidBiomass { cell: usize },
}

impl std::fmt::Display for MarineBiomassError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotMarineBiomass => f.write_str("bytes do not start with MKIM"),
            Self::Format { found, expected } => {
                write!(
                    f,
                    "marine biomass format {found} is unsupported; expected {expected}"
                )
            }
            Self::Length { expected, found } => {
                write!(f, "marine biomass needs {expected} bytes, received {found}")
            }
            Self::InvalidDimensions => f.write_str("marine biomass dimensions are invalid"),
            Self::InvalidBiomass { cell } => {
                write!(
                    f,
                    "marine biomass at cell {cell} must be finite and non-negative"
                )
            }
        }
    }
}

impl std::error::Error for MarineBiomassError {}

/// Sum of the upstream aquatic-species biomass projected onto each medium cell.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MarineBiomass {
    pub rows: usize,
    pub cols: usize,
    /// `rows * cols` live biomass values in tonnes; zero where no marine species project.
    pub biomass_t: Vec<f32>,
}

impl MarineBiomass {
    pub fn at(&self, row: usize, col: usize) -> Option<f32> {
        (row < self.rows && col < self.cols).then(|| self.biomass_t[row * self.cols + col])
    }

    fn validate(&self) -> Result<(), MarineBiomassError> {
        let cells = self
            .rows
            .checked_mul(self.cols)
            .ok_or(MarineBiomassError::InvalidDimensions)?;
        if self.rows == 0 || self.cols == 0 || self.biomass_t.len() != cells {
            return Err(MarineBiomassError::InvalidDimensions);
        }
        for (cell, biomass) in self.biomass_t.iter().enumerate() {
            if !biomass.is_finite() || *biomass < 0.0 {
                return Err(MarineBiomassError::InvalidBiomass { cell });
            }
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, MarineBiomassError> {
        self.validate()?;
        let rows = u32::try_from(self.rows).map_err(|_| MarineBiomassError::InvalidDimensions)?;
        let cols = u32::try_from(self.cols).map_err(|_| MarineBiomassError::InvalidDimensions)?;
        let mut out = Vec::with_capacity(HEADER_BYTES + self.biomass_t.len() * 4);
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&FORMAT.to_le_bytes());
        out.extend_from_slice(&rows.to_le_bytes());
        out.extend_from_slice(&cols.to_le_bytes());
        for value in &self.biomass_t {
            out.extend_from_slice(&value.to_le_bytes());
        }
        Ok(out)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, MarineBiomassError> {
        if bytes.len() < HEADER_BYTES || bytes[..4] != MAGIC {
            return Err(MarineBiomassError::NotMarineBiomass);
        }
        let format = u16::from_le_bytes([bytes[4], bytes[5]]);
        if format != FORMAT {
            return Err(MarineBiomassError::Format {
                found: format,
                expected: FORMAT,
            });
        }
        let rows = u32::from_le_bytes(bytes[6..10].try_into().expect("four bytes")) as usize;
        let cols = u32::from_le_bytes(bytes[10..14].try_into().expect("four bytes")) as usize;
        let cells = rows
            .checked_mul(cols)
            .ok_or(MarineBiomassError::InvalidDimensions)?;
        let expected = cells
            .checked_mul(4)
            .and_then(|size| size.checked_add(HEADER_BYTES))
            .ok_or(MarineBiomassError::InvalidDimensions)?;
        if bytes.len() != expected {
            return Err(MarineBiomassError::Length {
                expected,
                found: bytes.len(),
            });
        }
        let biomass_t = bytes[HEADER_BYTES..]
            .chunks_exact(4)
            .map(|value| f32::from_le_bytes(value.try_into().expect("four bytes")))
            .collect();
        let result = Self {
            rows,
            cols,
            biomass_t,
        };
        result.validate()?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_the_cell_grid_and_tonnes() {
        let stock = MarineBiomass {
            rows: 2,
            cols: 3,
            biomass_t: vec![0.0, 1.25, 2.5, 0.5, 0.0, 9.0],
        };
        let bytes = stock.encode().unwrap();
        assert_eq!(MarineBiomass::parse(&bytes).unwrap(), stock);
        assert_eq!(MarineBiomass::parse(&bytes).unwrap().at(1, 0), Some(0.5));
        assert_eq!(stock.at(2, 0), None);
    }

    #[test]
    fn malformed_sizes_and_non_physical_stocks_are_rejected() {
        assert_eq!(
            MarineBiomass::parse(b"MKIE"),
            Err(MarineBiomassError::NotMarineBiomass)
        );
        let stock = MarineBiomass {
            rows: 1,
            cols: 1,
            biomass_t: vec![f32::NAN],
        };
        assert_eq!(
            stock.encode(),
            Err(MarineBiomassError::InvalidBiomass { cell: 0 })
        );
        let mut bytes = MarineBiomass {
            rows: 1,
            cols: 1,
            biomass_t: vec![1.0],
        }
        .encode()
        .unwrap();
        bytes.pop();
        assert!(matches!(
            MarineBiomass::parse(&bytes),
            Err(MarineBiomassError::Length { .. })
        ));
    }
}
