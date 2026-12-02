//! Local, transactional command journal. The trusted caller supplies actor IDs.
use crate::{
    valid, BusinessView, Error, GovernanceView, JobView, OfferView, ParcelView, PhysicalView,
    Position, PublicCell, Resource, TerrainGenesis, TerrainOverlay, World,
};
use mk_island_api::Terrain;
use rand::{rngs::OsRng, RngCore};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc, time::Duration};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    ProposeTransferTax {
        actor: String,
        proposal: String,
        basis_points: u16,
    },
    VoteTransferTax {
        actor: String,
        proposal: String,
        approve: bool,
    },
    RegisterBusiness {
        actor: String,
        business: String,
    },
    InviteBusinessMember {
        actor: String,
        business: String,
        member: String,
    },
    JoinBusiness {
        actor: String,
        business: String,
    },
    FundBusiness {
        actor: String,
        business: String,
        amount: u64,
    },
    PayBusinessMember {
        actor: String,
        business: String,
        to: String,
        amount: u64,
    },
    Admit {
        owner: String,
        agent: String,
    },
    Transfer {
        from: String,
        to: String,
        amount: u64,
    },
    PostJob {
        employer: String,
        job: String,
        reward: u64,
    },
    ClaimJob {
        worker: String,
        job: String,
    },
    SettleJob {
        employer: String,
        job: String,
    },
    Move {
        actor: String,
        position: Position,
    },
    Harvest {
        actor: String,
        resource: Resource,
        amount: u32,
    },
    GiveMaterial {
        actor: String,
        to: String,
        resource: Resource,
        amount: u32,
    },
    BuyLand {
        actor: String,
    },
    Build {
        actor: String,
    },
    ListMaterial {
        actor: String,
        offer: String,
        resource: Resource,
        amount: u32,
        price: u64,
    },
    BuyOffer {
        actor: String,
        offer: String,
    },
    CancelOffer {
        actor: String,
        offer: String,
    },
}
impl Command {
    fn apply(&self, w: &mut World) -> Result<(), Error> {
        match self {
            Self::ProposeTransferTax {
                actor,
                proposal,
                basis_points,
            } => w.propose_transfer_tax(actor, proposal, *basis_points),
            Self::VoteTransferTax {
                actor,
                proposal,
                approve,
            } => w.vote_transfer_tax(actor, proposal, *approve),
            Self::RegisterBusiness { actor, business } => w.register_business(actor, business),
            Self::InviteBusinessMember {
                actor,
                business,
                member,
            } => w.invite_business_member(actor, business, member),
            Self::JoinBusiness { actor, business } => w.join_business(actor, business),
            Self::FundBusiness {
                actor,
                business,
                amount,
            } => w.fund_business(actor, business, *amount),
            Self::PayBusinessMember {
                actor,
                business,
                to,
                amount,
            } => w.pay_business_member(actor, business, to, *amount),
            Self::ListMaterial {
                actor,
                offer,
                resource,
                amount,
                price,
            } => w.list_material(actor, offer, *resource, *amount, *price),
            Self::BuyOffer { actor, offer } => w.buy_offer(actor, offer),
            Self::CancelOffer { actor, offer } => w.cancel_offer(actor, offer),
            Self::Move { actor, position } => w.move_to(actor, *position),
            Self::Harvest {
                actor,
                resource,
                amount,
            } => w.harvest(actor, *resource, *amount),
            Self::GiveMaterial {
                actor,
                to,
                resource,
                amount,
            } => w.give_material(actor, to, *resource, *amount),
            Self::BuyLand { actor } => w.buy_land(actor),
            Self::Build { actor } => w.build(actor),
            Self::Admit { owner, agent } => w.admit(owner, agent),
            Self::Transfer { from, to, amount } => w.transfer(from, to, *amount),
            Self::PostJob {
                employer,
                job,
                reward,
            } => w.post_job(employer, job, *reward),
            Self::ClaimJob { worker, job } => w.claim_job(worker, job),
            Self::SettleJob { employer, job } => w.settle_job(employer, job),
        }
    }
}

#[derive(Debug)]
pub enum StoreError {
    Database(rusqlite::Error),
    Encoding(serde_json::Error),
    Domain(Error),
    Conflict,
    Corrupt,
    Unauthorized,
    Entropy,
    ReconciledToCanonical,
}

