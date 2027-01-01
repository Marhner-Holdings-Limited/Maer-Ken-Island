//! Phase 4 Task 6: what the dashboard is allowed to see of the island.
//!
//! The simulation owns its state on one thread and nothing else may touch
//! it. After each step it publishes one of these — a plain, serializable
//! description of the world at that moment — and every GET handler reads
//! only this. A request can never block a step, and a half-stepped island
//! can never be rendered.
//!
//! What goes in is what somebody looking at the page needs. The whole state
//! is far too large to publish on every step (a quarter of a million stems
//! alone), so the vegetation is a count and a mass, not a list of trees.

use std::collections::BTreeMap;
use std::sync::Arc;

use mk_engine::humans::dialogue::ConversationRelationship;
use mk_engine::humans::HumanBeing;
use mk_engine::organisms::dimensions::{self, Dimensions};
use mk_engine::regional::estate_layout::Space;
use mk_engine::regional::life::IslandLife;
use serde::Serialize;

/// Every shape that crosses the network is defined once, in
/// `mk_island_api`, and re-exported here so this module's callers are
/// unchanged by the move. The server writes them; the web app and the
/// desktop application read them; none of the three can drift from the
/// others without failing to compile.
///
/// What stays here is what cannot cross a network as it stands:
/// [`IslandProjection`] and [`Views`] hold engine state behind `Arc`s, and
/// [`Terrain`] holds two of the island's own grids.
pub use mk_island_api::{
    Building, Cell, Clock, Conversation, ConversationLine, Digest, Economy, EconomyEntry, Estate,
    Fire, Item, Land, Person, Property, SpaceChoice, Stocks, Structure, TimelineEntry, Tree, Trees,
    World,
};

/// How many of the island's recent conversations the dashboard shows.
///
/// `HumanSystem` keeps 500. Serving all of them would be a wall of text
/// nobody reads, and the ones worth reading are the recent ones, so the
/// page takes this many from the newest end and says so.
pub const CONVERSATIONS_SHOWN: usize = 40;

/// How much of the timeline is kept for the pages, newest entries first to
/// be kept. The record itself has no limit, and a client refuses a reply
/// past 16 MiB, so sending all of it would one day leave the page with none.
pub const TIMELINE_SHOWN: usize = 1_000;
pub const TIMELINE_SHOWN_BYTES: usize = 4 * 1024 * 1024;

/// How many lines of each conversation the dashboard is sent.
///
/// A conversation is the whole exchange between a pair, so one can run
/// for a waking stretch and hold about a thousand lines. A card showing
/// a thousand lines is not a card, and a reader opening the page wants
/// what was just said. So the feed carries the most recent lines and
/// `Conversation::lines_said` says how many there really are.
pub const LINES_SHOWN: usize = 12;

/// The island at one moment, as the dashboard sees it.
#[derive(Debug, Clone, Default, Serialize)]
pub struct IslandProjection {
    /// False before the first step has been published, so a page loaded in
    /// the first moments says so rather than showing an empty island.
    pub running: bool,
    pub clock: Clock,
    pub people: Vec<Person>,
    pub estate: Estate,
    pub land: Land,
    pub stocks: Stocks,
    /// The wildfires burning now.
    pub fires: Vec<Fire>,
    /// Every islander's full canonical record, by agent id.
    ///
    /// Not in the JSON: this is what the per-person page reads, one at a
    /// time, and dumping a whole population into every `/api/world` reply
    /// would be absurd. Behind an `Arc` because a projection is cloned on
    /// every read and these are large.
    ///
    /// Refreshed on the digest's cadence rather than every step, and that
    /// is a choice about scale rather than a present necessity: measured,
    /// copying every record costs 336 µs for the two founders — about
    /// 170 µs each — against a **4.3 ms** step on the real island
    /// (`benchmarks/phase4_cost.md`; the 1.2 ms once quoted here was
    /// measured on a 50-tree patch). Cheap now; at the town-sized
    /// population of Phase 4b it would be tens of milliseconds per step for
    /// records nobody is reading. `records_at_tick` says how old they are
    /// and the page says so too, so the cadence can change later without
    /// anything having been claimed that was not true.
    ///
    /// A creation refreshes them immediately regardless, because creating
    /// somebody and then being told they do not exist would be absurd.
    #[serde(skip)]
    pub records: Arc<BTreeMap<String, HumanBeing>>,
    pub records_at_tick: u64,
    /// The estate's properties: buildings, items, who owns them and where
    /// they stand.
    ///
    /// Behind an `Arc` and built once, because this does not change: the
    /// properties are placed at bootstrap and nothing in Phase 4 moves a
    /// building or sells a quad bike. When something does, this becomes a
    /// per-step or per-cadence refresh like `records`, and the shape here
    /// does not have to change for that.
    #[serde(skip)]
    pub properties: Arc<Vec<Property>>,
    /// The resource economy: what has been built and what it recorded.
    ///
    /// Refreshed on the digest's cadence, like `records`, and refreshed at
    /// once when a command lands — a structure an operator just built
    /// should be there when they look, not an hour of island time later.
    #[serde(skip)]
    pub economy: Arc<Economy>,
    pub economy_at_tick: u64,
    /// The latest of what has reached the island from outside, in order: see
    /// [`TIMELINE_SHOWN`].
    ///
    /// Refreshed when a command lands rather than on a cadence, because
    /// that is exactly when it changes — and it is the one view where being
    /// an hour of island time behind would be plainly wrong, since a person
    /// looks at it to see what they just did.
    #[serde(skip)]
    pub timeline: Arc<Vec<TimelineEntry>>,
    /// How many there have been altogether.
    #[serde(skip)]
    pub timeline_total: usize,
    /// The island's recent conversations, newest first.
    ///
    /// Skipped from the status body like the other heavy views: a page
    /// polling the clock every second has no use for forty conversations
    /// with it, and `/api/conversations` serves them on their own.
    #[serde(skip)]
    pub conversations: Arc<Vec<Conversation>>,
    /// Every individual stem the island holds, republished on its own
    /// cadence -- `TREES_EVERY`, a simulated day, rather than the hourly
    /// one the records and the economy ride. The patch holds about
    /// 200,000 of them at 56 bytes apiece, so this copy is eleven
    /// megabytes where the conversation feed is forty exchanges of at
    /// most `LINES_SHOWN` lines each; `tests/tree_cost.rs` measures it.
    ///
    /// Skipped from the status body, and harder than the other skips: a
    /// page polling the clock every second must not be handed two hundred
    /// thousand stems with it. `/api/trees` serves the ones inside a box.
    #[serde(skip)]
    pub trees: Arc<Vec<mk_engine::regional::local_vegetation::TreeInstance>>,
    /// The oil chain and the money: fields, stores, accounts, loans and
    /// each business's latest month. Rebuilt every step, since it is a few
    /// dozen numbers; skipped from the status body, `/api/industry` serves it.
    #[serde(skip)]
    pub industry: Arc<Industry>,
    /// The estate's power and its timber; skipped from the status body,
    /// `/api/power` and `/api/timber` serve them.
    #[serde(skip)]
    pub power: Arc<Power>,
    #[serde(skip)]
    pub timber: Arc<Timber>,
    /// The household's food and water; `/api/food` serves it.
    #[serde(skip)]
    pub food: Arc<Food>,
    /// The town and its actual payroll-bearing businesses. Served separately.
    #[serde(skip)]
    pub town: Arc<TownView>,
    /// Operator-only external embodiment bindings, served exclusively on
    /// `ControlAuth`-gated `/api/world/operator`. Never serialized into
    /// `/api/world` or `/api/public/world`.
    #[serde(skip)]
    pub embodiments: Arc<Vec<OperatorEmbodimentView>>,
    /// Operator-only: the gateway ledger imports this island has applied, so
    /// a gateway can tell when a rollback has undone one.
    #[serde(skip)]
    pub reconciliations: Arc<Vec<String>>,
    /// The canonical state digest, and the tick it was taken at.
    ///
    /// Two islands showing the same digest at the same tick are the same
    /// island, which is what makes a dashboard reading worth comparing
    /// against a headless run's. It is not refreshed every step: hashing
    /// it walks a quarter of a million stems and two 1,152,000-cell grids,
    /// which measured at about 580 ms against a 3 ms step — publishing it
    /// every step made the island run two hundred times slower than it
    /// needed to, for a number nobody reads that often.
    pub digest: Digest,
}

