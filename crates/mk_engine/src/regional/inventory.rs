//! Mass-based personal inventory and real containers (realism R2).
//!
//! A person carries things in physical containers (or in their hands), each
//! with its own tare mass, mass capacity, and volume capacity. Total carried
//! mass is always `tare + contents`, and load ratio is `total_mass_kg /
//! body_mass_kg` so physique and walking-pace modules see the real load.

use serde::{Deserialize, Serialize};

/// The kind of container (or bare hands) a person uses to carry items.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ContainerKind {
    Hands,
    Basket,
    Sack,
    Pack,
    Jerrycan,
}

impl ContainerKind {
    /// Default engineering parameters `(tare_kg, max_mass_kg, max_volume_l)`.
    /// Callers with measured equipment specs can override via [`Container::with_capacity`].
    pub const fn default_spec(self) -> (f64, f64, f64) {
        match self {
            Self::Hands => (0.0, 15.0, 20.0),
            Self::Basket => (0.8, 18.0, 35.0),
            Self::Sack => (0.4, 25.0, 50.0),
            Self::Pack => (1.5, 30.0, 60.0),
            Self::Jerrycan => (1.2, 22.0, 20.0),
        }
    }
}

/// A physical item carried inside a container.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarryItem {
    pub id: String,
    pub mass_kg: f64,
    pub volume_l: f64,
}

impl CarryItem {
    /// Construct a validated carry item with finite non-negative mass and volume.
    pub fn new(id: impl Into<String>, mass_kg: f64, volume_l: f64) -> Result<Self, InventoryError> {
        if !mass_kg.is_finite() || mass_kg < 0.0 {
            return Err(InventoryError::InvalidQuantity(
                "mass_kg must be finite and >= 0",
            ));
        }
        if !volume_l.is_finite() || volume_l < 0.0 {
            return Err(InventoryError::InvalidQuantity(
                "volume_l must be finite and >= 0",
            ));
        }
        Ok(Self {
            id: id.into(),
            mass_kg,
            volume_l,
        })
    }
}

/// Errors returned when validating or packing containers.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum InventoryError {
    #[error("invalid inventory quantity: {0}")]
    InvalidQuantity(&'static str),
    #[error("container index {index} out of bounds")]
    MissingContainer { index: usize },
    #[error(
        "mass capacity exceeded in {kind:?}: need {needed_kg:.2} kg, remaining {remaining_kg:.2} kg"
    )]
    ExceedsMassCapacity {
        kind: ContainerKind,
        needed_kg: f64,
        remaining_kg: f64,
    },
    #[error(
        "volume capacity exceeded in {kind:?}: need {needed_l:.2} L, remaining {remaining_l:.2} L"
    )]
    ExceedsVolumeCapacity {
        kind: ContainerKind,
        needed_l: f64,
        remaining_l: f64,
    },
}

/// A physical container with tare mass, mass capacity, and volume capacity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Container {
    pub kind: ContainerKind,
    pub tare_kg: f64,
    pub max_mass_kg: f64,
    pub max_volume_l: f64,
    pub items: Vec<CarryItem>,
}

impl Container {
    /// Create a container of `kind` with its default engineering parameters.
    pub fn new(kind: ContainerKind) -> Self {
        let (tare_kg, max_mass_kg, max_volume_l) = kind.default_spec();
        Self {
            kind,
            tare_kg,
            max_mass_kg,
            max_volume_l,
            items: Vec::new(),
        }
    }

    /// Create a container with explicit tare mass and capacity limits.
    pub fn with_capacity(
        kind: ContainerKind,
        tare_kg: f64,
        max_mass_kg: f64,
        max_volume_l: f64,
    ) -> Result<Self, InventoryError> {
        if !tare_kg.is_finite() || tare_kg < 0.0 {
            return Err(InventoryError::InvalidQuantity(
                "tare_kg must be finite and >= 0",
            ));
        }
        if !max_mass_kg.is_finite() || max_mass_kg < 0.0 {
            return Err(InventoryError::InvalidQuantity(
                "max_mass_kg must be finite and >= 0",
            ));
        }
        if !max_volume_l.is_finite() || max_volume_l < 0.0 {
            return Err(InventoryError::InvalidQuantity(
                "max_volume_l must be finite and >= 0",
            ));
        }
        Ok(Self {
            kind,
            tare_kg,
            max_mass_kg,
            max_volume_l,
            items: Vec::new(),
        })
    }

    /// Mass of all items currently inside this container (kg).
    pub fn contents_mass_kg(&self) -> f64 {
        self.items.iter().map(|i| i.mass_kg).sum()
    }

    /// Volume of all items currently inside this container (L).
    pub fn contents_volume_l(&self) -> f64 {
        self.items.iter().map(|i| i.volume_l).sum()
    }

    /// Total carried mass of this container including its tare (kg).
    pub fn total_mass_kg(&self) -> f64 {
        self.tare_kg + self.contents_mass_kg()
    }

