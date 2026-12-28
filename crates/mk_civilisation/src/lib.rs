//! Authoritative in-memory domain for agent citizenship and economic actions.
//! Callers must authenticate actor identities before invoking mutations.
use mk_island_api::Terrain;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Duplicate,
    Unknown,
    Insufficient,
    Forbidden,
    State,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Account {
    Treasury,
    Citizen(String),
    Escrow(String),
    Business(String),
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub debit: Account,
    pub credit: Account,
    pub amount: u64,
}

#[derive(Serialize, Deserialize)]
struct Job {
    employer: String,
    worker: Option<String>,
    reward: u64,
    settled: bool,
}

#[derive(Serialize, Deserialize)]
pub struct World {
    initial_supply: u64,
    treasury: u64,
    starter: u64,
    owners: BTreeSet<String>,
    wallets: BTreeMap<String, u64>,
    jobs: BTreeMap<String, Job>,
    businesses: BTreeMap<String, business::Business>,
    governance: governance::Governance,
    #[serde(skip)]
    journal: Vec<Entry>,
    physical: Physical,
}

fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

struct TerrainGenesis {
    terrain: Arc<Terrain>,
    spawn: Position,
}

impl TerrainGenesis {
    fn validate(
        terrain: Arc<Terrain>,
        origin_row: usize,
        origin_col: usize,
    ) -> Result<Self, Error> {
        let terrain_ref = terrain.as_ref();
        let cells = terrain_ref
            .rows
            .checked_mul(terrain_ref.cols)
            .ok_or(Error::Invalid)?;
        if terrain_ref.rows == 0
            || terrain_ref.cols == 0
            || terrain_ref.rows > usize::from(u16::MAX) + 1
            || terrain_ref.cols > usize::from(u16::MAX) + 1
            || cells != terrain_ref.elevation_m.len()
            || cells != terrain_ref.land.len()
            || !terrain_ref.cell_size_m.is_finite()
            || terrain_ref.cell_size_m <= 0.0
            || terrain_ref
                .elevation_m
                .iter()
                .any(|height| !height.is_finite())
            || terrain_ref
                .elevation_m
                .iter()
                .zip(&terrain_ref.land)
                .any(|(height, is_land)| (*height > 0.0) != *is_land)
        {
            return Err(Error::Invalid);
        }
        for row in origin_row..origin_row.checked_add(5).ok_or(Error::Invalid)? {
            for col in origin_col..origin_col.checked_add(5).ok_or(Error::Invalid)? {
                match terrain_ref.is_land(row, col) {
                    Some(true) => {}
                    Some(false) => return Err(Error::Forbidden),
                    None => return Err(Error::Invalid),
                }
            }
        }
        let spawn_col = origin_col.checked_add(2).ok_or(Error::Invalid)?;
        let spawn_row = origin_row.checked_add(2).ok_or(Error::Invalid)?;
        let spawn = Position {
            x: u16::try_from(spawn_col).map_err(|_| Error::Invalid)?,
            y: u16::try_from(spawn_row).map_err(|_| Error::Invalid)?,
        };
        Ok(Self { terrain, spawn })
    }
}

impl World {
    pub fn new(treasury: u64, starter: u64) -> Self {
        Self::with_physical(treasury, starter, Physical::new())
    }

    pub fn new_on_terrain(
        treasury: u64,
        starter: u64,
        terrain: Arc<Terrain>,
        origin_row: usize,
        origin_col: usize,
    ) -> Result<Self, Error> {
        let genesis = TerrainGenesis::validate(terrain, origin_row, origin_col)?;
        Ok(Self::from_terrain_genesis(treasury, starter, &genesis))
    }

    fn from_terrain_genesis(treasury: u64, starter: u64, genesis: &TerrainGenesis) -> Self {
        Self::with_physical(
            treasury,
            starter,
            Physical::with_terrain(genesis.terrain.clone(), genesis.spawn),
        )
    }

    fn with_physical(treasury: u64, starter: u64, physical: Physical) -> Self {
        Self {
            initial_supply: treasury,
            treasury,
            starter,
            owners: BTreeSet::new(),
            wallets: BTreeMap::new(),
            jobs: BTreeMap::new(),
            businesses: BTreeMap::new(),
            governance: governance::Governance::default(),
            journal: Vec::new(),
            physical,
        }
    }

    pub fn has_authoritative_terrain(&self) -> bool {
        self.physical.has_terrain()
    }

    pub(crate) fn attach_terrain(&mut self, terrain: Arc<Terrain>, spawn: Position) {
        self.physical.attach_terrain(terrain, spawn);
    }

