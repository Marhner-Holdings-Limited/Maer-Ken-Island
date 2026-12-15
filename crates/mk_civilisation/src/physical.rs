//! Deterministic prototype settlement grid. Not yet connected to regional terrain.
use crate::{Account, Entry, Error, World};
use mk_island_api::Terrain;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    /// Column from the island's western boundary.
    pub x: u16,
    /// Row from the island's southern boundary.
    pub y: u16,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    Timber,
    Stone,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub timber: u32,
    pub stone: u32,
}
impl Inventory {
    fn amount(&self, r: Resource) -> u32 {
        match r {
            Resource::Timber => self.timber,
            Resource::Stone => self.stone,
        }
    }
    fn amount_mut(&mut self, r: Resource) -> &mut u32 {
        match r {
            Resource::Timber => &mut self.timber,
            Resource::Stone => &mut self.stone,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalView {
    pub position: Position,
    pub inventory: Inventory,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParcelView {
    pub position: Position,
    pub kind: String,
    pub owner: Option<String>,
    pub remaining: Inventory,
    pub building: Option<String>,
}
#[derive(Serialize)]
pub struct PublicCell {
    pub position: Position,
    pub land: bool,
    pub claimed: bool,
    pub structure: Option<String>,
}

mod pos_map {
    use super::{ParcelView, Position};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S: Serializer>(
        map: &BTreeMap<Position, ParcelView>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let entries: Vec<(&Position, &ParcelView)> = map.iter().collect();
        entries.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<BTreeMap<Position, ParcelView>, D::Error> {
        let entries = Vec::<(Position, ParcelView)>::deserialize(d)?;
        Ok(entries.into_iter().collect())
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Physical {
    agents: BTreeMap<String, PhysicalView>,
    #[serde(with = "pos_map")]
    parcels: BTreeMap<Position, ParcelView>,
    offers: BTreeMap<String, OfferView>,
    #[serde(skip)]
    terrain: Option<Arc<Terrain>>,
    spawn: Position,
    initial_materials: Inventory,
}
const LAND_PRICE: u64 = 200;
const TIMBER_COST: u32 = 10;
const STONE_COST: u32 = 5;
impl Physical {
    pub(crate) fn new() -> Self {
        let mut parcels = BTreeMap::new();
        for x in 0..5 {
            for y in 0..5 {
                let position = Position { x, y };
                let (kind, remaining) = match (x, y) {
                    (0, 0) => ("commons", Inventory::default()),
                    (1, 0) => (
                        "forest",
                        Inventory {
                            timber: 100,
                            stone: 0,
                        },
                    ),
                    (2, 0) => (
                        "quarry",
                        Inventory {
                            timber: 0,
                            stone: 100,
                        },
                    ),
                    _ => ("land", Inventory::default()),
                };
                parcels.insert(
                    position,
                    ParcelView {
                        position,
                        kind: kind.into(),
                        owner: None,
                        remaining,
                        building: None,
                    },
                );
            }
        }
        Self {
            agents: BTreeMap::new(),
            parcels,
            offers: BTreeMap::new(),
            terrain: None,
            spawn: Position { x: 0, y: 0 },
            initial_materials: Inventory {
                timber: 100,
                stone: 100,
            },
        }
    }
    pub(crate) fn with_terrain(terrain: Arc<Terrain>, spawn: Position) -> Self {
        Self {
            agents: BTreeMap::new(),
            parcels: BTreeMap::new(),
            offers: BTreeMap::new(),
            terrain: Some(terrain),
            spawn,
            initial_materials: Inventory::default(),
        }
    }
    pub(crate) fn has_terrain(&self) -> bool {
        self.terrain.is_some()
    }

    pub(crate) fn attach_terrain(&mut self, terrain: Arc<Terrain>, spawn: Position) {
        self.terrain = Some(terrain);
        self.spawn = spawn;
    }

    pub(crate) fn admit(&mut self, agent: &str) {
        self.agents.insert(
            agent.into(),
            PhysicalView {
                position: self.spawn,
                inventory: Inventory::default(),
            },
        );
    }
}
impl World {
    pub(crate) fn public_cell(&self, position: Position) -> Result<PublicCell, Error> {
        let terrain = self.physical.terrain.as_ref().ok_or(Error::State)?;
        let land = terrain
            .is_land(usize::from(position.y), usize::from(position.x))
            .ok_or(Error::Unknown)?;
        let parcel = self.physical.parcels.get(&position);
        Ok(PublicCell {
            position,
            land,
            claimed: parcel.is_some_and(|land| land.owner.is_some()),
            structure: parcel.and_then(|land| land.building.clone()),
        })
    }

    pub fn physical_view(&self, agent: &str) -> Option<PhysicalView> {
        self.physical.agents.get(agent).cloned()
    }
    pub fn parcels(&self) -> Vec<ParcelView> {
        self.physical.parcels.values().cloned().collect()
    }
    pub fn move_to(&mut self, agent: &str, position: Position) -> Result<(), Error> {
        let a = self.physical.agents.get_mut(agent).ok_or(Error::Unknown)?;
        let distance = u32::from(a.position.x.abs_diff(position.x))
            + u32::from(a.position.y.abs_diff(position.y));
        let is_navigable = self.physical.terrain.as_ref().map_or_else(
            || self.physical.parcels.contains_key(&position),
            |terrain| {
                terrain
                    .index(usize::from(position.y), usize::from(position.x))
                    .is_some()
            },
        );
        if distance != 1 || !is_navigable {
            return Err(Error::Invalid);
        }
        a.position = position;
        Ok(())
    }
    pub fn harvest(&mut self, agent: &str, resource: Resource, amount: u32) -> Result<(), Error> {
        if !(1..=10).contains(&amount) {
            return Err(Error::Invalid);
        }
        if self.physical.terrain.is_some() {
            return Err(Error::Forbidden);
        }
        let a = self.physical.agents.get_mut(agent).ok_or(Error::Unknown)?;
        let p = self
            .physical
            .parcels
            .get_mut(&a.position)
            .ok_or(Error::State)?;
        if !matches!(
            (p.kind.as_str(), resource),
            ("forest", Resource::Timber) | ("quarry", Resource::Stone)
        ) {
            return Err(Error::Forbidden);
        }
        if p.remaining.amount(resource) < amount {
            return Err(Error::Insufficient);
        }
        let new = a
            .inventory
            .amount(resource)
            .checked_add(amount)
            .ok_or(Error::Invalid)?;
        *p.remaining.amount_mut(resource) -= amount;
        *a.inventory.amount_mut(resource) = new;
        Ok(())
    }
    pub fn give_material(
        &mut self,
        from: &str,
        to: &str,
        resource: Resource,
        amount: u32,
    ) -> Result<(), Error> {
        if amount == 0 || from == to {
            return Err(Error::Invalid);
        }
        let a = self.physical.agents.get(from).ok_or(Error::Unknown)?;
        let b = self.physical.agents.get(to).ok_or(Error::Unknown)?;
        if a.position != b.position {
            return Err(Error::Forbidden);
        }
        if a.inventory.amount(resource) < amount {
            return Err(Error::Insufficient);
        }
        let new = b
            .inventory
            .amount(resource)
            .checked_add(amount)
            .ok_or(Error::Invalid)?;
        *self
            .physical
            .agents
            .get_mut(from)
            .ok_or(Error::Unknown)?
            .inventory
            .amount_mut(resource) -= amount;
        *self
            .physical
            .agents
            .get_mut(to)
            .ok_or(Error::Unknown)?
            .inventory
            .amount_mut(resource) = new;
        Ok(())
    }
    pub fn buy_land(&mut self, agent: &str) -> Result<(), Error> {
        let position = self
            .physical
            .agents
            .get(agent)
            .ok_or(Error::Unknown)?
            .position;
        let terrain_land = self.physical.terrain.as_ref().is_some_and(|terrain| {
            terrain.is_land(usize::from(position.y), usize::from(position.x)) == Some(true)
        });
        let existing = self.physical.parcels.get(&position);
        if let Some(parcel) = existing {
            if parcel.kind != "land" {
                return Err(Error::Forbidden);
            }
            if parcel.owner.is_some() {
                return Err(Error::Duplicate);
            }
        } else if !terrain_land {
            return Err(Error::State);
        }
        let wallet = self.wallets.get(agent).copied().ok_or(Error::Unknown)?;
        if wallet < LAND_PRICE {
            return Err(Error::Insufficient);
        }
        let treasury = self
            .treasury
            .checked_add(LAND_PRICE)
            .ok_or(Error::Invalid)?;
        self.wallets.insert(agent.into(), wallet - LAND_PRICE);
        self.treasury = treasury;
        let parcel = self
            .physical
            .parcels
            .entry(position)
            .or_insert_with(|| ParcelView {
                position,
                kind: "land".into(),
                owner: None,
                remaining: Inventory::default(),
                building: None,
            });
        parcel.owner = Some(agent.into());
        self.journal.push(Entry {
            debit: Account::Citizen(agent.into()),
            credit: Account::Treasury,
            amount: LAND_PRICE,
        });
        Ok(())
    }
    pub fn build(&mut self, agent: &str) -> Result<(), Error> {
        let a = self.physical.agents.get_mut(agent).ok_or(Error::Unknown)?;
        let p = self
            .physical
            .parcels
            .get_mut(&a.position)
            .ok_or(Error::State)?;
        if p.owner.as_deref() != Some(agent) {
            return Err(Error::Forbidden);
        }
        if p.building.is_some() {
            return Err(Error::Duplicate);
        }
        if let Some(terrain) = &self.physical.terrain {
            let buildable = mk_core::grid::ordinary_footing(
                f64::from(terrain.cell_size_m),
                usize::from(a.position.y),
                usize::from(a.position.x),
                |row, col| {
                    if terrain.is_land(row, col) == Some(true) {
                        terrain.elevation_at(row, col).map(f64::from)
                    } else {
                        None
                    }
                },
            );
            if !buildable {
                return Err(Error::Forbidden);
            }
        }
        if a.inventory.timber < TIMBER_COST || a.inventory.stone < STONE_COST {
            return Err(Error::Insufficient);
        }
        a.inventory.timber -= TIMBER_COST;
        a.inventory.stone -= STONE_COST;
        p.building = Some("workshop".into());
        Ok(())
    }
    pub fn materials_conserved(&self) -> bool {
        let (mut timber, mut stone) = (0u64, 0u64);
        for p in self.physical.parcels.values() {
            timber += u64::from(p.remaining.timber);
            stone += u64::from(p.remaining.stone);
            if p.building.is_some() {
                timber += u64::from(TIMBER_COST);
                stone += u64::from(STONE_COST);
            }
        }
        for a in self.physical.agents.values() {
            timber += u64::from(a.inventory.timber);
            stone += u64::from(a.inventory.stone);
        }
        for o in self
            .physical
            .offers
            .values()
            .filter(|o| o.status == OfferStatus::Open)
        {
            match o.resource {
                Resource::Timber => timber += u64::from(o.amount),
                Resource::Stone => stone += u64::from(o.amount),
            }
        }
        timber == u64::from(self.physical.initial_materials.timber)
            && stone == u64::from(self.physical.initial_materials.stone)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfferStatus {
    Open,
    Sold,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferView {
    pub id: String,
    pub seller: String,
    pub resource: Resource,
    pub amount: u32,
    pub price: u64,
    pub status: OfferStatus,
    pub buyer: Option<String>,
}

impl World {
    pub fn open_offers(&self) -> Vec<OfferView> {
        self.physical
            .offers
            .values()
            .filter(|o| o.status == OfferStatus::Open)
            .cloned()
            .collect()
    }

    pub fn list_material(
        &mut self,
        seller: &str,
        id: &str,
        resource: Resource,
        amount: u32,
        price: u64,
    ) -> Result<(), Error> {
        if !crate::valid(id) || amount == 0 || price == 0 {
            return Err(Error::Invalid);
        }
        if self.physical.offers.contains_key(id) {
            return Err(Error::Duplicate);
        }
        let a = self.physical.agents.get_mut(seller).ok_or(Error::Unknown)?;
        if a.inventory.amount(resource) < amount {
            return Err(Error::Insufficient);
        }
        *a.inventory.amount_mut(resource) -= amount;
        self.physical.offers.insert(
            id.into(),
            OfferView {
                id: id.into(),
                seller: seller.into(),
                resource,
                amount,
                price,
                status: OfferStatus::Open,
                buyer: None,
            },
        );
        Ok(())
    }

    pub fn cancel_offer(&mut self, seller: &str, id: &str) -> Result<(), Error> {
        let o = self.physical.offers.get_mut(id).ok_or(Error::Unknown)?;
        if o.seller != seller {
            return Err(Error::Forbidden);
        }
        if o.status != OfferStatus::Open {
            return Err(Error::State);
        }
        let a = self.physical.agents.get_mut(seller).ok_or(Error::Unknown)?;
        let amount = a
            .inventory
            .amount(o.resource)
            .checked_add(o.amount)
            .ok_or(Error::Invalid)?;
        *a.inventory.amount_mut(o.resource) = amount;
        o.status = OfferStatus::Cancelled;
        Ok(())
    }

    pub fn buy_offer(&mut self, buyer: &str, id: &str) -> Result<(), Error> {
        let o = self.physical.offers.get(id).ok_or(Error::Unknown)?.clone();
        if o.status != OfferStatus::Open {
            return Err(Error::State);
        }
        if o.seller == buyer {
            return Err(Error::Forbidden);
        }
        let a = self.physical.agents.get(&o.seller).ok_or(Error::Unknown)?;
        let b = self.physical.agents.get(buyer).ok_or(Error::Unknown)?;
        if a.position != b.position {
            return Err(Error::Forbidden);
        }
        let amount = b
            .inventory
            .amount(o.resource)
            .checked_add(o.amount)
            .ok_or(Error::Invalid)?;
        // All material and ownership checks precede the financial mutation.
        self.transfer(buyer, &o.seller, o.price)?;
        *self
            .physical
            .agents
            .get_mut(buyer)
            .ok_or(Error::Unknown)?
            .inventory
            .amount_mut(o.resource) = amount;
        let offer = self.physical.offers.get_mut(id).ok_or(Error::Unknown)?;
        offer.status = OfferStatus::Sold;
        offer.buyer = Some(buyer.into());
        Ok(())
    }

    pub(crate) fn owned_parcels(&self) -> Vec<ParcelView> {
        self.physical
            .parcels
            .values()
            .filter(|parcel| parcel.owner.is_some())
            .cloned()
            .collect()
    }

    pub(crate) fn synthetic_inventory_total(&self) -> u64 {
        let agent_totals: u64 = self
            .physical
            .agents
            .values()
            .map(|agent| u64::from(agent.inventory.timber) + u64::from(agent.inventory.stone))
            .sum();
        let open_offer_totals: u64 = self
            .physical
            .offers
            .values()
            .filter(|offer| offer.status == OfferStatus::Open)
            .map(|offer| u64::from(offer.amount))
            .sum();
        agent_totals + open_offer_totals
    }
}