/// The parts of a projection that are refreshed on their own schedule
/// rather than rebuilt every step.
///
/// Together rather than as six parameters, because they travel together:
/// the loop holds exactly this and hands it over whole, and `of` would
/// otherwise take eleven arguments nobody could read in order.
#[derive(Clone)]
pub struct Views {
    pub records: Arc<BTreeMap<String, HumanBeing>>,
    pub records_at_tick: u64,
    pub conversations: Arc<Vec<Conversation>>,
    pub trees: Arc<Vec<mk_engine::regional::local_vegetation::TreeInstance>>,
    pub properties: Arc<Vec<Property>>,
    pub economy: Arc<Economy>,
    pub economy_at_tick: u64,
    /// Totals over every tree and every cell, which take longer to add up
    /// than a step takes to run and move by the hour at most.
    pub land: Land,
    pub timeline: Arc<Vec<TimelineEntry>>,
    pub timeline_total: usize,
}

impl Views {
    /// Every view, built fresh. Used once at startup; the loop then
    /// refreshes each part on its own schedule.
    pub fn of(life: &IslandLife) -> Self {
        Self {
            records: IslandProjection::records_now(life),
            records_at_tick: life.tick,
            conversations: IslandProjection::conversations_now(life),
            trees: IslandProjection::trees_now(life),
            properties: IslandProjection::properties_now(life),
            economy: IslandProjection::economy_now(life),
            economy_at_tick: life.tick,
            land: IslandProjection::land_now(life),
            timeline: IslandProjection::timeline_now(life),
            timeline_total: life.replay_log().entries().len(),
        }
    }
}

/// What a recipe is called, for somebody reading rather than parsing.
///
/// `StructureKind::display_name` already exists for exactly this, and the
/// four buildable recipes are the four structure kinds, so a page shows
/// "Wooden Shelter" rather than the enum's `WoodenShelter`. Anything that
/// is not one of those four falls back to its own name, which is still
/// better than nothing and does not pretend to a nicety it has not got.
fn recipe_name(recipe: mk_engine::resource_economy::RecipeId) -> String {
    use mk_engine::resource_economy::RecipeId;
    use mk_interventions::StructureKind;
    match recipe {
        RecipeId::WoodenShelter => StructureKind::WoodenShelter.display_name().to_string(),
        RecipeId::Workshop => StructureKind::Workshop.display_name().to_string(),
        RecipeId::Storage => StructureKind::Storage.display_name().to_string(),
        RecipeId::StoneHouse => StructureKind::StoneHouse.display_name().to_string(),
        other => format!("{other:?}"),
    }
}

/// An economy event's subject, named the way the rest of the page names it.
///
/// `subject` is free text the economy writes for itself, and for a
/// construction it is a `RecipeId` through `{:?}`. Left alone, the same
/// building read "Stone House" in the structures table and "StoneHouse" one
/// table below it, which is the sort of thing that makes a reader wonder
/// whether they are looking at two different things. Only the four
/// buildable structures are renamed, and only for display: the event
/// itself is untouched.
fn readable_subject(subject: &str) -> String {
    mk_interventions::StructureKind::ALL
        .iter()
        .find(|kind| format!("{kind:?}") == subject)
        .map(|kind| kind.display_name().to_string())
        .unwrap_or_else(|| subject.to_string())
}

/// A command in a line, for a timeline a person reads.
fn describe(command: &mk_engine::regional::commands::IslandCommand) -> String {
    use mk_engine::regional::commands::{ControlCommand, IslandCommand};
    match command {
        IslandCommand::CreateHuman(request) => {
            format!("created {}", request.name)
        }
        IslandCommand::Intervention(action) => {
            mk_engine::regional::interventions::action_name(action).to_string()
        }
        IslandCommand::Control(control) => match control {
            ControlCommand::Pause => "paused".to_string(),
            ControlCommand::Resume => "resumed".to_string(),
            ControlCommand::Step(n) => format!("stepped {n}"),
            // Only recorded once a snapshot has actually been written
            // (`sim::apply` saves first and records second), so the past
            // tense is earned. It did not used to be: this line read the
            // same while nothing anywhere wrote a snapshot.
            ControlCommand::Snapshot => "wrote a snapshot".to_string(),
            ControlCommand::SetSpeed(speed) => format!("set the speed to {speed}"),
        },
        IslandCommand::AdmitExternalAccount(request) => {
            format!("admitted external account {}", request.account_id)
        }
        IslandCommand::SetParentingConsent(cmd) => {
            if cmd.consenting {
                format!("recorded parenting consent for {}", cmd.inhabitant_id)
            } else {
                format!("withdrew parenting consent for {}", cmd.inhabitant_id)
            }
        }
        IslandCommand::ExternalAccountLifecycle(cmd) => {
            use mk_engine::regional::embodiment::ExternalAccountLifecycleCommand;
            match cmd {
                ExternalAccountLifecycleCommand::Participant {
                    account_id, action, ..
                } => {
                    format!("participant {account_id} lifecycle action {action:?}")
                }
                ExternalAccountLifecycleCommand::Disconnect { account_id } => {
                    format!("disconnected external account {account_id}")
                }
                ExternalAccountLifecycleCommand::Reconnect { account_id } => {
                    format!("reconnected external account {account_id}")
                }
                ExternalAccountLifecycleCommand::Revoke { account_id } => {
                    format!("revoked external account {account_id}")
                }
            }
        }
        IslandCommand::ExternalIntention(cmd) => {
            format!(
                "queued external intention {:?} for {}",
                cmd.intent, cmd.account_id
            )
        }
        IslandCommand::EnableCoastalFishery {
            resilience,
            carrying_capacity_t,
        } => {
            format!("enabled coastal fishery ({resilience:?}, {carrying_capacity_t:.1} t)")
        }
        IslandCommand::NativeTimedAction(cmd) => {
            format!("started native timed action for {}", cmd.inhabitant_id)
        }
        IslandCommand::ExternalTimedAction(cmd) => {
            format!("started external timed action for {}", cmd.account_id)
        }
        IslandCommand::NativeSocietyAction(cmd) => {
            format!("applied native society action for {}", cmd.inhabitant_id)
        }
        IslandCommand::ExternalSocietyAction(cmd) => {
            format!("applied external society action for {}", cmd.account_id)
        }
        IslandCommand::ReconcileGatewayLedger(import) => {
            format!("reconciled gateway ledger {}", import.reconciliation_id)
        }
        IslandCommand::RunEnterprisePayroll => "called payday".to_string(),
        IslandCommand::HireAdministrator { enterprise } => {
            format!("offered an administrator's job at {enterprise}")
        }
        IslandCommand::FundEnterprise { enterprise, cents } => {
            format!("founders put {cents} cents into {enterprise}")
        }
        IslandCommand::SocialLifecycle(cmd) => {
            format!(
                "updated social lifecycle for {} and {}",
                cmd.actor_id(),
                cmd.partner_id()
            )
        }
        IslandCommand::NativeSocialLifecycle(cmd) => {
            format!(
                "updated native social lifecycle for {} and {}",
                cmd.action.actor_id(),
                cmd.action.partner_id()
            )
        }
        IslandCommand::ExternalSocialLifecycle(cmd) => {
            format!("updated external social lifecycle for {}", cmd.account_id)
        }
        IslandCommand::SettleDeceasedEstate { deceased_id } => {
            format!("settled deceased estate for {deceased_id}")
        }
    }
}

/// How the two speakers are related, for somebody reading rather than
/// parsing. `Other` is every pairing that is not kin, which on this island
/// means two people who were near each other and one of them reached out,
/// so "neighbours" says what it is without claiming more.
fn relationship_name(relationship: ConversationRelationship) -> &'static str {
    match relationship {
        ConversationRelationship::Founders => "founders",
        ConversationRelationship::ParentChild => "parent and child",
        ConversationRelationship::Siblings => "siblings",
        ConversationRelationship::Other => "neighbours",
    }
}

