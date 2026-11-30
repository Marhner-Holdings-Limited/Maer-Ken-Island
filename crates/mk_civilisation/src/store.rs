//! Local, transactional command journal. The trusted caller supplies actor IDs.
use crate::{
    valid, Error, JobView, OfferView, ParcelView, PhysicalView, Position, Resource, TerrainOverlay,
    World,
};
use mk_island_api::Terrain;
use rand::{rngs::OsRng, RngCore};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc, time::Duration};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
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
    terrain: Option<Arc<Terrain>>,
    terrain_origin: Option<(usize, usize)>,
}

fn replay(
    db: &Connection,
    treasury: u64,
    starter: u64,
    terrain: Option<Arc<Terrain>>,
    origin: Option<(usize, usize)>,
) -> Result<World, StoreError> {
    let mut world = match (terrain, origin) {
        (Some(terrain), Some((row, col))) => {
            World::new_on_terrain(treasury, starter, terrain, row, col)
                .map_err(StoreError::Domain)?
        }
        (None, None) => World::new(treasury, starter),
        _ => return Err(StoreError::Corrupt),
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
            CREATE TABLE IF NOT EXISTS terrain_binding (id INTEGER PRIMARY KEY CHECK(id=1), terrain BLOB NOT NULL, origin_row INTEGER NOT NULL CHECK(origin_row>=0), origin_col INTEGER NOT NULL CHECK(origin_col>=0), digest TEXT NOT NULL);")?;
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
        let (terrain, terrain_origin) = match terrain_record.as_ref() {
            Some((bytes, row, col, digest)) => {
                if *row < 0 || *col < 0 || blake3::hash(bytes).to_hex().as_str() != digest {
                    return Err(StoreError::Corrupt);
                }
                let terrain = Terrain::parse(bytes).map_err(|_| StoreError::Corrupt)?;
                (
                    Some(Arc::new(terrain)),
                    Some((*row as usize, *col as usize)),
                )
            }
            None => (None, None),
        };
        let world = replay(&tx, treasury, starter, terrain.clone(), terrain_origin)?;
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
            terrain_origin,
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
        World::new_on_terrain(treasury, starter, terrain.clone(), origin_row, origin_col)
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
        tx.commit()?;
        store.world = replay(
            &store.db,
            treasury,
            starter,
            Some(terrain.clone()),
            Some((origin_row, origin_col)),
        )?;
        store.terrain_overlay = Some(
            TerrainOverlay::from_bytes(terrain_bytes, origin_row, origin_col, &store.world)
                .map_err(StoreError::Domain)?,
        );
        store.terrain = Some(terrain);
        store.terrain_origin = Some((origin_row, origin_col));
        Ok(store)
    }

    /// Immutable island terrain binding loaded from world genesis, if configured.
    pub fn terrain_overlay(&self) -> Option<&TerrainOverlay> {
        self.terrain_overlay.as_ref()
    }

    /// Last committed local view; refresh before reading across writers.
    pub fn world(&self) -> &World {
        &self.world
    }
    pub fn refresh(&mut self) -> Result<(), StoreError> {
        self.world = replay(
            &self.db,
            self.treasury,
            self.starter,
            self.terrain.clone(),
            self.terrain_origin,
        )?;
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
        let mut world = replay(
            &tx,
            self.treasury,
            self.starter,
            self.terrain.clone(),
            self.terrain_origin,
        )?;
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

#[derive(Serialize)]
pub struct AgentView {
    pub agent: String,
    pub balance: u64,
    pub open_jobs: Vec<JobView>,
    pub physical: PhysicalView,
    pub parcels: Vec<ParcelView>,
    pub open_offers: Vec<OfferView>,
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

impl Store {
    /// Operator-only admission. Grant and credential are committed together.
    pub fn provision(&mut self, owner: &str, agent: &str) -> Result<String, StoreError> {
        let mut random = [0u8; 32];
        OsRng
            .try_fill_bytes(&mut random)
            .map_err(|_| StoreError::Entropy)?;
        let token: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let hash = blake3::hash(token.as_bytes()).to_hex().to_string();
        let id = format!("provision-{}", blake3::hash(agent.as_bytes()).to_hex());
        let command = Command::Admit {
            owner: owner.into(),
            agent: agent.into(),
        };
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut world = replay(
            &tx,
            self.treasury,
            self.starter,
            self.terrain.clone(),
            self.terrain_origin,
        )?;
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

    pub fn revoke(&mut self, agent: &str) -> Result<(), StoreError> {
        if self.db.execute(
            "UPDATE agent_credentials SET revoked=1 WHERE agent=?1",
            [agent],
        )? == 0
        {
            return Err(StoreError::Domain(Error::Unknown));
        }
        Ok(())
    }

    pub fn agent_view(&mut self, token: &str) -> Result<AgentView, StoreError> {
        let tx = self.db.transaction()?;
        let agent = authenticate(&tx, token)?;
        let world = replay(
            &tx,
            self.treasury,
            self.starter,
            self.terrain.clone(),
            self.terrain_origin,
        )?;
        let balance = world.balance(&agent).ok_or(StoreError::Corrupt)?;
        let open_jobs = world.open_jobs();
        let physical = world.physical_view(&agent).ok_or(StoreError::Corrupt)?;
        let parcels = world.parcels();
        let open_offers = world.open_offers();
        tx.commit()?;
        self.world = world;
        Ok(AgentView {
            agent,
            balance,
            open_jobs,
            physical,
            parcels,
            open_offers,
            terrain: self.terrain_overlay.clone(),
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
        let actor = authenticate(&tx, token)?;
        let namespace = serde_json::to_vec(&(&actor, id))?;
        let id = format!("agentcmd-{}", blake3::hash(&namespace).to_hex());
        let command = action.command(actor);
        let payload = serde_json::to_string(&command)?;
        let mut world = replay(
            &tx,
            self.treasury,
            self.starter,
            self.terrain.clone(),
            self.terrain_origin,
        )?;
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
}