    pub(crate) fn matches_genesis(&self, treasury: u64, starter: u64) -> bool {
        self.initial_supply == treasury && self.starter == starter
    }

    pub fn admit(&mut self, owner: &str, agent: &str) -> Result<(), Error> {
        if !valid(owner) || !valid(agent) {
            return Err(Error::Invalid);
        }
        if self.owners.contains(owner) || self.wallets.contains_key(agent) {
            return Err(Error::Duplicate);
        }
        if self.treasury < self.starter {
            return Err(Error::Insufficient);
        }
        self.treasury -= self.starter;
        self.owners.insert(owner.into());
        self.wallets.insert(agent.into(), self.starter);
        self.physical.admit(agent);
        self.journal.push(Entry {
            debit: Account::Treasury,
            credit: Account::Citizen(agent.into()),
            amount: self.starter,
        });
        Ok(())
    }

    pub fn balance(&self, agent: &str) -> Option<u64> {
        self.wallets.get(agent).copied()
    }
    pub fn treasury(&self) -> u64 {
        self.treasury
    }
    pub fn journal(&self) -> &[Entry] {
        &self.journal
    }

    pub fn transfer(&mut self, from: &str, to: &str, amount: u64) -> Result<(), Error> {
        if amount == 0 || from == to {
            return Err(Error::Invalid);
        }
        let source = self.balance(from).ok_or(Error::Unknown)?;
        let target = self.balance(to).ok_or(Error::Unknown)?;
        let tax = (u128::from(amount) * u128::from(self.governance.transfer_tax_basis_points)
            / 10_000) as u64;
        let remaining = source
            .checked_sub(amount)
            .and_then(|balance| balance.checked_sub(tax))
            .ok_or(Error::Insufficient)?;
        let target = target.checked_add(amount).ok_or(Error::Invalid)?;
        let treasury = self.treasury.checked_add(tax).ok_or(Error::Invalid)?;
        self.wallets.insert(from.into(), remaining);
        self.wallets.insert(to.into(), target);
        self.treasury = treasury;
        self.journal.push(Entry {
            debit: Account::Citizen(from.into()),
            credit: Account::Citizen(to.into()),
            amount,
        });
        if tax != 0 {
            self.journal.push(Entry {
                debit: Account::Citizen(from.into()),
                credit: Account::Treasury,
                amount: tax,
            });
        }
        Ok(())
    }

    pub fn post_job(&mut self, employer: &str, job: &str, reward: u64) -> Result<(), Error> {
        if !valid(job) || reward == 0 {
            return Err(Error::Invalid);
        }
        if self.jobs.contains_key(job) {
            return Err(Error::Duplicate);
        }
        let balance = self.balance(employer).ok_or(Error::Unknown)?;
        if balance < reward {
            return Err(Error::Insufficient);
        }
        self.wallets.insert(employer.into(), balance - reward);
        self.jobs.insert(
            job.into(),
            Job {
                employer: employer.into(),
                worker: None,
                reward,
                settled: false,
            },
        );
        self.journal.push(Entry {
            debit: Account::Citizen(employer.into()),
            credit: Account::Escrow(job.into()),
            amount: reward,
        });
        Ok(())
    }

    pub fn claim_job(&mut self, worker: &str, job: &str) -> Result<(), Error> {
        if !self.wallets.contains_key(worker) {
            return Err(Error::Unknown);
        }
        let job = self.jobs.get_mut(job).ok_or(Error::Unknown)?;
        if job.employer == worker {
            return Err(Error::Forbidden);
        }
        if job.settled || job.worker.is_some() {
            return Err(Error::State);
        }
        job.worker = Some(worker.into());
        Ok(())
    }

    pub fn settle_job(&mut self, employer: &str, id: &str) -> Result<(), Error> {
        let job = self.jobs.get(id).ok_or(Error::Unknown)?;
        if job.employer != employer {
            return Err(Error::Forbidden);
        }
        if job.settled {
            return Err(Error::State);
        }
        let worker = job.worker.clone().ok_or(Error::State)?;
        let reward = job.reward;
        let balance = self.balance(&worker).ok_or(Error::Unknown)?;
        let balance = balance.checked_add(reward).ok_or(Error::Invalid)?;
        let job = self.jobs.get_mut(id).ok_or(Error::Unknown)?;
        job.settled = true;
        self.wallets.insert(worker.clone(), balance);
        self.journal.push(Entry {
            debit: Account::Escrow(id.into()),
            credit: Account::Citizen(worker),
            amount: reward,
        });
        Ok(())
    }