/// The island's terrain, copied once so a click can be answered without
/// disturbing the simulation.
///
/// Terrain is the one part of the world that cannot change -- the island
/// refuses `SculptTerrain` and `SmoothTerrain` -- which is what makes a
/// copy safe. Everything else the dashboard shows goes through the
/// published projection precisely because it does change.
#[derive(Debug)]
pub struct Terrain {
    pub domain: mk_island::IslandDomain,
    pub elevation_m: mk_core::grid::Grid2<f64>,
    pub land_mask: mk_core::grid::Grid2<bool>,
    /// The high-detail patch: south-west corner and size, domain metres.
    /// Fixed by the scenario, so it belongs here with the terrain.
    pub patch: (f64, f64, f64, f64),
    pub individual_centre_m: (f64, f64),
    pub individual_radius_m: f64,
    /// The estate's yard, as domain metres: west, south, east, north.
    ///
    /// Here because it is a hole in the wood. `seed_local_vegetation`
    /// refuses to place a stem inside the yard, and the individual radius
    /// is measured from the yard's own centre, so zooming to the middle of
    /// the individually-modelled wood lands you in a clearing with nothing
    /// in it. A viewer that did not know about the yard could only show
    /// that as an unexplained empty square.
    pub yard: (f64, f64, f64, f64),
    /// Per medium cell, fixed for the run: the biome, its production and
    /// the climatology's annual mean temperature (°C) and rain (mm/yr).
    /// Read by the cell inspector.
    pub biome: Vec<mk_core::biomes::BiomeType>,
    pub npp_kgc_m2_yr: Vec<f64>,
    pub mean_temperature_c: Vec<f64>,
    pub annual_rain_mm: Vec<f64>,
    /// Static, scenario-derived species/habitat view for marine cell inspection.
    /// It is not simulation state and never participates in the state digest.
    pub biota: Arc<mk_engine::regional::species::IslandBiota>,
}

impl Terrain {
    /// Copy the island's terrain. Called once, at startup.
    pub fn of(life: &IslandLife) -> Self {
        use mk_island::DomainLevel::Medium;
        let cols = life.domain.cols(Medium);
        let climate: Vec<(f64, f64)> = (0..life.domain.rows(Medium) * cols)
            .map(|i| {
                mk_engine::regional::ecology::cell_climate(
                    &life.domain,
                    &life.physical,
                    i / cols,
                    i % cols,
                )
            })
            .collect();
        // Rebuild the same deterministic, read-only species projection from
        // the scenario seed. IslandLife does not retain a second population.
        let biota = Arc::new(mk_engine::regional::species::IslandBiota::survey(
            life.canon.clone(),
            &life.scenario.seed,
            &life.domain,
            &life.ecology,
            &life.physical,
        ));
        Self {
            domain: life.domain.clone(),
            elevation_m: life.physical.geophysics.elevation_m.clone(),
            land_mask: life.physical.geophysics.land_mask.clone(),
            patch: {
                let p = life.vegetation.patch_spec();
                (p.origin_x_m, p.origin_y_m, p.width_m, p.height_m)
            },
            individual_centre_m: life.vegetation.centre_m(),
            individual_radius_m: life.vegetation.individual_radius_m,
            yard: {
                let y = life.placed.layout.yard;
                (y.x0, y.y0, y.x1, y.y1)
            },
            biome: life.ecology.biome_grid.data().to_vec(),
            npp_kgc_m2_yr: life.ecology.npp_kgc_m2_yr.data().to_vec(),
            mean_temperature_c: climate.iter().map(|(k, _)| k - 273.15).collect(),
            annual_rain_mm: climate
                .iter()
                .map(|(_, mm_day)| mm_day * EARTH_YEAR_DAYS)
                .collect(),
            biota,
        }
    }
}

/// The climatology's mean daily rain is per Earth day; a year of it is the
/// Earth year the ecology's rates are also written in.
const EARTH_YEAR_DAYS: f64 = 365.25;