    /// Remaining mass capacity (kg).
    pub fn remaining_mass_kg(&self) -> f64 {
        (self.max_mass_kg - self.contents_mass_kg()).max(0.0)
    }

    /// Remaining volume capacity (L).
    pub fn remaining_volume_l(&self) -> f64 {
        (self.max_volume_l - self.contents_volume_l()).max(0.0)
    }

    /// Whether `item` fits within both remaining mass and volume capacities.
    pub fn can_fit(&self, item: &CarryItem) -> bool {
        item.mass_kg.is_finite()
            && item.mass_kg >= 0.0
            && item.volume_l.is_finite()
            && item.volume_l >= 0.0
            && self.contents_mass_kg() + item.mass_kg <= self.max_mass_kg + 1e-12
            && self.contents_volume_l() + item.volume_l <= self.max_volume_l + 1e-12
    }

    /// Add `item` to this container, enforcing mass and volume limits.
    pub fn add_item(&mut self, item: CarryItem) -> Result<(), InventoryError> {
        if !item.mass_kg.is_finite() || item.mass_kg < 0.0 {
            return Err(InventoryError::InvalidQuantity(
                "mass_kg must be finite and >= 0",
            ));
        }
        if !item.volume_l.is_finite() || item.volume_l < 0.0 {
            return Err(InventoryError::InvalidQuantity(
                "volume_l must be finite and >= 0",
            ));
        }
        let remaining_kg = self.remaining_mass_kg();
        if self.contents_mass_kg() + item.mass_kg > self.max_mass_kg + 1e-12 {
            return Err(InventoryError::ExceedsMassCapacity {
                kind: self.kind,
                needed_kg: item.mass_kg,
                remaining_kg,
            });
        }
        let remaining_l = self.remaining_volume_l();
        if self.contents_volume_l() + item.volume_l > self.max_volume_l + 1e-12 {
            return Err(InventoryError::ExceedsVolumeCapacity {
                kind: self.kind,
                needed_l: item.volume_l,
                remaining_l,
            });
        }
        self.items.push(item);
        Ok(())
    }

    /// Remove and return the first item matching `id`, if present.
    pub fn remove_item(&mut self, id: &str) -> Option<CarryItem> {
        let pos = self.items.iter().position(|i| i.id == id)?;
        Some(self.items.remove(pos))
    }
}

/// Everything a person is currently carrying across their containers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PersonalInventory {
    pub containers: Vec<Container>,
}

impl PersonalInventory {
    /// Empty inventory with no containers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inventory starting with bare hands ready to carry items.
    pub fn with_hands() -> Self {
        Self {
            containers: vec![Container::new(ContainerKind::Hands)],
        }
    }

    /// Add a container and return its index.
    pub fn add_container(&mut self, container: Container) -> usize {
        self.containers.push(container);
        self.containers.len() - 1
    }

    /// Add `item` to container `container_idx`.
    pub fn add_item(
        &mut self,
        container_idx: usize,
        item: CarryItem,
    ) -> Result<(), InventoryError> {
        let container =
            self.containers
                .get_mut(container_idx)
                .ok_or(InventoryError::MissingContainer {
                    index: container_idx,
                })?;
        container.add_item(item)
    }

    /// Place `item` in the first container that has enough remaining mass and volume.
    pub fn add_item_to_any(&mut self, item: CarryItem) -> Result<usize, InventoryError> {
        if let Some(idx) = self.containers.iter().position(|c| c.can_fit(&item)) {
            self.containers[idx].add_item(item)?;
            return Ok(idx);
        }
        if let Some(first) = self.containers.first_mut() {
            first.add_item(item)?;
            Ok(0)
        } else {
            Err(InventoryError::MissingContainer { index: 0 })
        }
    }

    /// Remove and return the first item matching `id` from `container_idx`.
    pub fn remove_item(&mut self, container_idx: usize, id: &str) -> Option<CarryItem> {
        self.containers
            .get_mut(container_idx)
            .and_then(|c| c.remove_item(id))
    }

    /// Total tare mass of all carried containers (kg).
    pub fn tare_mass_kg(&self) -> f64 {
        self.containers.iter().map(|c| c.tare_kg).sum()
    }

    /// Total mass of all contents across all containers (kg).
    pub fn contents_mass_kg(&self) -> f64 {
        self.containers.iter().map(|c| c.contents_mass_kg()).sum()
    }

    /// Total carried mass including container tares and contents (kg).
    pub fn total_mass_kg(&self) -> f64 {
        self.tare_mass_kg() + self.contents_mass_kg()
    }

    /// Total volume of all contents across all containers (L).
    pub fn total_volume_l(&self) -> f64 {
        self.containers.iter().map(|c| c.contents_volume_l()).sum()
    }

    /// Ratio of total carried mass (tare + contents) to `body_mass_kg`.
    pub fn load_ratio(&self, body_mass_kg: f64) -> Result<f64, InventoryError> {
        if !body_mass_kg.is_finite() || body_mass_kg <= 0.0 {
            return Err(InventoryError::InvalidQuantity(
                "body_mass_kg must be finite and > 0",
            ));
        }
        Ok(self.total_mass_kg() / body_mass_kg)
    }