    pub fn conserved(&self) -> bool {
        let wallets: u128 = self.wallets.values().map(|&x| u128::from(x)).sum();
        let escrow: u128 = self
            .jobs
            .values()
            .filter(|j| !j.settled)
            .map(|j| u128::from(j.reward))
            .sum();
        let businesses: u128 = self
            .businesses
            .values()
            .map(|b| u128::from(b.balance))
            .sum();
        u128::from(self.treasury) + wallets + escrow + businesses == u128::from(self.initial_supply)
    }
}

mod governance;
pub use governance::{GovernanceView, TaxProposalView};

mod business;
pub use business::BusinessView;

mod store;
pub use store::{
    export_reconciliation_payload, AgentAction, AgentView, Command, GatewayImportCitizenBalance,
    GatewayImportJobContract, GatewayImportParcelClaim, GatewayReconciliationImport,
    GatewayReconciliationSnapshot, LiveEmbodiment, LiveIsland, PersistedEmbodimentBinding,
    ReconciledCitizenBalance, ReconciledJobContract, ReconciledParcelClaim, ReconciliationMarker,
    RollbackPlan, Store, StoreError, MK_TO_CENTS,
};

#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
pub struct JobView {
    pub id: String,
    pub employer: String,
    pub worker: Option<String>,
    pub reward: u64,
    pub settled: bool,
}

impl World {
    pub fn job(&self, id: &str) -> Option<JobView> {
        let job = self.jobs.get(id)?;
        Some(JobView {
            id: id.into(),
            employer: job.employer.clone(),
            worker: job.worker.clone(),
            reward: job.reward,
            settled: job.settled,
        })
    }

    pub fn open_jobs(&self) -> Vec<JobView> {
        self.jobs
            .iter()
            .filter(|(_, job)| !job.settled && job.worker.is_none())
            .filter_map(|(id, _)| self.job(id))
            .collect()
    }

    /// Citizen identifiers only; wallet balances are not included.
    pub fn citizens(&self) -> Vec<String> {
        self.wallets.keys().cloned().collect()
    }

    pub(crate) fn unsettled_jobs(&self) -> Vec<JobView> {
        self.jobs
            .iter()
            .filter(|(_, job)| !job.settled)
            .filter_map(|(id, _)| self.job(id))
            .collect()
    }
}

mod physical;
use physical::Physical;
pub use physical::{
    Inventory, OfferStatus, OfferView, ParcelView, PhysicalView, Position, PublicCell, Resource,
};

mod terrain_bridge;
pub use terrain_bridge::{LocatedParcel, TerrainOverlay};

#[cfg(test)]
mod escrow_atomicity_tests {
    use super::*;

    #[test]
    fn rejected_escrow_actions_preserve_world_and_journal() {
        let mut world = World::new(1000, 100);
        world.admit("owner_a", "a").unwrap();
        world.admit("owner_b", "b").unwrap();
        world.post_job("a", "job", 40).unwrap();
        let before = serde_json::to_vec(&world).unwrap();
        let journal = serde_json::to_vec(world.journal()).unwrap();
        assert_eq!(world.settle_job("a", "job"), Err(Error::State));
        assert_eq!(world.claim_job("a", "job"), Err(Error::Forbidden));
        assert_eq!(world.post_job("a", "job", 40), Err(Error::Duplicate));
        assert_eq!(serde_json::to_vec(&world).unwrap(), before);
        assert_eq!(serde_json::to_vec(world.journal()).unwrap(), journal);
        world.claim_job("b", "job").unwrap();
        let before = serde_json::to_vec(&world).unwrap();
        let journal = serde_json::to_vec(world.journal()).unwrap();
        assert_eq!(world.settle_job("b", "job"), Err(Error::Forbidden));
        assert_eq!(serde_json::to_vec(&world).unwrap(), before);
        assert_eq!(serde_json::to_vec(world.journal()).unwrap(), journal);
        world.settle_job("a", "job").unwrap();
        assert_eq!(world.balance("a"), Some(60));
        assert_eq!(world.balance("b"), Some(140));
        assert!(world.conserved());
        let before = serde_json::to_vec(&world).unwrap();
        let journal = serde_json::to_vec(world.journal()).unwrap();
        assert_eq!(world.settle_job("a", "job"), Err(Error::State));
        assert_eq!(serde_json::to_vec(&world).unwrap(), before);
        assert_eq!(serde_json::to_vec(world.journal()).unwrap(), journal);
    }
}