/// A stem's id, stirred, so that taking one in n of them samples the wood
/// rather than the order it was generated in.
///
/// SplitMix64's finalising mix, which is a few multiplies and shifts and
/// spreads neighbouring ids right across the range. It is not randomness
/// and must not be: the same stem hashes the same way on every request and
/// in every process, so two people looking at the same box see the same
/// trees, and so does a test.
fn scattered(id: u64) -> u64 {
    let mut z = id.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Individual trees inside a box of domain metres, thinned to `cap`.
///
/// Capped because the island holds about 200,000 stems and a viewer zoomed
/// out over all of them wants a sample, not the lot: 200,000 of anything
/// is megabytes and draws as a solid block anyway.
///
/// Thinned on a hash of the stem's id rather than on its place in the
/// list, and that is not fussiness -- both of the obvious ways are wrong.
///
/// The stems are generated in an order that tracks position, so taking the
/// first `cap` of them takes a patch of ground rather than a sample of the
/// wood. Taking every nth fixes that and buys a worse problem, which the
/// viewer showed rather than argued: the generation order is near-periodic
/// in space, a stride beats against that period, and a 4 km view of the
/// estate came out in vertical stripes and chevrons that are nowhere in
/// the island. A hash has no period to beat against. It is still a pure
/// function of the stem and not randomness, so the same box always answers
/// with the same trees -- for two people looking at one wood, and for a
/// test.
///
/// Zoom in far enough that fewer than `cap` stand in view and the thinning
/// stops: every stem in the box comes back, which is the point of the
/// whole thing.
///
/// `in_box` says how many really stood there, so a thinned view can never
/// be read as a thin wood.
pub fn trees_in(
    terrain: &Terrain,
    all: &[mk_engine::regional::local_vegetation::TreeInstance],
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    cap: usize,
) -> Trees {
    let (lo_x, hi_x) = (x0.min(x1), x0.max(x1));
    let (lo_y, hi_y) = (y0.min(y1), y0.max(y1));
    let in_view = |t: &&mk_engine::regional::local_vegetation::TreeInstance| {
        t.position_m.0 >= lo_x
            && t.position_m.0 <= hi_x
            && t.position_m.1 >= lo_y
            && t.position_m.1 <= hi_y
    };

    let mut total = 0usize;
    let mut in_box = 0usize;
    for t in all.iter().filter(|t| t.alive) {
        total += 1;
        if in_view(&t) {
            in_box += 1;
        }
    }

    // One stem in `stride` is kept, chosen by its hash, so the sample is
    // spread over the box instead of over the list. The `take` is the hard
    // cap: a hash keeps about `in_box / stride` of them rather than exactly
    // that many, and the caller was promised no more than it asked for.
    let stride = in_box.div_ceil(cap.max(1)).max(1) as u64;
    let trees: Vec<Tree> = all
        .iter()
        .filter(|t| t.alive)
        .filter(in_view)
        .filter(|t| scattered(t.id).is_multiple_of(stride))
        .take(cap)
        .map(|t| Tree {
            id: t.id,
            kind: format!("{:?}", t.kind),
            x_m: t.position_m.0,
            y_m: t.position_m.1,
            height_m: t.height_m,
            stem_diameter_m: t.stem_diameter_m,
        })
        .collect();
    Trees {
        shown: trees.len(),
        trees,
        in_box,
        patch: terrain.patch,
        individual_centre_m: terrain.individual_centre_m,
        individual_radius_m: terrain.individual_radius_m,
        yard: terrain.yard,
        total,
    }
}

/// What is at one medium-grid cell, or `None` if it is off the island.
pub fn cell_of(terrain: &Terrain, row: usize, col: usize) -> Option<Cell> {
    use mk_island::DomainLevel::Medium;
    let (rows, cols) = (terrain.domain.rows(Medium), terrain.domain.cols(Medium));
    if row >= rows || col >= cols {
        return None;
    }
    let (x_m, y_m) = terrain.domain.cell_center_m(Medium, row, col);
    // `lat_lon_at_m` answers in radians -- it is the function that put a
    // birth 0.716 degrees from the equator earlier in this branch.
    let (latitude, longitude) = terrain.domain.lat_lon_at_m(x_m, y_m);
    let marine_nodes = terrain.biota.marine_aquatic_nodes(row * cols + col);
    let marine_aquatic = if marine_nodes.is_empty() {
        (None, None, None)
    } else {
        (
            Some(marine_nodes.len()),
            Some(marine_nodes.iter().map(|node| node.individuals).sum()),
            Some(marine_nodes.iter().map(|node| node.biomass_t).sum()),
        )
    };
    Some(Cell {
        row,
        col,
        latitude: latitude.to_degrees(),
        longitude: longitude.to_degrees(),
        land: *terrain.land_mask.get(row, col),
        elevation_m: *terrain.elevation_m.get(row, col),
        buildable: mk_engine::regional::geophysics::is_buildable_cell(
            &terrain.elevation_m,
            &terrain.land_mask,
            terrain.domain.cell_size_m(Medium),
            row,
            col,
        ),
        biome: terrain
            .biome
            .get(row * cols + col)
            .map(|b| format!("{b:?}")),
        npp_kgc_m2_yr: terrain.npp_kgc_m2_yr.get(row * cols + col).copied(),
        mean_temperature_c: terrain.mean_temperature_c.get(row * cols + col).copied(),
        annual_rain_mm: terrain.annual_rain_mm.get(row * cols + col).copied(),
        marine_aquatic_species: marine_aquatic.0,
        marine_aquatic_individuals: marine_aquatic.1,
        marine_aquatic_biomass_t: marine_aquatic.2,
    })
}

impl IslandProjection {
    /// Describe an island, carrying `digest` forward from an earlier step.
    ///
    /// Everything but the digest is cheap: this walks the people and reads
    /// a handful of totals, and never copies the grids or the stems. The
    /// digest is the one expensive part, so the caller decides when to pay
    /// for a fresh one and this carries the last one in between.
    pub fn of(
        life: &IslandLife,
        requested_speed: &str,
        achieved_speed: Option<f64>,
        digest: Digest,
        views: Views,
    ) -> Self {
        let Views {
            records,
            land,
            records_at_tick,
            properties,
            economy,
            economy_at_tick,
            timeline,
            timeline_total,
            conversations,
            trees,
        } = views;
        let day_s = life.canon.rotation_period_s;
        Self {
            running: true,
            clock: Clock {
                sim_time_s: life.sim_time_s,
                tick: life.tick,
                days: life.sim_time_s as f64 / day_s,
                hour_of_day: (life.sim_time_s as f64 % day_s) / 3_600.0,
                day_length_hours: day_s / 3_600.0,
                achieved_speed,
                requested_speed: requested_speed.to_string(),
                year_length_days: Some(life.canon.orbital_period_s / day_s),
            },
            people: people(life),
            estate: estate(life),
            land,
            stocks: stocks(life),
            fires: fires(life),
            records,
            records_at_tick,
            properties,
            economy,
            economy_at_tick,
            timeline,
            timeline_total,
            conversations,
            trees,
            industry: Arc::new(industry(life)),
            power: Arc::new(power(life)),
            timber: Arc::new(timber(life)),
            food: Arc::new(food(life)),
            town: Arc::new(town(life)),
            embodiments: Arc::new(embodiments(life)),
            reconciliations: Arc::new(
                life.society
                    .applied_reconciliations
                    .iter()
                    .cloned()
                    .collect(),
            ),
            // Current only if it was taken at this tick *and* nothing has
            // changed the island since: a command applies without moving
            // the clock, so the tick alone cannot tell (`run_island` clears
            // `current` when one lands).
            digest: Digest {
                current: digest.current && digest.at_tick == life.tick,
                ..digest
            },
        }
    }

    /// The estate's properties, as they stand.
    pub fn properties_now(life: &IslandLife) -> Arc<Vec<Property>> {
        Arc::new(
            life.placed
                .property
                .properties
                .iter()
                .map(|p| Property {
                    name: p.name.clone(),
                    owners: p.owner_agent_ids.clone(),
                    cell: p.location,
                    on_this_island: p.location == Some(life.placed.location),
                    buildings: p
                        .buildings
                        .iter()
                        .map(|b| Building {
                            name: b.name.clone(),
                            kind: format!("{:?}", b.kind),
                        })
                        .collect(),
                    items: p
                        .items
                        .iter()
                        .map(|i| Item {
                            name: i.name.clone(),
                            kind: format!("{:?}", i.kind),
                        })
                        .collect(),
                })
                .collect(),
        )
    }

    /// The founders' estate as geometry: what stands where, in metres.
    ///
    /// Built once and copied, because it does not change -- the buildings
    /// are placed at bootstrap and nothing in Phase 4 moves one. A
    /// renderer fetches it when it connects and never again.
    ///
    /// The join from a placement's `item_id` to the thing's name and kind
    /// is done here. A client could do it -- fetch the inventory, match
    /// the ids -- but every client would have to, and a placement on its
    /// own does not say that the thing at these metres is a computer.
    pub fn estate_layout(life: &IslandLife) -> mk_island_api::EstateLayout {
        use mk_engine::regional::estate_layout::Space;
        let layout = &life.placed.layout;
        let rect = |r: &mk_engine::regional::estate_layout::Rect| mk_island_api::Rect {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
        };
        // Every item on every property of this estate, by id.
        // Name, kind, and how big the thing really is. The size comes
        // from `organisms::dimensions`, which is the island's own answer
        // -- derived from the item rather than stored on it, so nothing
        // here touches the state digest -- rather than something each
        // frontend makes up for itself.
        let named: std::collections::BTreeMap<u64, (&str, String, Dimensions)> = life
            .placed
            .property
            .properties
            .iter()
            .flat_map(|p| p.items.iter())
            .map(|i| {
                (
                    i.id,
                    (
                        i.name.as_str(),
                        format!("{:?}", i.kind),
                        dimensions::of(i.kind, &i.name),
                    ),
                )
            })
            .collect();
        let label_of = |space: Space| match space {
            Space::Outdoors => None,
            Space::Inside(id) => layout
                .spaces
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.label.clone()),
        };
        let patch = &layout.patch;
        mk_island_api::EstateLayout {
            patch: mk_island_api::Rect {
                x0: patch.origin_x_m,
                y0: patch.origin_y_m,
                x1: patch.origin_x_m + patch.width_m,
                y1: patch.origin_y_m + patch.height_m,
            },
            yard: rect(&layout.yard),
            buildings: layout
                .buildings
                .iter()
                .map(|b| mk_island_api::BuildingFootprint {
                    // The layout keeps a building id; the name is on the
                    // property inventory, so this looks it up and falls
                    // back to the kind rather than inventing one.
                    name: life
                        .placed
                        .property
                        .properties
                        .iter()
                        .flat_map(|p| p.buildings.iter())
                        .find(|existing| existing.id == b.building_id)
                        .map(|existing| existing.name.clone())
                        .unwrap_or_else(|| format!("{:?}", b.kind)),
                    kind: format!("{:?}", b.kind),
                    rect_m: rect(&b.rect_m),
                    rotation_deg: b.rotation_deg,
                    // The island's own height, derived like the item
                    // sizes and stored no more than they are. A shed is
                    // six metres because what is parked in it is 3.6.
                    height_m: dimensions::building_height(b.kind).height_m,
                    height_source: dimensions::building_height(b.kind).source.to_string(),
                })
                // The staff's cottages are houses too, though not on the
                // founders' inventory.
                .chain(life.staff_cottages.iter().map(|c| {
                    let height = dimensions::building_height(
                        mk_engine::organisms::property::PropertyBuildingKind::House,
                    );
                    mk_island_api::BuildingFootprint {
                        name: c.label.clone(),
                        kind: "Cottage".to_string(),
                        rect_m: rect(&c.rect_m),
                        rotation_deg: 0.0,
                        height_m: height.height_m,
                        height_source: height.source.to_string(),
                    }
                }))
                .collect(),
            spaces: layout
                .spaces
                .iter()
                .map(|s| mk_island_api::SpaceRect {
                    id: s.id.0,
                    label: s.label.clone(),
                    kind: format!("{:?}", s.kind),
                    rect_m: rect(&s.rect_m),
                })
                .collect(),
            items: layout
                .items
                .iter()
                .filter_map(|placement| {
                    let (name, kind, size) = named.get(&placement.item_id)?;
                    Some(mk_island_api::PlacedItem {
                        name: (*name).to_string(),
                        kind: kind.clone(),
                        position_m: placement.position_m,
                        space: label_of(placement.space),
                        size_m: (size.length_m, size.width_m, size.height_m),
                        size_source: size.source.to_string(),
                    })
                })
                .collect(),
            doors: layout
                .doors
                .iter()
                .map(|door| mk_island_api::Doorway {
                    a: label_of(door.a),
                    b: label_of(door.b),
                    position_m: door.position_m,
                })
                .collect(),
        }
    }

    /// What the resource economy holds, and what it has recorded.
    pub fn economy_now(life: &IslandLife) -> Arc<Economy> {
        Arc::new(Economy {
            resource_nodes: life.economy.nodes.len(),
            structures: life
                .economy
                .structures
                .iter()
                .map(|s| Structure {
                    id: s.id,
                    cell: (s.position.row, s.position.col),
                    recipe: recipe_name(s.recipe),
                    material_cost: s.material_cost,
                })
                .collect(),
            events: life
                .economy
                .events
                .iter()
                .map(|e| EconomyEntry {
                    tick: e.tick,
                    by: e.agent_id.clone(),
                    kind: format!("{:?}", e.kind),
                    subject: readable_subject(&e.subject),
                    quantity: e.quantity,
                })
                .collect(),
        })
    }

    /// The latest of what has reached this island from outside, in order.
    ///
    /// Built from the replay log rather than from a separate record, so the
    /// page and `island replay` are reading the same history — a timeline
    /// that could disagree with the log would be a second account of the
    /// same run.
    pub fn timeline_now(life: &IslandLife) -> Arc<Vec<TimelineEntry>> {
        let mut bytes = 0;
        let mut latest: Vec<TimelineEntry> = life
            .replay_log()
            .entries()
            .iter()
            .rev()
            .take(TIMELINE_SHOWN)
            .map(|entry| TimelineEntry {
                tick: entry.tick,
                sequence: entry.sequence,
                what: describe(&entry.command),
            })
            // Left out whole rather than cut short: a secret is removed
            // from these later by looking for all of it.
            .take_while(|entry| {
                bytes += entry.what.len();
                bytes <= TIMELINE_SHOWN_BYTES
            })
            .collect();
        latest.reverse();
        Arc::new(latest)
    }

    /// Copy every islander's record. Expensive — see [`IslandProjection`].
    pub fn records_now(life: &IslandLife) -> Arc<BTreeMap<String, HumanBeing>> {
        Arc::new(
            life.humans
                .registry
                .iter()
                .map(|human| (human.agent_id().to_string(), human.clone()))
                .collect(),
        )
    }

    /// The island's recent conversations, newest first.
    ///
    /// `HumanSystem` keeps a bounded feed of the last
    /// `CONVERSATION_LOG_MAX_ENTRIES` exchanges across the whole
    /// population. This copies the most recent `CONVERSATIONS_SHOWN` of
    /// them and reverses the order, because somebody opening the page
    /// wants what was just said, not what was said five hundred
    /// conversations ago. Cheap: a bounded deque of short strings, nothing
    /// like the per-human record copy.
    pub fn conversations_now(life: &IslandLife) -> Arc<Vec<Conversation>> {
        let all: Vec<&mk_engine::humans::dialogue::ConversationEvent> =
            life.humans.conversation_log().collect();
        Arc::new(
            all.iter()
                .rev()
                .take(CONVERSATIONS_SHOWN)
                .map(|event| Conversation {
                    tick: event.tick,
                    last_tick: event.last_tick,
                    relationship: relationship_name(event.relationship).to_string(),
                    // The tail, not the whole thing. A conversation is now
                    // the whole exchange between a pair rather than the
                    // minute of it that happened on one tick, and a
                    // founders' exchange runs for a waking stretch: about a
                    // thousand lines. `lines_said` carries the real length
                    // so the tail cannot be mistaken for the conversation.
                    lines: event
                        .lines
                        .iter()
                        .skip(event.lines.len().saturating_sub(LINES_SHOWN))
                        .map(|line| ConversationLine {
                            speaker_id: line.speaker_id.to_string(),
                            speaker_name: line.speaker_name.clone(),
                            text: line.text.clone(),
                        })
                        .collect(),
                    lines_said: event.lines.len(),
                })
                .collect(),
        )
    }

    /// Copy the island's individual stems.
    pub fn trees_now(
        life: &IslandLife,
    ) -> Arc<Vec<mk_engine::regional::local_vegetation::TreeInstance>> {
        Arc::new(life.vegetation.trees.clone())
    }

    /// The island's land and what grows on it, added up now.
    pub fn land_now(life: &IslandLife) -> Land {
        land(life)
    }

    /// Hash the island now. Expensive — see [`Digest`].
    pub fn digest_now(life: &IslandLife) -> Digest {
        Digest {
            value: life
                .state_digest()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            at_tick: life.tick,
            current: true,
        }
    }
}