    /// Whether the current load ratio exceeds `max_load_fraction`.
    pub fn exceeds_max_load(
        &self,
        body_mass_kg: f64,
        max_load_fraction: f64,
    ) -> Result<bool, InventoryError> {
        if !max_load_fraction.is_finite() || max_load_fraction < 0.0 {
            return Err(InventoryError::InvalidQuantity(
                "max_load_fraction must be finite and >= 0",
            ));
        }
        Ok(self.load_ratio(body_mass_kg)? > max_load_fraction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_kinds_compute_tare_and_contents_mass() {
        for kind in [
            ContainerKind::Hands,
            ContainerKind::Basket,
            ContainerKind::Sack,
            ContainerKind::Pack,
            ContainerKind::Jerrycan,
        ] {
            let mut c = Container::new(kind);
            let tare = c.tare_kg;
            assert!((c.total_mass_kg() - tare).abs() < 1e-12);
            let item = CarryItem::new("sample", 2.5, 3.0).unwrap();
            c.add_item(item).unwrap();
            assert!((c.contents_mass_kg() - 2.5).abs() < 1e-12);
            assert!((c.total_mass_kg() - (tare + 2.5)).abs() < 1e-12);
        }
    }

    #[test]
    fn enforces_mass_and_volume_capacity_limits() {
        assert!(CarryItem::new("bad-mass", -1.0, 1.0).is_err());
        assert!(CarryItem::new("bad-vol", 1.0, f64::NAN).is_err());

        let mut can = Container::new(ContainerKind::Jerrycan);
        // Jerrycan default: max 22 kg, 20 L.
        can.add_item(CarryItem::new("water", 18.0, 18.0).unwrap())
            .unwrap();

        let too_heavy = CarryItem::new("lead", 5.0, 1.0).unwrap();
        assert!(matches!(
            can.add_item(too_heavy),
            Err(InventoryError::ExceedsMassCapacity {
                kind: ContainerKind::Jerrycan,
                ..
            })
        ));

        let too_bulky = CarryItem::new("foam", 1.0, 3.0).unwrap();
        assert!(matches!(
            can.add_item(too_bulky),
            Err(InventoryError::ExceedsVolumeCapacity {
                kind: ContainerKind::Jerrycan,
                ..
            })
        ));
    }

    #[test]
    fn personal_inventory_computes_total_mass_and_body_load_ratio() {
        let mut inv = PersonalInventory::new();
        let pack_idx = inv.add_container(Container::new(ContainerKind::Pack));
        let can_idx = inv.add_container(Container::new(ContainerKind::Jerrycan));

        inv.add_item(pack_idx, CarryItem::new("rations", 6.0, 10.0).unwrap())
            .unwrap();
        inv.add_item(can_idx, CarryItem::new("water", 15.0, 15.0).unwrap())
            .unwrap();

        // Pack tare 1.5 + Jerrycan tare 1.2 = 2.7; contents 6.0 + 15.0 = 21.0; total = 23.7 kg.
        assert!((inv.tare_mass_kg() - 2.7).abs() < 1e-12);
        assert!((inv.contents_mass_kg() - 21.0).abs() < 1e-12);
        assert!((inv.total_mass_kg() - 23.7).abs() < 1e-12);
        assert!((inv.total_volume_l() - 25.0).abs() < 1e-12);

        let ratio = inv.load_ratio(79.0).unwrap();
        assert!((ratio - 0.3).abs() < 1e-12);
        assert!(!inv.exceeds_max_load(79.0, 0.35).unwrap());
        assert!(inv.exceeds_max_load(79.0, 0.25).unwrap());
        assert!(inv.load_ratio(0.0).is_err());
    }

    #[test]
    fn add_item_to_any_and_remove_item_manage_containers_cleanly() {
        let mut inv = PersonalInventory::with_hands();
        let sack_idx = inv.add_container(Container::new(ContainerKind::Sack));
        assert_eq!(sack_idx, 1);

        // 16 kg exceeds Hands (15 kg) so it should automatically go into Sack (25 kg).
        let placed = inv
            .add_item_to_any(CarryItem::new("grain", 16.0, 22.0).unwrap())
            .unwrap();
        assert_eq!(placed, sack_idx);
        assert!((inv.containers[sack_idx].remaining_mass_kg() - 9.0).abs() < 1e-12);

        let removed = inv.remove_item(sack_idx, "grain").unwrap();
        assert_eq!(removed.id, "grain");
        assert!((inv.containers[sack_idx].remaining_mass_kg() - 25.0).abs() < 1e-12);
    }

    #[test]
    fn serde_round_trip_preserves_inventory_state() {
        let mut inv = PersonalInventory::with_hands();
        let basket = inv.add_container(Container::new(ContainerKind::Basket));
        inv.add_item(basket, CarryItem::new("berries", 3.2, 5.5).unwrap())
            .unwrap();

        let json = serde_json::to_string(&inv).unwrap();
        let restored: PersonalInventory = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, inv);
    }
}