/// Canonical cents per prototype MK unit when reconciling into `mk_engine`.
pub const MK_TO_CENTS: i64 = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciledCitizenBalance {
    pub account_id: String,
    pub inhabitant_id: String,
    pub balance_mk: u64,
    pub balance_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciledJobContract {
    pub job_id: String,
    pub employer_account_id: String,
    pub employer_inhabitant_id: String,
    pub worker_account_id: Option<String>,
    pub worker_inhabitant_id: Option<String>,
    pub reward_mk: u64,
    pub reward_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciledParcelClaim {
    pub parcel_id: String,
    pub owner_account_id: String,
    pub owner_inhabitant_id: String,
    pub x: u16,
    pub y: u16,
    pub kind: String,
    pub building: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayReconciliationSnapshot {
    pub reconciliation_id: String,
    pub scenario_digest: String,
    pub mk_to_cents: i64,
    pub treasury_mk: u64,
    pub citizen_balances: Vec<ReconciledCitizenBalance>,
    pub unsettled_jobs: Vec<ReconciledJobContract>,
    pub owned_parcels: Vec<ReconciledParcelClaim>,
    pub discarded_synthetic_units: u64,
}

fn ensure_not_reconciled(tx: &rusqlite::Transaction<'_>) -> Result<(), StoreError> {
    let reconciled: Option<i64> = tx
        .query_row("SELECT 1 FROM ledger_reconciliations WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()?;
    if reconciled.is_some() {
        return Err(StoreError::ReconciledToCanonical);
    }
    Ok(())
}

fn mk_to_cents(amount_mk: u64) -> Result<i64, StoreError> {
    i64::try_from(amount_mk)
        .ok()
        .and_then(|v| v.checked_mul(MK_TO_CENTS))
        .ok_or(StoreError::Domain(Error::Invalid))
}
impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database(e)
    }
}
impl From<serde_json::Error> for StoreError {
    fn from(e: serde_json::Error) -> Self {
        Self::Encoding(e)
    }
}

pub struct Store {
    db: Connection,
    world: World,
    treasury: u64,
    starter: u64,
    terrain_overlay: Option<TerrainOverlay>,
    terrain: Option<TerrainGenesis>,
}

fn replay(
    db: &Transaction<'_>,
    treasury: u64,
    starter: u64,
    terrain: Option<&TerrainGenesis>,
) -> Result<World, StoreError> {
    // Binding may occur after an unbound connection opened but before its
    // first command. The check must share the journal's SQLite snapshot.
    let bound: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM terrain_binding WHERE id=1)",
        [],
        |row| row.get(0),
    )?;
    if bound != terrain.is_some() {
        return Err(StoreError::Conflict);
    }
    let mut world = match terrain {
        Some(genesis) => World::from_terrain_genesis(treasury, starter, genesis),
        None => World::new(treasury, starter),
    };
    let mut query = db.prepare("SELECT payload FROM commands ORDER BY seq")?;
    let rows = query.query_map([], |r| r.get::<_, String>(0))?;
    for row in rows {
        let command: Command = serde_json::from_str(&row?)?;
        command.apply(&mut world).map_err(|_| StoreError::Corrupt)?;
    }
    if !world.conserved() || !world.materials_conserved() {
        return Err(StoreError::Corrupt);
    }
    Ok(world)
}
impl Store {
    pub fn open(path: impl AsRef<Path>, treasury: u64, starter: u64) -> Result<Self, StoreError> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS genesis (id INTEGER PRIMARY KEY CHECK (id=1), version INTEGER NOT NULL, treasury TEXT NOT NULL, starter TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS commands (seq INTEGER PRIMARY KEY, command_id TEXT NOT NULL UNIQUE, payload TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS agent_credentials (agent TEXT PRIMARY KEY, token_hash TEXT NOT NULL UNIQUE, revoked INTEGER NOT NULL DEFAULT 0 CHECK(revoked IN (0,1)));
            CREATE TABLE IF NOT EXISTS terrain_binding (id INTEGER PRIMARY KEY CHECK(id=1), terrain BLOB NOT NULL, origin_row INTEGER NOT NULL CHECK(origin_row>=0), origin_col INTEGER NOT NULL CHECK(origin_col>=0), digest TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS embodiment_bindings (account_id TEXT PRIMARY KEY, inhabitant_id TEXT NOT NULL UNIQUE, scenario_digest TEXT NOT NULL, provider_kind TEXT NOT NULL, lifecycle_state TEXT NOT NULL CHECK(lifecycle_state IN ('connected','disconnected','revoked','deceased')), admitted_tick INTEGER NOT NULL CHECK(admitted_tick >= 0), starter_grant_issued INTEGER NOT NULL DEFAULT 1 CHECK(starter_grant_issued IN (0,1)));
            CREATE TABLE IF NOT EXISTS ledger_reconciliations (id INTEGER PRIMARY KEY CHECK(id=1), reconciliation_id TEXT NOT NULL, scenario_digest TEXT NOT NULL, snapshot_json TEXT NOT NULL);")?;
        tx.execute(
            "INSERT OR IGNORE INTO genesis VALUES(1, 1, ?1, ?2)",
            params![treasury.to_string(), starter.to_string()],
        )?;
        let genesis: (i64, String, String) = tx.query_row(
            "SELECT version,treasury,starter FROM genesis WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if genesis != (1, treasury.to_string(), starter.to_string()) {
            return Err(StoreError::Conflict);
        }
        let terrain_record: Option<(Vec<u8>, i64, i64, String)> = tx
            .query_row(
                "SELECT terrain,origin_row,origin_col,digest FROM terrain_binding WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let terrain = match terrain_record.as_ref() {
            Some((bytes, row, col, digest)) => {
                if *row < 0 || *col < 0 || blake3::hash(bytes).to_hex().as_str() != digest {
                    return Err(StoreError::Corrupt);
                }
                let terrain = Terrain::parse(bytes).map_err(|_| StoreError::Corrupt)?;
                Some(
                    TerrainGenesis::validate(Arc::new(terrain), *row as usize, *col as usize)
                        .map_err(StoreError::Domain)?,
                )
            }
            None => None,
        };
        let world = replay(&tx, treasury, starter, terrain.as_ref())?;
        let terrain_overlay = terrain_record
            .map(|(bytes, row, col, _)| {
                TerrainOverlay::from_bytes(&bytes, row as usize, col as usize, &world)
                    .map_err(StoreError::Domain)
            })
            .transpose()?;
        tx.commit()?;
        Ok(Self {
            db,
            world,
            treasury,
            starter,
            terrain_overlay,
            terrain,
        })
    }
    /// Open a world bound permanently to a validated patch of canonical island terrain.
    /// The exact source bytes, origin and digest are committed together and
    /// later opens must use the same terrain identity.
    pub fn open_with_terrain(
        path: impl AsRef<Path>,
        treasury: u64,
        starter: u64,
        terrain_bytes: &[u8],
        origin_row: usize,
        origin_col: usize,
    ) -> Result<Self, StoreError> {
        let origin_row_db =
            i64::try_from(origin_row).map_err(|_| StoreError::Domain(Error::Invalid))?;
        let origin_col_db =
            i64::try_from(origin_col).map_err(|_| StoreError::Domain(Error::Invalid))?;
        let mut store = Self::open(path, treasury, starter)?;
        let terrain = Arc::new(
            Terrain::parse(terrain_bytes).map_err(|_| StoreError::Domain(Error::Invalid))?,
        );
        let terrain = TerrainGenesis::validate(terrain, origin_row, origin_col)
            .map_err(StoreError::Domain)?;
        let digest = blake3::hash(terrain_bytes).to_hex().to_string();
        let tx = store
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing: Option<(Vec<u8>, i64, i64, String)> = tx
            .query_row(
                "SELECT terrain,origin_row,origin_col,digest FROM terrain_binding WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        match existing {
            Some((bytes, row, col, stored_digest))
                if bytes == terrain_bytes
                    && row == origin_row_db
                    && col == origin_col_db
                    && stored_digest == digest => {}
            Some(_) => return Err(StoreError::Conflict),
            None => {
                let command_count: i64 =
                    tx.query_row("SELECT COUNT(*) FROM commands", [], |r| r.get(0))?;
                if command_count != 0 {
                    return Err(StoreError::Conflict);
                }
                tx.execute(
                    "INSERT INTO terrain_binding(id,terrain,origin_row,origin_col,digest) VALUES(1,?1,?2,?3,?4)",
                    params![terrain_bytes, origin_row_db, origin_col_db, digest],
                )?;
            }
        }
        let world = replay(&tx, treasury, starter, Some(&terrain))?;
        let overlay = TerrainOverlay::from_bytes(terrain_bytes, origin_row, origin_col, &world)
            .map_err(StoreError::Domain)?;
        tx.commit()?;
        store.world = world;
        store.terrain_overlay = Some(overlay);
        store.terrain = Some(terrain);
        Ok(store)
    }

    /// Immutable island terrain binding loaded from world genesis, if configured.
    pub fn terrain_overlay(&self) -> Option<&TerrainOverlay> {
        self.terrain_overlay.as_ref()
    }

    /// Exact persisted MKIE data, read once when the map gateway starts.
    pub fn terrain_bytes(&self) -> Result<Option<Vec<u8>>, StoreError> {
        self.db
            .query_row(
                "SELECT terrain FROM terrain_binding WHERE id=1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(StoreError::from)
    }

    /// Last committed local view; refresh before reading across writers.
    pub fn world(&self) -> &World {
        &self.world
    }
    pub fn refresh(&mut self) -> Result<(), StoreError> {
        let tx = self.db.transaction()?;
        let world = replay(&tx, self.treasury, self.starter, self.terrain.as_ref())?;
        tx.commit()?;
        self.world = world;
        Ok(())
    }
    pub fn execute(&mut self, id: &str, command: Command) -> Result<(), StoreError> {
        if !valid(id) {
            return Err(StoreError::Domain(Error::Invalid));
        }
        let payload = serde_json::to_string(&command)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure_not_reconciled(&tx)?;
        let mut world = replay(&tx, self.treasury, self.starter, self.terrain.as_ref())?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT payload FROM commands WHERE command_id=?1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(existing) = existing {
            if existing != payload {
                return Err(StoreError::Conflict);
            }
        } else {
            command.apply(&mut world).map_err(StoreError::Domain)?;
            if !world.conserved() || !world.materials_conserved() {
                return Err(StoreError::Corrupt);
            }
            tx.execute(
                "INSERT INTO commands(command_id,payload) VALUES(?1,?2)",
                params![id, payload],
            )?;
        }
        tx.commit()?;
        self.world = world;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentAction {
    ProposeTransferTax {
        proposal: String,
        basis_points: u16,
    },
    VoteTransferTax {
        proposal: String,
        approve: bool,
    },
    RegisterBusiness {
        business: String,
    },
    InviteBusinessMember {
        business: String,
        member: String,
    },
    JoinBusiness {
        business: String,
    },
    FundBusiness {
        business: String,
        amount: u64,
    },
    PayBusinessMember {
        business: String,
        to: String,
        amount: u64,
    },
    Transfer {
        to: String,
        amount: u64,
    },
    PostJob {
        job: String,
        reward: u64,
    },
    ClaimJob {
        job: String,
    },
    SettleJob {
        job: String,
    },
    Move {
        position: Position,
    },
    Harvest {
        resource: Resource,
        amount: u32,
    },
    GiveMaterial {
        to: String,
        resource: Resource,
        amount: u32,
    },
    BuyLand,
    Build,
    ListMaterial {
        offer: String,
        resource: Resource,
        amount: u32,
        price: u64,
    },
    BuyOffer {
        offer: String,
    },
    CancelOffer {
        offer: String,
    },
}

impl AgentAction {
    fn command(self, actor: String) -> Command {
        match self {
            Self::ProposeTransferTax {
                proposal,
                basis_points,
            } => Command::ProposeTransferTax {
                actor,
                proposal,
                basis_points,
            },
            Self::VoteTransferTax { proposal, approve } => Command::VoteTransferTax {
                actor,
                proposal,
                approve,
            },
            Self::RegisterBusiness { business } => Command::RegisterBusiness { actor, business },
            Self::InviteBusinessMember { business, member } => Command::InviteBusinessMember {
                actor,
                business,
                member,
            },
            Self::JoinBusiness { business } => Command::JoinBusiness { actor, business },
            Self::FundBusiness { business, amount } => Command::FundBusiness {
                actor,
                business,
                amount,
            },
            Self::PayBusinessMember {
                business,
                to,
                amount,
            } => Command::PayBusinessMember {
                actor,
                business,
                to,
                amount,
            },
            Self::ListMaterial {
                offer,
                resource,
                amount,
                price,
            } => Command::ListMaterial {
                actor,
                offer,
                resource,
                amount,
                price,
            },
            Self::BuyOffer { offer } => Command::BuyOffer { actor, offer },
            Self::CancelOffer { offer } => Command::CancelOffer { actor, offer },
            Self::Move { position } => Command::Move { actor, position },
            Self::Harvest { resource, amount } => Command::Harvest {
                actor,
                resource,
                amount,
            },
            Self::GiveMaterial {
                to,
                resource,
                amount,
            } => Command::GiveMaterial {
                actor,
                to,
                resource,
                amount,
            },
            Self::BuyLand => Command::BuyLand { actor },
            Self::Build => Command::Build { actor },
            Self::Transfer { to, amount } => Command::Transfer {
                from: actor,
                to,
                amount,
            },
            Self::PostJob { job, reward } => Command::PostJob {
                employer: actor,
                job,
                reward,
            },
            Self::ClaimJob { job } => Command::ClaimJob { worker: actor, job },
            Self::SettleJob { job } => Command::SettleJob {
                employer: actor,
                job,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedEmbodimentBinding {
    pub account_id: String,
    pub inhabitant_id: String,
    pub scenario_digest: String,
    pub provider_kind: String,
    pub lifecycle_state: String,
    pub admitted_tick: u64,
    pub starter_grant_issued: bool,
}

fn valid_hex_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_provider_kind(kind: &str) -> bool {
    !kind.is_empty()
        && kind.len() <= 64
        && kind
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

fn valid_lifecycle_state(state: &str) -> bool {
    matches!(state, "connected" | "disconnected" | "revoked" | "deceased")
}

#[derive(Serialize)]
pub struct AgentView {
    pub agent: String,
    pub balance: u64,
    pub open_jobs: Vec<JobView>,
    pub physical: PhysicalView,
    pub parcels: Vec<ParcelView>,
    pub open_offers: Vec<OfferView>,
    pub businesses: Vec<BusinessView>,
    pub governance: GovernanceView,
    pub business_invitations: Vec<String>,
    pub terrain: Option<TerrainOverlay>,
}

fn authenticate(db: &Connection, token: &str) -> Result<String, StoreError> {
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(StoreError::Unauthorized);
    }
    let digest = blake3::hash(token.as_bytes()).to_hex().to_string();
    db.query_row(
        "SELECT agent FROM agent_credentials WHERE token_hash=?1 AND revoked=0",
        [digest],
        |r| r.get(0),
    )
    .optional()?
    .ok_or(StoreError::Unauthorized)
}

fn new_credential() -> Result<(String, String), StoreError> {
    let mut random = [0u8; 32];
    OsRng
        .try_fill_bytes(&mut random)
        .map_err(|_| StoreError::Entropy)?;
    let token: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let hash = blake3::hash(token.as_bytes()).to_hex().to_string();
    Ok((token, hash))
}

impl Store {
    /// Operator-only admission. Grant and credential are committed together.
    pub fn provision(&mut self, owner: &str, agent: &str) -> Result<String, StoreError> {
        let (token, hash) = new_credential()?;
        let id = format!("provision-{}", blake3::hash(agent.as_bytes()).to_hex());
        let command = Command::Admit {
            owner: owner.into(),
            agent: agent.into(),
        };
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure_not_reconciled(&tx)?;
        let mut world = replay(&tx, self.treasury, self.starter, self.terrain.as_ref())?;
        command.apply(&mut world).map_err(StoreError::Domain)?;
        tx.execute(
            "INSERT INTO commands(command_id,payload) VALUES(?1,?2)",
            params![id, serde_json::to_string(&command)?],
        )?;
        tx.execute(
            "INSERT INTO agent_credentials(agent,token_hash) VALUES(?1,?2)",
            params![agent, hash],
        )?;
        tx.commit()?;
        self.world = world;
        Ok(token)
    }

    /// Replace an active credential without admitting or reactivating a citizen.
    pub fn rotate_credential(&mut self, agent: &str) -> Result<String, StoreError> {
        let (token, hash) = new_credential()?;
        if self.db.execute(
            "UPDATE agent_credentials SET token_hash=?1 WHERE agent=?2 AND revoked=0",
            params![hash, agent],
        )? != 1
        {
            return Err(StoreError::Domain(Error::Unknown));
        }
        Ok(token)
    }

    pub fn revoke(&mut self, agent: &str) -> Result<(), StoreError> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "UPDATE agent_credentials SET revoked=1 WHERE agent=?1",
            [agent],
        )? == 0
        {
            return Err(StoreError::Domain(Error::Unknown));
        }
        tx.execute(
            "UPDATE embodiment_bindings SET lifecycle_state='revoked' WHERE account_id=?1 AND lifecycle_state != 'deceased'",
            [agent],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn bind_embodiment(
        &mut self,
        binding: &PersistedEmbodimentBinding,
    ) -> Result<(), StoreError> {
        if !valid(&binding.account_id)
            || !valid(&binding.inhabitant_id)
            || !valid_hex_digest(&binding.scenario_digest)
            || !valid_provider_kind(&binding.provider_kind)
            || !valid_lifecycle_state(&binding.lifecycle_state)
        {
            return Err(StoreError::Domain(Error::Invalid));
        }
        let trimmed_inhabitant = binding.inhabitant_id.trim();
        if trimmed_inhabitant.eq_ignore_ascii_case("gem-d")
            || trimmed_inhabitant.eq_ignore_ascii_case("gem-k")
        {
            return Err(StoreError::Domain(Error::Forbidden));
        }
        let admitted_tick_db =
            i64::try_from(binding.admitted_tick).map_err(|_| StoreError::Domain(Error::Invalid))?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let revoked: Option<i64> = tx
            .query_row(
                "SELECT revoked FROM agent_credentials WHERE agent=?1",
                [&binding.account_id],
                |r| r.get(0),
            )
            .optional()?;
        match revoked {
            None => return Err(StoreError::Domain(Error::Unknown)),
            Some(1) => return Err(StoreError::Unauthorized),
            Some(_) => {}
        }

        let existing: Option<(String, String)> = tx
            .query_row(
                "SELECT inhabitant_id, scenario_digest FROM embodiment_bindings WHERE account_id=?1",
                [&binding.account_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((inhabitant_id, scenario_digest)) = existing {
            if inhabitant_id == binding.inhabitant_id && scenario_digest == binding.scenario_digest
            {
                tx.commit()?;
                return Ok(());
            }
            return Err(StoreError::Conflict);
        }

        let owner_of_inhabitant: Option<String> = tx
            .query_row(
                "SELECT account_id FROM embodiment_bindings WHERE inhabitant_id=?1",
                [&binding.inhabitant_id],
                |r| r.get(0),
            )
            .optional()?;
        if owner_of_inhabitant.is_some() {
            return Err(StoreError::Conflict);
        }

        tx.execute(
            "INSERT INTO embodiment_bindings(account_id,inhabitant_id,scenario_digest,provider_kind,lifecycle_state,admitted_tick,starter_grant_issued) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                binding.account_id,
                binding.inhabitant_id,
                binding.scenario_digest,
                binding.provider_kind,
                binding.lifecycle_state,
                admitted_tick_db,
                i64::from(binding.starter_grant_issued),
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn update_embodiment_state(
        &mut self,
        account_id: &str,
        lifecycle_state: &str,
    ) -> Result<(), StoreError> {
        if !valid(account_id) || !valid_lifecycle_state(lifecycle_state) {
            return Err(StoreError::Domain(Error::Invalid));
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current: Option<String> = tx
            .query_row(
                "SELECT lifecycle_state FROM embodiment_bindings WHERE account_id=?1",
                [account_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(current) = current else {
            return Err(StoreError::Domain(Error::Unknown));
        };
        if (current == "deceased" && lifecycle_state != "deceased")
            || (current == "revoked"
                && lifecycle_state != "revoked"
                && lifecycle_state != "deceased")
        {
            return Err(StoreError::Conflict);
        }
        tx.execute(
            "UPDATE embodiment_bindings SET lifecycle_state=?1 WHERE account_id=?2",
            params![lifecycle_state, account_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn embodiment_for_account(
        &self,
        account_id: &str,
    ) -> Result<Option<PersistedEmbodimentBinding>, StoreError> {
        self.db
            .query_row(
                "SELECT account_id,inhabitant_id,scenario_digest,provider_kind,lifecycle_state,admitted_tick,starter_grant_issued FROM embodiment_bindings WHERE account_id=?1",
                [account_id],
                |r| {
                    let tick: i64 = r.get(5)?;
                    let grant: i64 = r.get(6)?;
                    Ok(PersistedEmbodimentBinding {
                        account_id: r.get(0)?,
                        inhabitant_id: r.get(1)?,
                        scenario_digest: r.get(2)?,
                        provider_kind: r.get(3)?,
                        lifecycle_state: r.get(4)?,
                        admitted_tick: tick.max(0) as u64,
                        starter_grant_issued: grant != 0,
                    })
                },
            )
            .optional()
            .map_err(StoreError::from)
    }

    pub fn list_embodiments(&self) -> Result<Vec<PersistedEmbodimentBinding>, StoreError> {
        let mut stmt = self.db.prepare(
            "SELECT account_id,inhabitant_id,scenario_digest,provider_kind,lifecycle_state,admitted_tick,starter_grant_issued FROM embodiment_bindings ORDER BY account_id",
        )?;
        let rows = stmt.query_map([], |r| {
            let tick: i64 = r.get(5)?;
            let grant: i64 = r.get(6)?;
            Ok(PersistedEmbodimentBinding {
                account_id: r.get(0)?,
                inhabitant_id: r.get(1)?,
                scenario_digest: r.get(2)?,
                provider_kind: r.get(3)?,
                lifecycle_state: r.get(4)?,
                admitted_tick: tick.max(0) as u64,
                starter_grant_issued: grant != 0,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(StoreError::from)
    }

    pub fn public_cell(&mut self, position: Position) -> Result<PublicCell, StoreError> {
        let tx = self.db.transaction()?;
        let world = replay(&tx, self.treasury, self.starter, self.terrain.as_ref())?;
        let cell = world.public_cell(position).map_err(StoreError::Domain)?;
        tx.commit()?;
        self.world = world;
        Ok(cell)
    }

    pub fn agent_view(&mut self, token: &str) -> Result<AgentView, StoreError> {
        let tx = self.db.transaction()?;
        let agent = authenticate(&tx, token)?;
        let world = replay(&tx, self.treasury, self.starter, self.terrain.as_ref())?;
        let balance = world.balance(&agent).ok_or(StoreError::Corrupt)?;
        let open_jobs = world.open_jobs();
        let physical = world.physical_view(&agent).ok_or(StoreError::Corrupt)?;
        let parcels = world.parcels();
        let open_offers = world.open_offers();
        let businesses = world.businesses_for(&agent);
        let governance = world.governance_for(&agent);
        let business_invitations = world.business_invitations_for(&agent);
        let terrain = match (&self.terrain_overlay, &self.terrain) {
            (Some(overlay), Some(terrain)) => Some(
                overlay
                    .project(&terrain.terrain, &world)
                    .map_err(StoreError::Domain)?,
            ),
            (None, None) => None,
            _ => return Err(StoreError::Corrupt),
        };
        tx.commit()?;
        self.world = world;
        Ok(AgentView {
            agent,
            balance,
            open_jobs,
            physical,
            parcels,
            open_offers,
            businesses,
            governance,
            business_invitations,
            terrain,
        })
    }

    pub fn agent_execute(
        &mut self,
        token: &str,
        id: &str,
        action: AgentAction,
    ) -> Result<(), StoreError> {
        if !valid(id) {
            return Err(StoreError::Domain(Error::Invalid));
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure_not_reconciled(&tx)?;
        let actor = authenticate(&tx, token)?;
        let namespace = serde_json::to_vec(&(&actor, id))?;
        let id = format!("agentcmd-{}", blake3::hash(&namespace).to_hex());
        let command = action.command(actor);
        let payload = serde_json::to_string(&command)?;
        let mut world = replay(&tx, self.treasury, self.starter, self.terrain.as_ref())?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT payload FROM commands WHERE command_id=?1",
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(existing) = existing {
            if existing != payload {
                return Err(StoreError::Conflict);
            }
        } else {
            command.apply(&mut world).map_err(StoreError::Domain)?;
            if !world.conserved() || !world.materials_conserved() {
                return Err(StoreError::Corrupt);
            }
            tx.execute(
                "INSERT INTO commands(command_id,payload) VALUES(?1,?2)",
                params![id, payload],
            )?;
        }
        tx.commit()?;
        self.world = world;
        Ok(())
    }

    pub fn is_reconciled(&self) -> Result<bool, StoreError> {
        let reconciled: Option<i64> = self
            .db
            .query_row("SELECT 1 FROM ledger_reconciliations WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(reconciled.is_some())
    }

    pub fn reconciliation_snapshot(
        &self,
    ) -> Result<Option<GatewayReconciliationSnapshot>, StoreError> {
        let snapshot_json: Option<String> = self
            .db
            .query_row(
                "SELECT snapshot_json FROM ledger_reconciliations WHERE id=1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        snapshot_json
            .map(|json| serde_json::from_str(&json).map_err(StoreError::from))
            .transpose()
    }

    /// Export a canonical reconciliation snapshot and permanently lock this prototype store
    /// against further local economic mutations.
    pub fn export_reconciliation_snapshot(
        &mut self,
        reconciliation_id: &str,
        scenario_digest: &str,
    ) -> Result<GatewayReconciliationSnapshot, StoreError> {
        if !valid(reconciliation_id) || !valid_hex_digest(scenario_digest) {
            return Err(StoreError::Domain(Error::Invalid));
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some((existing_id, existing_digest, existing_json)) = tx
            .query_row(
                "SELECT reconciliation_id, scenario_digest, snapshot_json FROM ledger_reconciliations WHERE id=1",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
            )
            .optional()?
        {
            if existing_id == reconciliation_id && existing_digest == scenario_digest {
                let snapshot: GatewayReconciliationSnapshot = serde_json::from_str(&existing_json)?;
                tx.commit()?;
                return Ok(snapshot);
            }
            return Err(StoreError::Conflict);
        }

        let terrain_bound: Option<i64> = tx
            .query_row("SELECT 1 FROM terrain_binding WHERE id=1", [], |r| r.get(0))
            .optional()?;
        if terrain_bound.is_none() {
            return Err(StoreError::Domain(Error::State));
        }

        let world = replay(&tx, self.treasury, self.starter, self.terrain.as_ref())?;
        if !world.conserved() || !world.materials_conserved() {
            return Err(StoreError::Corrupt);
        }

        let mut bindings: std::collections::BTreeMap<String, (String, String)> =
            std::collections::BTreeMap::new();
        {
            let mut stmt = tx.prepare(
                "SELECT account_id, inhabitant_id, scenario_digest FROM embodiment_bindings",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (account_id, inhabitant_id, binding_digest) = row?;
                bindings.insert(account_id, (inhabitant_id, binding_digest));
            }
        }

        let resolve_inhabitant = |account_id: &str| -> Result<String, StoreError> {
            let (inhabitant_id, binding_digest) = bindings
                .get(account_id)
                .ok_or(StoreError::Domain(Error::State))?;
            if binding_digest != scenario_digest {
                return Err(StoreError::Conflict);
            }
            Ok(inhabitant_id.clone())
        };

        let mut citizen_balances = Vec::new();
        for account_id in world.citizens() {
            let inhabitant_id = resolve_inhabitant(&account_id)?;
            let balance_mk = world.balance(&account_id).ok_or(StoreError::Corrupt)?;
            citizen_balances.push(ReconciledCitizenBalance {
                account_id,
                inhabitant_id,
                balance_mk,
                balance_cents: mk_to_cents(balance_mk)?,
            });
        }

        let mut unsettled_jobs = Vec::new();
        for job in world.unsettled_jobs() {
            let employer_inhabitant_id = resolve_inhabitant(&job.employer)?;
            let worker_inhabitant_id = job.worker.as_deref().map(resolve_inhabitant).transpose()?;
            unsettled_jobs.push(ReconciledJobContract {
                job_id: job.id,
                employer_account_id: job.employer,
                employer_inhabitant_id,
                worker_account_id: job.worker,
                worker_inhabitant_id,
                reward_mk: job.reward,
                reward_cents: mk_to_cents(job.reward)?,
            });
        }

        let mut owned_parcels = Vec::new();
        for parcel in world.owned_parcels() {
            let owner_account_id = parcel.owner.ok_or(StoreError::Corrupt)?;
            let owner_inhabitant_id = resolve_inhabitant(&owner_account_id)?;
            owned_parcels.push(ReconciledParcelClaim {
                parcel_id: format!("parcel-{}-{}", parcel.position.x, parcel.position.y),
                owner_account_id,
                owner_inhabitant_id,
                x: parcel.position.x,
                y: parcel.position.y,
                kind: parcel.kind,
                building: parcel.building,
            });
        }

        let snapshot = GatewayReconciliationSnapshot {
            reconciliation_id: reconciliation_id.to_string(),
            scenario_digest: scenario_digest.to_string(),
            mk_to_cents: MK_TO_CENTS,
            treasury_mk: world.treasury(),
            citizen_balances,
            unsettled_jobs,
            owned_parcels,
            discarded_synthetic_units: world.synthetic_inventory_total(),
        };
        let snapshot_json = serde_json::to_string(&snapshot)?;
        tx.execute(
            "INSERT INTO ledger_reconciliations(id, reconciliation_id, scenario_digest, snapshot_json) VALUES(1, ?1, ?2, ?3)",
            params![reconciliation_id, scenario_digest, snapshot_json],
        )?;
        tx.commit()?;
        self.world = world;
        Ok(snapshot)
    }
}