fn people(life: &IslandLife) -> Vec<Person> {
    life.humans
        .registry
        .iter()
        .map(|human| {
            let id = human.agent_id();
            let at = life.positions.0.get(id);
            Person {
                agent_id: id.to_string(),
                alive: matches!(human.profile.status, mk_core::human::HumanStatus::Alive),
                asleep: human.circadian.asleep,
                age_years: human.development.age_years,
                space: at.map(|p| space_name(life, p.space)),
                position_m: at.map(|p| p.position_m),
                cell: at
                    .and_then(|p| {
                        let size = life.domain.cell_size_m(mk_island::DomainLevel::Medium);
                        let (x, y) = p.position_m;
                        (x >= 0.0 && y >= 0.0).then(|| ((y / size) as usize, (x / size) as usize))
                    })
                    .or_else(|| {
                        // Town residents live off-estate: their position is
                        // an island cell, not an invented estate metre offset.
                        let row = usize::try_from(human.position.row).ok()?;
                        let col = usize::try_from(human.position.col).ok()?;
                        (row < life.domain.rows(mk_island::DomainLevel::Medium)
                            && col < life.domain.cols(mk_island::DomainLevel::Medium))
                        .then_some((row, col))
                    }),
                body_carbon_kg: life.materials.body_carbon_kg(id),
                height_m: human.body.height_cm / 100.0,
                physique: life.physiques.fitness.get(id).map(|f| {
                    let mass_kg = life
                        .materials
                        .body_carbon_kg(id)
                        .map_or(human.body.weight_kg, |c| {
                            c / mk_engine::regional::materials::BODY_CARBON_PER_KG
                        });
                    mk_island_api::Physique {
                        vo2max_ml_kg_min: f.vo2max_ml_kg_min,
                        grip_strength_kg: f.strength_kg,
                        lean_kg: f.lean_kg,
                        fat_kg: f.fat_kg(mass_kg),
                    }
                }),
                vocation: Some(vocation(life, id)),
                cognition_provider: Some(
                    match life.cognition_provider(id) {
                        mk_engine::regional::embodiment::CognitionProvider::Native => "Native",
                        mk_engine::regional::embodiment::CognitionProvider::External { .. } => {
                            "External"
                        }
                    }
                    .to_string(),
                ),
                parent_ids: {
                    let mut parents = Vec::new();
                    if let Some((father, mother)) = human.parent_agent_ids() {
                        parents.push(father);
                        if mother != parents[0] {
                            parents.push(mother);
                        }
                    }
                    parents
                },
            }
        })
        .collect()
}

/// What to call a place somebody is standing in.
///
/// The layout already labels every space the way a person would say it, so
/// this looks the label up rather than printing the id. A `SpaceId` with no
/// matching space cannot happen from a consistent layout, but saying so is
/// better than rendering `Inside(SpaceId(4))` at somebody.
fn space_name(life: &IslandLife, space: Space) -> String {
    match space {
        Space::Outdoors => "Outdoors".to_string(),
        Space::Inside(id) => life
            .placed
            .layout
            .spaces
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.label.clone())
            .unwrap_or_else(|| format!("an unnamed space ({})", id.0)),
    }
}

fn estate(life: &IslandLife) -> Estate {
    let energy = &life.energy;
    let (latitude, longitude) = {
        let size = life.domain.cell_size_m(mk_island::DomainLevel::Medium);
        let (row, col) = life.placed.location;
        let (lat, lon) = life
            .domain
            .lat_lon_at_m((col as f64 + 0.5) * size, (row as f64 + 0.5) * size);
        (lat.to_degrees(), lon.to_degrees())
    };
    Estate {
        cell: life.placed.location,
        latitude,
        longitude,
        buildings: life.placed.layout.buildings.len(),
        items: life.placed.layout.items.len(),
        battery_charge_kwh: energy.batteries.iter().map(|b| b.charge_kwh).sum(),
        battery_capacity_kwh: energy.batteries.iter().map(|b| b.capacity_kwh).sum(),
        fuel_litres: energy.fuel_stores.iter().map(|s| s.litres).sum(),
        // Only where a created person may stand: the house is the
        // founders' and their children's, and a cottage its staff's.
        spaces: life
            .placed
            .layout
            .spaces_outside_house()
            .filter(|s| !life.is_somebodys_home(s.id))
            .map(|s| SpaceChoice {
                id: s.id.0,
                label: s.label.clone(),
                kind: format!("{:?}", s.kind),
            })
            .collect(),
    }
}

fn land(life: &IslandLife) -> Land {
    use mk_island::DomainLevel::Medium;
    Land {
        trees: life.vegetation.trees.len(),
        patch_carbon_kgc: life.vegetation.total_carbon_kgc(),
        island_biomass_kgc: life.ecology.total_biomass_kgc(&life.domain),
        rows: life.domain.rows(Medium),
        cols: life.domain.cols(Medium),
        land_cells: life
            .physical
            .geophysics
            .land_mask
            .data()
            .iter()
            .filter(|&&land| land)
            .count(),
        cell_size_m: life.domain.cell_size_m(Medium),
    }
}

/// Operator-only view of one external AI embodiment binding.
///
/// Never serialized into `/api/world` or `/api/public/world`; returned only
/// by `GET /api/world/operator` behind [`ControlAuth`](super::auth::ControlAuth).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OperatorEmbodimentView {
    pub account_id: String,
    pub inhabitant_id: String,
    pub provider_kind: String,
    pub state: String,
    pub state_tick: Option<u64>,
    pub fallback_policy: String,
    pub admitted_tick: u64,
    pub last_executed_tick: Option<u64>,
    pub has_pending_intention: bool,
    pub guardian_parent_ids: Vec<String>,
}

fn embodiments(life: &IslandLife) -> Vec<OperatorEmbodimentView> {
    use mk_engine::regional::embodiment::EmbodimentState;
    life.embodiments
        .by_account
        .values()
        .map(|binding| {
            let (state, state_tick) = match binding.state {
                EmbodimentState::ActiveConnected => ("ActiveConnected", None),
                EmbodimentState::ActiveDisconnected => ("ActiveDisconnected", None),
                EmbodimentState::Revoked { revoked_at_tick } => ("Revoked", Some(revoked_at_tick)),
                EmbodimentState::Deceased { died_at_tick } => ("Deceased", Some(died_at_tick)),
                EmbodimentState::Removed { removed_at_tick } => ("Removed", Some(removed_at_tick)),
            };
            OperatorEmbodimentView {
                account_id: binding.account_id.clone(),
                inhabitant_id: binding.inhabitant_id.clone(),
                provider_kind: binding.provider_kind.clone(),
                state: state.to_string(),
                state_tick,
                fallback_policy: format!("{:?}", binding.fallback_policy),
                admitted_tick: binding.admitted_tick,
                last_executed_tick: binding.last_executed_tick,
                has_pending_intention: binding.pending_intention.is_some(),
                guardian_parent_ids: binding.guardian_parent_ids.clone(),
            }
        })
        .collect()
}

/// The estate's power plant, fuel, loads and vehicles, for the power page.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Power {
    /// Every fuel store: its fuel ("Diesel" or "Petrol") and litres left.
    pub fuel_stores: Vec<(String, f64)>,
    /// Every generator: rated kW, fuel and litres burned per kWh.
    pub generators: Vec<(f64, String, f64)>,
    pub solar_rated_kw: f64,
    pub battery_charge_kwh: f64,
    pub battery_capacity_kwh: f64,
    /// Rivers feeding a hydro line.
    pub hydro_lines: usize,
    /// Every appliance and whether it is running now.
    pub loads: Vec<PowerLoad>,
    /// The lights on now, and the kW they draw.
    pub lights_on: usize,
    pub lights_kw: f64,
    pub vehicles: Vec<Vehicle>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PowerLoad {
    pub name: String,
    pub kw: f64,
    pub in_use: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Vehicle {
    pub name: String,
    pub fuel: String,
    pub litres: f64,
    pub tank_litres: f64,
}

fn power(life: &IslandLife) -> Power {
    let e = &life.energy;
    let lights_on: Vec<_> = e.lighting.iter().filter(|l| l.in_use).collect();
    Power {
        fuel_stores: e
            .fuel_stores
            .iter()
            .map(|s| (format!("{:?}", s.fuel), s.litres))
            .collect(),
        generators: e
            .generators
            .iter()
            .map(|g| (g.rated_kw, format!("{:?}", g.fuel), g.litres_per_kwh))
            .collect(),
        solar_rated_kw: e.solar.iter().map(|a| a.rated_kw).sum(),
        battery_charge_kwh: e.batteries.iter().map(|b| b.charge_kwh).sum(),
        battery_capacity_kwh: e.batteries.iter().map(|b| b.capacity_kwh).sum(),
        hydro_lines: e.hydro.len(),
        loads: e
            .loads
            .iter()
            .map(|l| PowerLoad {
                name: l.name.clone(),
                kw: l.kw,
                in_use: l.in_use,
            })
            .collect(),
        lights_on: lights_on.len(),
        lights_kw: lights_on.iter().map(|l| l.kw).sum(),
        vehicles: e
            .vehicles
            .iter()
            .map(|v| Vehicle {
                name: v.name.clone(),
                fuel: format!("{:?}", v.fuel),
                litres: v.litres,
                tank_litres: v.tank_litres,
            })
            .collect(),
    }
}

/// The estate's timber, for the timber page: logs by where they lie, and
/// the seasoned wood in the stock.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Timber {
    pub standing_trees: usize,
    /// Logs and pieces on the ground, on a vehicle and in the store.
    pub ground: LogTally,
    pub on_vehicles: LogTally,
    pub stored: LogTally,
    /// Seasoned wood in the stock (kg), ready to burn or build with.
    pub seasoned_wood_kg: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LogTally {
    pub count: usize,
    pub dry_kg: f64,
    /// Water still in the wood (kg).
    pub water_kg: f64,
}

fn timber(life: &IslandLife) -> Timber {
    use mk_engine::regional::timber::LogPlace;
    let mut out = Timber {
        standing_trees: life.vegetation.trees.len(),
        seasoned_wood_kg: life
            .materials
            .stock_kg(mk_engine::regional::materials::Material::Wood),
        ..Timber::default()
    };
    for log in life.materials.logs() {
        let tally = match log.place {
            LogPlace::Ground => &mut out.ground,
            LogPlace::Vehicle(_) => &mut out.on_vehicles,
            LogPlace::Stored => &mut out.stored,
        };
        tally.count += 1;
        tally.dry_kg += log.dry_kg;
        tally.water_kg += log.water_kg;
    }
    out
}

/// The household's food and water, for the food page.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Food {
    /// Food in the store (kg).
    pub plant_food_kg: f64,
    pub meat_kg: f64,
    pub milk_kg: f64,
    pub vegetables_kg: f64,
    /// The rainwater tank, if the house has one.
    pub tank_capacity_kg: Option<f64>,
    pub tank_stored_kg: Option<f64>,
    /// Times someone wanted food or water and found none.
    pub food_shortfalls: u64,
    pub water_shortfalls: u64,
    /// Trips to the town's stall that found it sold out.
    pub stall_sold_out: u64,
    /// Who is out gathering food, and who is fetching water.
    pub foraging: Vec<String>,
    pub fetching_water: Vec<String>,
}

fn food(life: &IslandLife) -> Food {
    use mk_engine::regional::materials::Material;
    Food {
        plant_food_kg: life.materials.stock_kg(Material::PlantFood),
        meat_kg: life.materials.stock_kg(Material::Meat),
        milk_kg: life.materials.stock_kg(Material::Milk),
        vegetables_kg: life.materials.stock_kg(Material::Vegetables),
        tank_capacity_kg: life.household_water.as_ref().map(|w| w.capacity_kg),
        tank_stored_kg: life.household_water.as_ref().map(|w| w.stored_kg),
        food_shortfalls: life.shortfalls.food,
        water_shortfalls: life.shortfalls.water,
        stall_sold_out: life.shortfalls.sold_out,
        foraging: life.foraging.keys().cloned().collect(),
        fetching_water: life.water_trips.keys().cloned().collect(),
    }
}

/// The town dashboard is a read-only projection of the simulation, not a
/// separate roster. The founders' estate and the town never share residents.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TownView {
    /// False on an island where no town-sized hydro site could be founded.
    pub founded: bool,
    /// Medium-grid location of the town, when it exists.
    pub cell: Option<(usize, usize)>,
    /// Living registered townsfolk, whether currently at home or away.
    pub residents: usize,
    /// Living residents physically standing on the town's cell at this tick.
    pub present: usize,
    /// Town employers with real staff and real accrued hours.
    pub enterprises: Vec<TownEmployer>,
    /// The town's homes, in the order they were let.
    pub homes: Vec<TownHomeView>,
    /// The town's own power plant, where its river allowed one.
    pub power: Option<TownPowerView>,
}

/// A home in the town and how its household stands with its bills.
#[derive(Debug, Clone, Serialize)]
pub struct TownHomeView {
    pub label: String,
    pub bedrooms: u8,
    pub tenant: String,
    /// Living members of its household.
    pub people: usize,
    /// Who bought it, if anybody has: it pays no rent.
    pub owner: Option<String>,
    pub evicted: bool,
    /// The ground cell it stands on.
    pub cell: Option<(usize, usize)>,
    pub rent_cents_per_month: i64,
    pub rent_owed_cents: i64,
    pub power_owed_cents: i64,
    pub water_owed_cents: i64,
    pub power_connected: bool,
    pub school_owed_cents: i64,
    /// Whether overdue rent has been written up.
    pub arrears_written_up: bool,
    /// Cooking gas left in its bottle (kg).
    pub gas_kg: f64,
    /// Firewood stacked for its log burner (kg), and whether the living room
    /// is being heated.
    pub firewood_kg: f64,
    pub fire_lit: bool,
}

/// Totals since the town's plant was switched on.
#[derive(Debug, Clone, Serialize)]
pub struct TownPowerView {
    pub rated_kw: f64,
    pub generated_kwh: f64,
    pub sold_kwh: f64,
    pub unmet_kwh: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TownEmployer {
    pub name: String,
    pub staff: usize,
    /// Hours accrued since the last payroll run, not lifetime work.
    pub unpaid_hours: f64,
    pub payslips: usize,
    /// The actual roster, rather than inferred positions or expected staff.
    pub workers: Vec<TownWorker>,
}

/// A person currently on the town business's employment register. The
/// amounts and hours come straight from the payroll ledger, not estimates.
#[derive(Debug, Clone, Serialize)]
pub struct TownWorker {
    pub person: String,
    pub hourly_cents: i64,
    /// Hours worked since the last pay run, not total hours in their life.
    pub hours_unpaid: f64,
    /// Past earnings still owed, without counting hours yet to be paid.
    pub wages_owed_cents: i64,
}

fn town(life: &IslandLife) -> TownView {
    use mk_core::human::HumanStatus;
    use mk_engine::regional::town::{
        BANK, ESTATE_FARM, ESTATE_HOUSE, FORESTRY, HEALTH, HOMES, POWER, SCHOOL,
    };

    let residents: Vec<_> = life
        .humans
        .registry
        .iter()
        .filter(|h| life.townsfolk.contains(h.agent_id()))
        .filter(|h| matches!(h.profile.status, HumanStatus::Alive))
        .collect();
    let present = life.town_cell.map_or(0, |(row, col)| {
        residents
            .iter()
            .filter(|h| h.position.row == row as i32 && h.position.col == col as i32)
            .count()
    });
    let enterprises = life
        .money
        .as_ref()
        .map(|money| {
            money
                .enterprises
                .iter()
                .filter(|e| {
                    [
                        HEALTH,
                        SCHOOL,
                        HOMES,
                        POWER,
                        BANK,
                        FORESTRY,
                        ESTATE_FARM,
                        ESTATE_HOUSE,
                    ]
                    .contains(&e.name.as_str())
                })
                .map(|e| TownEmployer {
                    name: e.name.clone(),
                    staff: e.staff.len(),
                    unpaid_hours: e.staff.iter().map(|employee| employee.hours_unpaid).sum(),
                    payslips: e.payslips.len(),
                    workers: e
                        .staff
                        .iter()
                        .map(|worker| TownWorker {
                            person: worker.person.clone(),
                            hourly_cents: worker.hourly_cents,
                            hours_unpaid: worker.hours_unpaid,
                            wages_owed_cents: worker.wages_owed,
                        })
                        .collect(),
                })
                .collect()
        })
        .unwrap_or_default();
    let households = life.town_households();
    let homes = life.housing.as_ref().map_or_else(Vec::new, |housing| {
        housing
            .homes
            .iter()
            .map(|h| TownHomeView {
                label: h.tenancy.house_label.clone(),
                bedrooms: h.bedrooms,
                tenant: h.tenancy.tenant.clone(),
                people: households.get(&h.household).map_or(0, Vec::len),
                owner: h.owner.clone(),
                evicted: h.tenancy.evicted,
                cell: if h.on_estate {
                    life.farm_cell()
                } else {
                    life.town_cell
                },
                rent_cents_per_month: h.tenancy.rent_cents_per_month,
                rent_owed_cents: h.tenancy.rent_billing.owed,
                power_owed_cents: h.power_bill.owed,
                water_owed_cents: h.water_bill.owed,
                power_connected: h.power_bill.connected,
                school_owed_cents: h.school_bill.owed,
                arrears_written_up: h.tenancy.arrears_notice.is_some(),
                gas_kg: h.gas.kg,
                firewood_kg: life.home_firewood_kg(&h.household),
                fire_lit: h.fire.heating,
            })
            .collect()
    });
    let power = life
        .housing
        .as_ref()
        .and_then(|h| h.power.as_ref())
        .map(|p| TownPowerView {
            rated_kw: p.supply.site.design.rated_kw,
            generated_kwh: p.generated_kwh,
            sold_kwh: p.sold_kwh,
            unmet_kwh: p.unmet_kwh,
        });
    TownView {
        homes,
        power,
        founded: life.town_cell.is_some(),
        cell: life.town_cell,
        residents: residents.len(),
        present,
        enterprises,
    }
}

/// The oil chain and the money, for the industry page.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Industry {
    /// False when the island has no petroleum: no chain runs.
    pub chain: bool,
    pub fields: Vec<Field>,
    /// The refinery's products waiting in the store (tonnes), by product.
    pub products_t: Vec<(String, f64)>,
    pub refined_m3: f64,
    /// Leaked methane still in the air (kg C).
    pub atmos_ch4_kgc: f64,
    /// False before the books open.
    pub money: bool,
    /// Every account, in cents.
    pub accounts: Vec<Account>,
    pub loans: Vec<Account>,
    pub issued_cents: i64,
    pub held_cents: i64,
    /// Whether money held equals money issued and lent.
    pub money_closes: bool,
    pub enterprises: Vec<Business>,
    /// The latest pay runs across every business, newest first.
    pub payslips: Vec<mk_engine::regional::economy::enterprise::Payslip>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Field {
    pub analogue: String,
    pub cell: (usize, usize),
    pub remaining_oil_m3: f64,
    pub remaining_gas_gj: f64,
    pub produced_oil_m3: f64,
    pub produced_gas_gj: f64,
    pub leaked_kgc: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Account {
    /// "person", "enterprise", "bank" or "kiwisaver".
    pub kind: String,
    pub name: String,
    pub cents: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Business {
    pub name: String,
    pub staff: usize,
    pub month_income_cents: i64,
    pub month_costs_cents: i64,
    /// The last month closed, if one has.
    pub last_close: Option<mk_engine::regional::economy::enterprise::MonthClose>,
    pub payslips: usize,
    /// Wages and KiwiSaver from past paydays the business could not cover.
    pub wages_owed_cents: i64,
    /// Whether a payday is waiting for somebody to process it.
    pub pay_waiting: bool,
    /// Who processes the pay: the administration team, or the owners until
    /// there is one.
    pub pay_processed_by: Vec<String>,
}

fn account(holder: &mk_engine::regional::economy::money::Holder, cents: i64) -> Account {
    use mk_engine::regional::economy::money::Holder;
    let (kind, name) = match holder {
        Holder::Person(id) => ("person", id.clone()),
        Holder::Enterprise(name) => ("enterprise", name.clone()),
        Holder::Bank => ("bank", "The bank".to_string()),
        Holder::KiwiSaver(id) => ("kiwisaver", id.clone()),
        Holder::Escrow(id) => ("escrow", id.clone()),
    };
    Account {
        kind: kind.to_string(),
        name,
        cents,
    }
}

fn industry(life: &IslandLife) -> Industry {
    let mut out = Industry::default();
    if let Some(chain) = &life.industry {
        out.chain = !chain.fields.is_empty();
        out.fields = chain
            .fields
            .iter()
            .map(|f| Field {
                analogue: f.analogue.clone(),
                cell: f.cell,
                remaining_oil_m3: f.remaining_oil_m3(),
                remaining_gas_gj: f.remaining_gas_gj(),
                produced_oil_m3: f.produced_oil_m3,
                produced_gas_gj: f.produced_gas_gj,
                leaked_kgc: f.leaked_kgc,
            })
            .collect();
        out.products_t = mk_engine::regional::industry::refinery::PRODUCTS
            .iter()
            .zip(chain.store_t)
            .map(|(p, t)| (format!("{p:?}"), t))
            .collect();
        out.refined_m3 = chain.refined_m3;
        out.atmos_ch4_kgc = chain.atmos_ch4_kgc;
    }
    if let Some(money) = &life.money {
        let ledger = &money.ledger;
        out.money = true;
        out.accounts = ledger.balances().map(|(h, c)| account(h, c)).collect();
        out.loans = ledger
            .loans()
            .iter()
            .map(|l| account(&l.borrower, l.outstanding))
            .collect();
        out.issued_cents = ledger.issued();
        out.held_cents = ledger.total_held();
        out.money_closes = ledger.audit().is_ok();
        out.enterprises = money
            .enterprises
            .iter()
            .map(|e| Business {
                name: e.name.clone(),
                staff: e.staff.len(),
                month_income_cents: e.month_income,
                month_costs_cents: e.month_costs,
                last_close: e.closes.last().cloned(),
                payslips: e.payslips.len(),
                wages_owed_cents: e
                    .on_the_books()
                    .map(|s| s.wages_owed + s.kiwisaver_owed)
                    .sum(),
                pay_waiting: e.payroll_due_s.is_some(),
                pay_processed_by: life.payroll_processors(&e.name),
            })
            .collect();
        let mut slips: Vec<_> = money
            .enterprises
            .iter()
            .flat_map(|e| e.payslips.iter().cloned())
            .collect();
        slips.sort_by(|a, b| {
            b.period_end_s
                .cmp(&a.period_end_s)
                .then(a.person.cmp(&b.person))
        });
        slips.truncate(PAYSLIPS_SHOWN);
        out.payslips = slips;
    }
    out
}

/// How many of the latest payslips the industry page lists.
const PAYSLIPS_SHOWN: usize = 50;

fn fires(life: &IslandLife) -> Vec<Fire> {
    life.wildfires
        .burning
        .iter()
        .map(|fire| Fire {
            cell: fire.cell,
            burnt_km2: fire.burnt_km2,
            lit_at_s: fire.lit_at_s,
            lit_by_lightning: fire.lit_by_lightning,
        })
        .collect()
}

fn stocks(life: &IslandLife) -> Stocks {
    use mk_core::flux::Reservoir;
    Stocks {
        human_carbon_kg: life.materials.stock_of(Reservoir::HumanCarbon),
        material_carbon_kg: life.materials.stock_of(Reservoir::MaterialCarbon),
        material_water_kg: life.materials.stock_of(Reservoir::MaterialWater),
        audits_closed: life.audits_closed,
        food_shortfalls: life.shortfalls.food,
        water_shortfalls: life.shortfalls.water,
    }
}

/// The terrain format's constants, defined once in the shared schema so
/// the writer here and the reader in every client are the same code.
pub use mk_island_api::terrain::{
    FORMAT as ELEVATION_FORMAT, HEADER_BYTES as ELEVATION_HEADER_BYTES, MAGIC as ELEVATION_MAGIC,
};

/// The island's terrain as numbers, for a client that builds a mesh out of
/// it rather than looking at a picture of it.
///
/// `/api/map.png` is a render: a colour per cell, decided here, which is
/// the right answer for a page showing the island and the wrong one for a
/// desktop application that has to put the ground at a height. It cannot
/// recover metres from a colour ramp, and should not try.
///
/// The layout is [`mk_island_api::Terrain::encode`]'s, and so is the code
/// that writes it: this copies the engine's two grids into the shared type
/// and lets it do the encoding, because the one way a binary format goes
/// wrong is that the two ends drift.
pub fn elevation_bin(terrain: &Terrain) -> Vec<u8> {
    use mk_island::DomainLevel::Medium;
    let rows = terrain.domain.rows(Medium);
    let cols = terrain.domain.cols(Medium);
    let mut grid = mk_island_api::Terrain {
        rows,
        cols,
        cell_size_m: terrain.domain.cell_size_m(Medium) as f32,
        elevation_m: Vec::with_capacity(rows * cols),
        land: Vec::with_capacity(rows * cols),
    };
    for row in 0..rows {
        for col in 0..cols {
            grid.elevation_m
                .push(*terrain.elevation_m.get(row, col) as f32);
            grid.land.push(*terrain.land_mask.get(row, col));
        }
    }
    grid.encode()
}

/// The island's standing biomass as numbers: `/api/cover.bin`, in
/// [`mk_island_api::Cover::encode`]'s layout, for the reason
/// [`elevation_bin`] gives. Unlike the terrain this moves, so it is
/// redrawn with the vegetation picture rather than built once.
pub fn cover_bin(life: &IslandLife) -> Vec<u8> {
    use mk_island::DomainLevel::Medium;
    mk_island_api::Cover {
        rows: life.domain.rows(Medium),
        cols: life.domain.cols(Medium),
        biomass_kgc_m2: life
            .ecology
            .biomass_kgc_m2
            .data()
            .iter()
            .map(|b| *b as f32)
            .collect(),
    }
    .encode()
}

/// [`elevation_bin`] gzipped, for `Content-Encoding: gzip`.
///
/// Worth the once-at-startup cost: the island's medium grid is 1,152,000
/// cells, so the raw bytes are about 5.8 MB, and a desktop client on the
/// other side of a network pays that before it can draw anything. The
/// grid is mostly smoothly varying numbers and sea, which deflates hard.
///
/// Both forms are kept. A client that says `Accept-Encoding: identity`
/// gets the raw bytes rather than being handed gzip it did not ask for,
/// which is the one way this could break a caller that is behaving
/// correctly.
pub fn gzipped(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    match encoder.write_all(bytes).and_then(|()| encoder.finish()) {
        Ok(compressed) => compressed,
        Err(err) => {
            eprintln!("warning: gzip encoding failed unexpectedly: {err}");
            Vec::new()
        }
    }
}
/// What `id` wants from their work, and how good they are at it.
fn vocation(life: &mk_engine::regional::life::IslandLife, id: &str) -> mk_island_api::Vocation {
    fn strongest<T: std::fmt::Debug>(
        all: impl IntoIterator<Item = (T, f64)>,
    ) -> Vec<(String, f64)> {
        let mut all: Vec<(String, f64)> = all
            .into_iter()
            .map(|(what, how_much)| (format!("{what:?}"), how_much))
            .collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        all
    }
    let will = life.what_they_want(id);
    mk_island_api::Vocation {
        works_at: life
            .money
            .iter()
            .flat_map(|m| &m.enterprises)
            .filter(|e| e.staff.iter().any(|s| s.person == id))
            .map(|e| e.name.clone())
            .collect(),
        callings: strongest(will.callings),
        liking: strongest(will.liking),
        pace: strongest(life.how_good_they_are(id)),
    }
}
