//! Shared canonical society: money, escrowed jobs, land parcels, material
//! ownership & trading, enterprises, and gateway ledger reconciliation
//! (Hybrid Civilisation Gate 4).
//!
//! All monetary movements execute through [`IslandEconomy`] / [`MoneyLedger`],
//! all material ownership partitions [`MaterialLedger`] without double counting
//! or synthetic resource creation, and all land parcels reference canonical
//! medium-grid cells.

use std::collections::{BTreeMap, BTreeSet};

use mk_core::human::HumanStatus;
use mk_island::{DomainLevel, IslandDomain};
use serde::{Deserialize, Serialize};

use super::apprentices::Profession;
use super::choice::{EnterpriseJob, JobDecision, Work};
use super::economy::enterprise::{Employee, Enterprise, EnterpriseError, PayReference, Payslip};
use super::economy::island::{IslandEconomy, IslandEconomyError};
use super::economy::money::{Cents, Holder, MoneyError};
use super::embodiment::{
    valid_identifier, CognitionProvider, EmbodimentError, MINIMUM_ADULT_CONSENT_AGE_YEARS,
};
use super::geophysics::RegionalGeophysics;
use super::housing::TownHousing;
use super::life::{IslandLife, IslandLifeError, WORK_DONE};
use super::materials::{Material, MaterialLedger, ALL_MATERIALS};
use super::town;
use crate::humans::feelings;
use crate::humans::genetics::GeneticsSnapshot;
use crate::humans::HumanSystem;

/// Ordinary hours in a fortnight, for weighing an offered wage.
pub(super) const FORTNIGHT_HOURS: f64 = 80.0;
/// How much of a day's effort desk work takes, 0 to 1. A modelling choice.
const DESK_EFFORT: f64 = 0.2;
/// How far somebody likes their work before they put off a holiday from it.
const LIKES_IT: f64 = 0.3;

/// How much of a day's effort work out of doors takes, 0 to 1. A choice.
const OUTDOOR_EFFORT: f64 = 0.6;

/// How much of a day's effort cooking and cleaning take, 0 to 1. A choice.
const HOUSEWORK_EFFORT: f64 = 0.4;

/// The kind of work a post at `enterprise` is, and the effort it takes.
fn work_at(enterprise: &str, admin: bool) -> (Work, f64) {
    match enterprise {
        _ if admin => (Work::ServeTown, DESK_EFFORT),
        town::ESTATE_FARM => (Work::Farm, OUTDOOR_EFFORT),
        town::ESTATE_HOUSE => (Work::Cook, HOUSEWORK_EFFORT),
        town::FISHERY => (Work::Fish, OUTDOOR_EFFORT),
        town::FORESTRY => (Work::Fell, OUTDOOR_EFFORT),
        _ => (Work::ServeTown, DESK_EFFORT),
    }
}

/// Whether they are on holiday until payday, with their hours all booked.
pub(super) fn is_away(staff: &Employee) -> bool {
    staff.leave_hours_unpaid > 0.0
        && staff.hours_unpaid + staff.leave_hours_unpaid >= FORTNIGHT_HOURS
}

/// Parcel registration fee (cents NZD) paid to `Holder::Bank` on land claim.
pub const PARCEL_CLAIM_FEE_CENTS: Cents = 20_000;

/// Maximum length for offer, job, enterprise, and reconciliation identifiers.
pub const MAX_SOCIETY_ID_LEN: usize = 128;

fn is_founder(id: &str) -> bool {
    matches!(id, "Gem-D" | "Gem-K")
}

/// An owned medium-grid land parcel outside the founders' estate and town.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LandParcel {
    pub cell: (usize, usize),
    pub owner_id: String,
    pub acquired_tick: u64,
    pub structure_ids: Vec<u64>,
}

/// Open sale listing for an owned land parcel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LandListing {
    pub offer_id: String,
    pub cell: (usize, usize),
    pub seller_id: String,
    pub price_cents: Cents,
    pub listed_tick: u64,
}

/// Open sale listing for escrowed physical material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialListing {
    pub offer_id: String,
    pub seller_id: String,
    pub material: Material,
    pub kg: f64,
    pub price_cents: Cents,
    pub listed_tick: u64,
}

/// Escrowed job contract between an employer and a worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobContract {
    pub job_id: String,
    pub employer_id: String,
    pub worker_id: Option<String>,
    pub reward_cents: Cents,
    pub description: String,
    pub posted_tick: u64,
    pub settled_tick: Option<u64>,
    pub cancelled: bool,
}

/// Employment offer at a canonical [`Enterprise`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmploymentOffer {
    pub offer_id: String,
    pub enterprise: String,
    pub employer_id: String,
    pub candidate_id: String,
    pub hourly_cents: Cents,
    /// Whether the job is on the administration team.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub admin: bool,
    pub offered_tick: u64,
    pub accepted: bool,
}

/// Frozen estate snapshot recorded on death so deceased wealth, parcels, and
/// materials are never silently transferred to another returning body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeceasedEstateHold {
    pub deceased_id: String,
    pub died_at_tick: u64,
    pub frozen_balance_cents: Cents,
    pub frozen_parcels: Vec<(usize, usize)>,
    pub frozen_materials: BTreeMap<Material, f64>,
}

/// Shared economic, property, trade, and employment actions available to both
/// `CognitionProvider::Native` and `CognitionProvider::External` inhabitants.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SocietyAction {
    TransferMoney {
        to_inhabitant_id: String,
        cents: Cents,
        memo: String,
    },
    ClaimLandParcel {
        row: usize,
        col: usize,
    },
    ListLandParcel {
        offer_id: String,
        row: usize,
        col: usize,
        price_cents: Cents,
    },
    BuyLandParcel {
        offer_id: String,
    },
    CancelLandListing {
        offer_id: String,
    },
    ListMaterialOffer {
        offer_id: String,
        material: Material,
        kg: f64,
        price_cents: Cents,
    },
    AcceptMaterialOffer {
        offer_id: String,
    },
    CancelMaterialOffer {
        offer_id: String,
    },
    PostJobContract {
        job_id: String,
        reward_cents: Cents,
        description: String,
    },
    ClaimJobContract {
        job_id: String,
    },
    SettleJobContract {
        job_id: String,
    },
    CancelJobContract {
        job_id: String,
    },
    RegisterEnterprise {
        name: String,
        initial_capital_cents: Cents,
    },
    OfferEmployment {
        offer_id: String,
        enterprise: String,
        candidate_id: String,
        hourly_cents: Cents,
        /// On the administration team, which processes the pay.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        admin: bool,
    },
    AcceptEmployment {
        offer_id: String,
    },
}

impl SocietyAction {
    fn label(&self) -> &'static str {
        match self {
            Self::TransferMoney { .. } => "TransferMoney",
            Self::ClaimLandParcel { .. } => "ClaimLandParcel",
            Self::ListLandParcel { .. } => "ListLandParcel",
            Self::BuyLandParcel { .. } => "BuyLandParcel",
            Self::CancelLandListing { .. } => "CancelLandListing",
            Self::ListMaterialOffer { .. } => "ListMaterialOffer",
            Self::AcceptMaterialOffer { .. } => "AcceptMaterialOffer",
            Self::CancelMaterialOffer { .. } => "CancelMaterialOffer",
            Self::PostJobContract { .. } => "PostJobContract",
            Self::ClaimJobContract { .. } => "ClaimJobContract",
            Self::SettleJobContract { .. } => "SettleJobContract",
            Self::CancelJobContract { .. } => "CancelJobContract",
            Self::RegisterEnterprise { .. } => "RegisterEnterprise",
            Self::OfferEmployment { .. } => "OfferEmployment",
            Self::AcceptEmployment { .. } => "AcceptEmployment",
        }
    }
}

/// Command submitting a society action for a native inhabitant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativeSocietyCommand {
    pub inhabitant_id: String,
    pub action: SocietyAction,
}

/// Command submitting a society action for an authenticated external embodiment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExternalSocietyCommand {
    pub account_id: String,
    pub command_id: String,
    pub action: SocietyAction,
}

/// Outcome returned when a society action succeeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocietyActionOutcome {
    pub inhabitant_id: String,
    pub action_label: String,
    pub detail: String,
}

/// Reconciled citizen balance imported from a gateway SQLite ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciledCitizenBalance {
    pub account_id: String,
    pub inhabitant_id: String,
    pub balance_cents: Cents,
}

/// Reconciled open escrowed job imported from a gateway SQLite ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciledJobContract {
    pub job_id: String,
    pub employer_inhabitant_id: String,
    pub worker_inhabitant_id: Option<String>,
    pub reward_cents: Cents,
}

/// Reconciled owned medium-grid land parcel imported from a gateway SQLite ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciledParcelClaim {
    pub row: usize,
    pub col: usize,
    pub owner_inhabitant_id: String,
}

/// Atomic import payload reconciling the prototype gateway ledger into `IslandLife`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayReconciliationImport {
    pub reconciliation_id: String,
    pub citizens: Vec<ReconciledCitizenBalance>,
    pub open_jobs: Vec<ReconciledJobContract>,
    pub parcels: Vec<ReconciledParcelClaim>,
}

/// Summary of an applied gateway reconciliation import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciliationReport {
    pub reconciliation_id: String,
    pub citizens_imported: usize,
    pub jobs_imported: usize,
    pub parcels_imported: usize,
    pub total_cents_imported: Cents,
}

/// Errors returned by shared society operations and conservation audits.
#[derive(Debug)]
pub enum SocietyError {
    Embodiment(EmbodimentError),
    NotNativeInhabitant(String),
    UnknownInhabitant(String),
    InhabitantDeceased(String),
    MinorContractForbidden {
        inhabitant_id: String,
        age_years: f64,
        minimum_years: f64,
        action: String,
    },
    EconomyNotOpened,
    /// Nobody free in the town wanted the job offered at this business.
    NobodyTookTheJob(String),
    Money(MoneyError),
    Enterprise(EnterpriseError),
    InvalidIdentifier(String),
    InvalidAmount(String),
    SelfActionForbidden,
    NotAtCell {
        row: usize,
        col: usize,
    },
    InvalidCell {
        row: usize,
        col: usize,
    },
    SeaNotClaimable {
        row: usize,
        col: usize,
    },
    ProtectedEstateOrTown {
        row: usize,
        col: usize,
    },
    ParcelAlreadyOwned {
        row: usize,
        col: usize,
        owner: String,
    },
    UnknownParcel {
        row: usize,
        col: usize,
    },
    NotParcelOwner {
        row: usize,
        col: usize,
    },
    ParcelListed {
        row: usize,
        col: usize,
    },
    DuplicateOffer(String),
    UnknownOffer(String),
    NotOfferOwner(String),
    InsufficientMaterial {
        material: Material,
        needed_kg: f64,
        available_kg: f64,
    },
    DuplicateJob(String),
    UnknownJob(String),
    NotJobEmployer(String),
    JobStateInvalid(String),
    DuplicateEnterprise(String),
    UnknownEnterprise(String),
    NotEnterpriseOwner(String),
    NotOfferCandidate(String),
    DuplicateReconciliation(String),
    ConservationViolation(String),
    InvalidSnapshot(String),
}

impl std::fmt::Display for SocietyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NobodyTookTheJob(name) => write!(
                f,
                "nobody free in the town took the administrator's job at '{name}'"
            ),
            Self::Embodiment(e) => write!(f, "{e}"),
            Self::NotNativeInhabitant(id) => {
                write!(f, "inhabitant '{id}' is externally controlled, not native")
            }
            Self::UnknownInhabitant(id) => write!(f, "unknown inhabitant '{id}'"),
            Self::InhabitantDeceased(id) => write!(f, "inhabitant '{id}' is not alive"),
            Self::MinorContractForbidden {
                inhabitant_id,
                age_years,
                minimum_years,
                action,
            } => write!(
                f,
                "inhabitant '{inhabitant_id}' (age {age_years:.2}) is under adult contract age {minimum_years:.2} for {action}"
            ),
            Self::EconomyNotOpened => write!(f, "island economy has not been opened"),
            Self::Money(e) => write!(f, "{e}"),
            Self::Enterprise(e) => write!(f, "{e:?}"),
            Self::InvalidIdentifier(why) => write!(f, "invalid identifier: {why}"),
            Self::InvalidAmount(why) => write!(f, "invalid amount: {why}"),
            Self::SelfActionForbidden => write!(f, "cannot target self for this action"),
            Self::NotAtCell { row, col } => {
                write!(f, "actor must stand on cell ({row}, {col}) to claim it")
            }
            Self::InvalidCell { row, col } => {
                write!(f, "cell ({row}, {col}) is outside island bounds")
            }
            Self::SeaNotClaimable { row, col } => {
                write!(f, "sea cell ({row}, {col}) cannot be claimed")
            }
            Self::ProtectedEstateOrTown { row, col } => {
                write!(
                    f,
                    "protected estate or town cell ({row}, {col}) cannot be claimed"
                )
            }
            Self::ParcelAlreadyOwned { row, col, owner } => {
                write!(f, "parcel ({row}, {col}) is already owned by '{owner}'")
            }
            Self::UnknownParcel { row, col } => write!(f, "parcel ({row}, {col}) is not owned"),
            Self::NotParcelOwner { row, col } => {
                write!(f, "actor does not own parcel ({row}, {col})")
            }
            Self::ParcelListed { row, col } => {
                write!(f, "parcel ({row}, {col}) already has an active listing")
            }
            Self::DuplicateOffer(id) => write!(f, "offer '{id}' already exists"),
            Self::UnknownOffer(id) => write!(f, "unknown offer '{id}'"),
            Self::NotOfferOwner(id) => write!(f, "actor does not own offer '{id}'"),
            Self::InsufficientMaterial {
                material,
                needed_kg,
                available_kg,
            } => write!(
                f,
                "insufficient {material:?}: need {needed_kg:.2} kg, have {available_kg:.2} kg"
            ),
            Self::DuplicateJob(id) => write!(f, "job '{id}' already exists"),
            Self::UnknownJob(id) => write!(f, "unknown job '{id}'"),
            Self::NotJobEmployer(id) => write!(f, "actor is not the employer of job '{id}'"),
            Self::JobStateInvalid(why) => write!(f, "invalid job state: {why}"),
            Self::DuplicateEnterprise(name) => write!(f, "enterprise '{name}' already exists"),
            Self::UnknownEnterprise(name) => write!(f, "unknown enterprise '{name}'"),
            Self::NotEnterpriseOwner(name) => {
                write!(f, "actor is not a shareholder of enterprise '{name}'")
            }
            Self::NotOfferCandidate(id) => {
                write!(f, "actor is not the candidate for employment offer '{id}'")
            }
            Self::DuplicateReconciliation(id) => {
                write!(f, "reconciliation '{id}' has already been applied")
            }
            Self::ConservationViolation(why) => write!(f, "society conservation violation: {why}"),
            Self::InvalidSnapshot(why) => write!(f, "corrupt society snapshot: {why}"),
        }
    }
}

impl std::error::Error for SocietyError {}

impl From<EmbodimentError> for SocietyError {
    fn from(e: EmbodimentError) -> Self {
        Self::Embodiment(e)
    }
}

impl From<MoneyError> for SocietyError {
    fn from(e: MoneyError) -> Self {
        Self::Money(e)
    }
}

impl From<EnterpriseError> for SocietyError {
    fn from(e: EnterpriseError) -> Self {
        Self::Enterprise(e)
    }
}

impl From<IslandEconomyError> for SocietyError {
    fn from(e: IslandEconomyError) -> Self {
        match e {
            IslandEconomyError::Money(m) => Self::Money(m),
            IslandEconomyError::Enterprise(ent) => Self::Enterprise(ent),
            IslandEconomyError::UnknownEnterprise(name) => Self::UnknownEnterprise(name),
        }
    }
}

mod parcel_map_serde {
    use super::LandParcel;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S>(
        map: &BTreeMap<(usize, usize), LandParcel>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let entries: Vec<&LandParcel> = map.values().collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<BTreeMap<(usize, usize), LandParcel>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries = Vec::<LandParcel>::deserialize(deserializer)?;
        Ok(entries.into_iter().map(|p| (p.cell, p)).collect())
    }
}

/// Authoritative shared society state: per-inhabitant material holdings,
/// escrowed trades, land parcels, job contracts, employment offers, frozen
/// deceased estates, and reconciliation idempotency log.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SocietyState {
    pub holdings: BTreeMap<String, BTreeMap<Material, f64>>,
    pub material_offers: BTreeMap<String, MaterialListing>,
    #[serde(with = "parcel_map_serde")]
    pub parcels: BTreeMap<(usize, usize), LandParcel>,
    pub land_offers: BTreeMap<String, LandListing>,
    pub jobs: BTreeMap<String, JobContract>,
    pub employment_offers: BTreeMap<String, EmploymentOffer>,
    pub estates: BTreeMap<String, DeceasedEstateHold>,
    pub applied_reconciliations: BTreeSet<String>,
}

impl SocietyState {
    pub fn is_empty(&self) -> bool {
        self.holdings.is_empty()
            && self.material_offers.is_empty()
            && self.parcels.is_empty()
            && self.land_offers.is_empty()
            && self.jobs.is_empty()
            && self.employment_offers.is_empty()
            && self.estates.is_empty()
            && self.applied_reconciliations.is_empty()
    }

    pub fn holding(&self, owner: &str, material: Material) -> f64 {
        self.holdings
            .get(owner)
            .and_then(|map| map.get(&material))
            .copied()
            .unwrap_or(0.0)
    }

    /// Total kg of `material` attributed to inhabitants and open trade offers.
    pub fn total_attributed_kg(&self, material: Material) -> f64 {
        let held: f64 = self
            .holdings
            .values()
            .filter_map(|map| map.get(&material))
            .sum();
        let listed: f64 = self
            .material_offers
            .values()
            .filter(|o| o.material == material)
            .map(|o| o.kg)
            .sum();
        held + listed
    }

    pub fn credit_holding(&mut self, owner: &str, material: Material, kg: f64) {
        if !kg.is_finite() || kg <= 0.0 {
            return;
        }
        let map = self.holdings.entry(owner.to_string()).or_default();
        let entry = map.entry(material).or_insert(0.0);
        *entry += kg;
    }

    pub fn debit_holding(
        &mut self,
        owner: &str,
        material: Material,
        kg: f64,
    ) -> Result<(), SocietyError> {
        if !kg.is_finite() || kg < 0.0 {
            return Err(SocietyError::InvalidAmount(
                "material amount must be finite and non-negative".to_string(),
            ));
        }
        if kg == 0.0 {
            return Ok(());
        }
        let have = self.holding(owner, material);
        if have + 1e-9 < kg {
            return Err(SocietyError::InsufficientMaterial {
                material,
                needed_kg: kg,
                available_kg: have,
            });
        }
        let remaining = (have - kg).max(0.0);
        if let Some(map) = self.holdings.get_mut(owner) {
            if remaining <= 1e-12 {
                map.remove(&material);
                if map.is_empty() {
                    self.holdings.remove(owner);
                }
            } else {
                map.insert(material, remaining);
            }
        }
        Ok(())
    }

    /// Everybody who holds `material` loses `fraction` of it. Returns how much
    /// went in all (kg).
    pub fn lose_share_of_holdings(&mut self, material: Material, fraction: f64) -> f64 {
        let mut gone_kg = 0.0;
        for kg in self
            .holdings
            .values_mut()
            .filter_map(|m| m.get_mut(&material))
        {
            let gone = *kg * fraction.clamp(0.0, 1.0);
            *kg -= gone;
            gone_kg += gone;
        }
        gone_kg
    }

    /// Freeze a deceased inhabitant's balance, parcels, and attributed materials
    /// in place so no assets are silently transferred to another body.
    pub fn freeze_estate_on_death(
        &mut self,
        deceased_id: &str,
        tick: u64,
        money: Option<&IslandEconomy>,
    ) {
        if self.estates.contains_key(deceased_id) {
            return;
        }
        let cancelled_materials: Vec<(String, Material, f64)> = self
            .material_offers
            .iter()
            .filter(|(_, o)| o.seller_id == deceased_id)
            .map(|(id, o)| (id.clone(), o.material, o.kg))
            .collect();
        for (id, material, kg) in cancelled_materials {
            self.material_offers.remove(&id);
            self.credit_holding(deceased_id, material, kg);
        }
        let cancelled_land: Vec<String> = self
            .land_offers
            .iter()
            .filter(|(_, o)| o.seller_id == deceased_id)
            .map(|(id, _)| id.clone())
            .collect();
        for id in cancelled_land {
            self.land_offers.remove(&id);
        }

        let frozen_balance_cents = money
            .map(|m| m.ledger.balance(&Holder::Person(deceased_id.to_string())))
            .unwrap_or(0);
        let frozen_parcels: Vec<(usize, usize)> = self
            .parcels
            .iter()
            .filter(|(_, p)| p.owner_id == deceased_id)
            .map(|(cell, _)| *cell)
            .collect();
        let frozen_materials = self.holdings.get(deceased_id).cloned().unwrap_or_default();

        // Wages still due will be paid into the estate at the next payday.
        let wages_due = money.is_some_and(|m| m.owes_wages(deceased_id));
        let owns_a_share = money.is_some_and(|m| m.owns_a_share(deceased_id));
        if frozen_balance_cents != 0
            || wages_due
            || owns_a_share
            || !frozen_parcels.is_empty()
            || !frozen_materials.is_empty()
        {
            self.estates.insert(
                deceased_id.to_string(),
                DeceasedEstateHold {
                    deceased_id: deceased_id.to_string(),
                    died_at_tick: tick,
                    frozen_balance_cents,
                    frozen_parcels,
                    frozen_materials,
                },
            );
        }
    }

    pub(crate) fn validate(
        &self,
        humans: &HumanSystem,
        materials: &MaterialLedger,
        money: Option<&IslandEconomy>,
        housing: Option<&TownHousing>,
        domain: &IslandDomain,
        geophysics: &RegionalGeophysics,
    ) -> Result<(), SocietyError> {
        // A person, a business, or a home with its firewood.
        let is_a_home = |owner: &str| {
            housing.is_some_and(|town| town.homes.iter().any(|h| h.household == owner))
        };
        for (owner, map) in &self.holdings {
            if humans.registry.get_human(owner).is_none()
                && !is_a_home(owner)
                && money.is_none_or(|m| m.enterprise(owner).is_none())
            {
                return Err(SocietyError::InvalidSnapshot(format!(
                    "holding owner '{owner}' missing from human registry"
                )));
            }
            for (m, kg) in map {
                if !kg.is_finite() || *kg < 0.0 {
                    return Err(SocietyError::InvalidSnapshot(format!(
                        "invalid holding {m:?} for '{owner}'"
                    )));
                }
            }
        }
        for (id, offer) in &self.material_offers {
            if id != &offer.offer_id
                || !offer.kg.is_finite()
                || offer.kg <= 0.0
                || offer.price_cents <= 0
            {
                return Err(SocietyError::InvalidSnapshot(format!(
                    "invalid material offer '{id}'"
                )));
            }
        }
        for m in ALL_MATERIALS {
            let attributed = self.total_attributed_kg(m);
            let stock = materials.stock_kg(m);
            if attributed > stock + 1e-9 {
                return Err(SocietyError::ConservationViolation(format!(
                    "{m:?} attributed {attributed} kg exceeds ledger stock {stock} kg"
                )));
            }
        }

        let rows = domain.rows(DomainLevel::Medium);
        let cols = domain.cols(DomainLevel::Medium);
        for (cell, parcel) in &self.parcels {
            if *cell != parcel.cell || cell.0 >= rows || cell.1 >= cols {
                return Err(SocietyError::InvalidSnapshot(format!(
                    "invalid parcel coordinates {cell:?}"
                )));
            }
            if !*geophysics.land_mask.get(cell.0, cell.1) {
                return Err(SocietyError::InvalidSnapshot(format!(
                    "parcel {cell:?} is on sea"
                )));
            }
            if humans.registry.get_human(&parcel.owner_id).is_none() {
                return Err(SocietyError::InvalidSnapshot(format!(
                    "parcel owner '{}' missing from human registry",
                    parcel.owner_id
                )));
            }
        }
        for (id, listing) in &self.land_offers {
            if id != &listing.offer_id || listing.price_cents <= 0 {
                return Err(SocietyError::InvalidSnapshot(format!(
                    "invalid land listing '{id}'"
                )));
            }
            let Some(parcel) = self.parcels.get(&listing.cell) else {
                return Err(SocietyError::InvalidSnapshot(format!(
                    "land listing '{id}' references unowned parcel {:?}",
                    listing.cell
                )));
            };
            if parcel.owner_id != listing.seller_id {
                return Err(SocietyError::InvalidSnapshot(format!(
                    "land listing '{id}' seller '{}' does not own parcel",
                    listing.seller_id
                )));
            }
        }

        if let Some(economy) = money {
            economy.ledger.audit()?;
            for (job_id, job) in &self.jobs {
                if job_id != &job.job_id || job.reward_cents <= 0 {
                    return Err(SocietyError::InvalidSnapshot(format!(
                        "invalid job '{job_id}'"
                    )));
                }
                if !job.cancelled && job.settled_tick.is_none() {
                    let escrow = economy
                        .ledger
                        .balance(&Holder::Escrow(format!("job:{job_id}")));
                    if escrow != job.reward_cents {
                        return Err(SocietyError::ConservationViolation(format!(
                            "job '{job_id}' escrow {escrow} != reward {}",
                            job.reward_cents
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}

fn validate_society_id(id: &str, label: &str) -> Result<(), SocietyError> {
    if !valid_identifier(id, MAX_SOCIETY_ID_LEN) {
        return Err(SocietyError::InvalidIdentifier(format!(
            "{label} must be 1..={MAX_SOCIETY_ID_LEN} ASCII alphanumeric, '-' or '_' characters"
        )));
    }
    Ok(())
}

impl IslandLife {
    /// Verify that `MoneyLedger`, open job escrows, and `MaterialLedger`
    /// ownership attributions conserve every cent and kilogram.
    pub fn audit_society(&self) -> Result<(), SocietyError> {
        if let Some(economy) = &self.money {
            economy.ledger.audit()?;
            for (job_id, job) in &self.society.jobs {
                if !job.cancelled && job.settled_tick.is_none() {
                    let escrow = economy
                        .ledger
                        .balance(&Holder::Escrow(format!("job:{job_id}")));
                    if escrow != job.reward_cents {
                        return Err(SocietyError::ConservationViolation(format!(
                            "open job '{job_id}' escrow {escrow} != reward {}",
                            job.reward_cents
                        )));
                    }
                }
            }
        }
        for m in ALL_MATERIALS {
            let attributed = self.society.total_attributed_kg(m);
            let stock = self.materials.stock_kg(m);
            if attributed > stock + 1e-9 {
                return Err(SocietyError::ConservationViolation(format!(
                    "{m:?} attributed {attributed} kg exceeds ledger stock {stock} kg"
                )));
            }
        }
        Ok(())
    }

    /// Physical material available for `inhabitant_id` to consume, build with,
    /// or list for trade. Founders can also draw from unattributed estate stock.
    pub fn available_material_for(&self, inhabitant_id: &str, material: Material) -> f64 {
        let owned = self.society.holding(inhabitant_id, material);
        if is_founder(inhabitant_id) {
            let unattributed = (self.materials.stock_kg(material)
                - self.society.total_attributed_kg(material))
            .max(0.0);
            owned + unattributed
        } else {
            owned
        }
    }

    /// Debit `kg` of `material` from `inhabitant_id`'s attributed holdings
    /// first (for founders, any remainder comes from unattributed estate stock).
    pub(super) fn consume_actor_material_attribution(
        &mut self,
        inhabitant_id: &str,
        material: Material,
        kg: f64,
    ) {
        if !kg.is_finite() || kg <= 0.0 {
            return;
        }
        let owned = self.society.holding(inhabitant_id, material);
        let from_owned = kg.min(owned);
        if from_owned > 0.0 {
            let _ = self
                .society
                .debit_holding(inhabitant_id, material, from_owned);
        }
    }

    /// Submit a society action for an autonomous native inhabitant.
    pub fn submit_native_society_action(
        &mut self,
        cmd: NativeSocietyCommand,
    ) -> Result<SocietyActionOutcome, SocietyError> {
        if !matches!(
            self.cognition_provider(&cmd.inhabitant_id),
            CognitionProvider::Native
        ) {
            return Err(SocietyError::NotNativeInhabitant(cmd.inhabitant_id));
        }
        self.apply_society_action(&cmd.inhabitant_id, cmd.action)
    }

    /// Submit a society action for an authenticated external embodiment.
    pub fn submit_external_society_action(
        &mut self,
        cmd: ExternalSocietyCommand,
    ) -> Result<SocietyActionOutcome, SocietyError> {
        let inhabitant_id = self.embodiments.check_external_command_eligibility(
            &cmd.account_id,
            &cmd.command_id,
            &self.humans,
        )?;
        let outcome = self.apply_society_action(&inhabitant_id, cmd.action)?;
        self.embodiments
            .record_external_command_id(&cmd.account_id, cmd.command_id);
        Ok(outcome)
    }

    fn require_living_inhabitant(&self, id: &str) -> Result<(), SocietyError> {
        let human = self
            .humans
            .registry
            .get_human(id)
            .ok_or_else(|| SocietyError::UnknownInhabitant(id.to_string()))?;
        if !matches!(human.profile.status, HumanStatus::Alive) {
            return Err(SocietyError::InhabitantDeceased(id.to_string()));
        }
        Ok(())
    }

    fn require_adult_for_contract(&self, id: &str, action: &str) -> Result<(), SocietyError> {
        let human = self
            .humans
            .registry
            .get_human(id)
            .ok_or_else(|| SocietyError::UnknownInhabitant(id.to_string()))?;
        if !matches!(human.profile.status, HumanStatus::Alive) {
            return Err(SocietyError::InhabitantDeceased(id.to_string()));
        }
        let age_years = human.development.age_years;
        if !age_years.is_finite() || age_years < MINIMUM_ADULT_CONSENT_AGE_YEARS {
            return Err(SocietyError::MinorContractForbidden {
                inhabitant_id: id.to_string(),
                age_years,
                minimum_years: MINIMUM_ADULT_CONSENT_AGE_YEARS,
                action: action.to_string(),
            });
        }
        Ok(())
    }

    fn apply_society_action(
        &mut self,
        actor_id: &str,
        action: SocietyAction,
    ) -> Result<SocietyActionOutcome, SocietyError> {
        self.require_living_inhabitant(actor_id)?;
        let label = action.label().to_string();
        self.require_adult_for_contract(actor_id, &label)?;
        let tick = self.tick;
        let now_s = self.sim_time_s;
        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );

        let detail = match action {
            SocietyAction::TransferMoney {
                to_inhabitant_id,
                cents,
                memo,
            } => {
                if to_inhabitant_id == actor_id {
                    return Err(SocietyError::SelfActionForbidden);
                }
                self.require_living_inhabitant(&to_inhabitant_id)?;
                if cents <= 0 {
                    return Err(SocietyError::InvalidAmount(
                        "transfer cents must be positive".to_string(),
                    ));
                }
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                economy.ledger.transfer(
                    now_s,
                    &Holder::Person(actor_id.to_string()),
                    &Holder::Person(to_inhabitant_id.clone()),
                    cents,
                    &memo,
                )?;
                format!("transferred {cents}c to {to_inhabitant_id}")
            }
            SocietyAction::ClaimLandParcel { row, col } => {
                if row >= rows || col >= cols {
                    return Err(SocietyError::InvalidCell { row, col });
                }
                if !*self.physical.geophysics.land_mask.get(row, col) {
                    return Err(SocietyError::SeaNotClaimable { row, col });
                }
                if self.on_estate_land((row, col)) || self.town_cell == Some((row, col)) {
                    return Err(SocietyError::ProtectedEstateOrTown { row, col });
                }
                let stands = self.standing_cell(actor_id, rows, cols);
                if stands != (row, col) {
                    return Err(SocietyError::NotAtCell { row, col });
                }
                if let Some(existing) = self.society.parcels.get(&(row, col)) {
                    return Err(SocietyError::ParcelAlreadyOwned {
                        row,
                        col,
                        owner: existing.owner_id.clone(),
                    });
                }
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                economy.ledger.transfer(
                    now_s,
                    &Holder::Person(actor_id.to_string()),
                    &Holder::Bank,
                    PARCEL_CLAIM_FEE_CENTS,
                    &format!("parcel claim ({row},{col})"),
                )?;
                self.society.parcels.insert(
                    (row, col),
                    LandParcel {
                        cell: (row, col),
                        owner_id: actor_id.to_string(),
                        acquired_tick: tick,
                        structure_ids: Vec::new(),
                    },
                );
                format!("claimed parcel ({row},{col}) for {PARCEL_CLAIM_FEE_CENTS}c")
            }
            SocietyAction::ListLandParcel {
                offer_id,
                row,
                col,
                price_cents,
            } => {
                validate_society_id(&offer_id, "offer_id")?;
                if price_cents <= 0 {
                    return Err(SocietyError::InvalidAmount(
                        "price_cents must be positive".to_string(),
                    ));
                }
                if self.society.land_offers.contains_key(&offer_id) {
                    return Err(SocietyError::DuplicateOffer(offer_id));
                }
                let parcel = self
                    .society
                    .parcels
                    .get(&(row, col))
                    .ok_or(SocietyError::UnknownParcel { row, col })?;
                if parcel.owner_id != actor_id {
                    return Err(SocietyError::NotParcelOwner { row, col });
                }
                if self
                    .society
                    .land_offers
                    .values()
                    .any(|o| o.cell == (row, col))
                {
                    return Err(SocietyError::ParcelListed { row, col });
                }
                self.society.land_offers.insert(
                    offer_id.clone(),
                    LandListing {
                        offer_id: offer_id.clone(),
                        cell: (row, col),
                        seller_id: actor_id.to_string(),
                        price_cents,
                        listed_tick: tick,
                    },
                );
                format!("listed parcel ({row},{col}) as {offer_id} for {price_cents}c")
            }
            SocietyAction::BuyLandParcel { offer_id } => {
                validate_society_id(&offer_id, "offer_id")?;
                let listing = self
                    .society
                    .land_offers
                    .get(&offer_id)
                    .ok_or_else(|| SocietyError::UnknownOffer(offer_id.clone()))?
                    .clone();
                if listing.seller_id == actor_id {
                    return Err(SocietyError::SelfActionForbidden);
                }
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                economy.ledger.transfer(
                    now_s,
                    &Holder::Person(actor_id.to_string()),
                    &Holder::Person(listing.seller_id.clone()),
                    listing.price_cents,
                    &format!("parcel purchase {offer_id}"),
                )?;
                self.society.land_offers.remove(&offer_id);
                if let Some(parcel) = self.society.parcels.get_mut(&listing.cell) {
                    parcel.owner_id = actor_id.to_string();
                }
                format!(
                    "bought parcel {:?} from {} for {}c",
                    listing.cell, listing.seller_id, listing.price_cents
                )
            }
            SocietyAction::CancelLandListing { offer_id } => {
                validate_society_id(&offer_id, "offer_id")?;
                let listing = self
                    .society
                    .land_offers
                    .get(&offer_id)
                    .ok_or_else(|| SocietyError::UnknownOffer(offer_id.clone()))?;
                if listing.seller_id != actor_id {
                    return Err(SocietyError::NotOfferOwner(offer_id));
                }
                self.society.land_offers.remove(&offer_id);
                format!("cancelled land listing {offer_id}")
            }
            SocietyAction::ListMaterialOffer {
                offer_id,
                material,
                kg,
                price_cents,
            } => {
                validate_society_id(&offer_id, "offer_id")?;
                if !kg.is_finite() || kg <= 0.0 {
                    return Err(SocietyError::InvalidAmount(
                        "kg must be finite and positive".to_string(),
                    ));
                }
                if price_cents <= 0 {
                    return Err(SocietyError::InvalidAmount(
                        "price_cents must be positive".to_string(),
                    ));
                }
                if self.society.material_offers.contains_key(&offer_id) {
                    return Err(SocietyError::DuplicateOffer(offer_id));
                }
                let reserved = if material == Material::Wood {
                    self.actions.reserved_wood_for(actor_id)
                } else {
                    0.0
                };
                let avail = (self.available_material_for(actor_id, material) - reserved).max(0.0);
                if avail + 1e-9 < kg {
                    return Err(SocietyError::InsufficientMaterial {
                        material,
                        needed_kg: kg,
                        available_kg: avail,
                    });
                }
                self.consume_actor_material_attribution(actor_id, material, kg);
                self.society.material_offers.insert(
                    offer_id.clone(),
                    MaterialListing {
                        offer_id: offer_id.clone(),
                        seller_id: actor_id.to_string(),
                        material,
                        kg,
                        price_cents,
                        listed_tick: tick,
                    },
                );
                format!("listed {kg:.2} kg {material:?} as {offer_id} for {price_cents}c")
            }
            SocietyAction::AcceptMaterialOffer { offer_id } => {
                validate_society_id(&offer_id, "offer_id")?;
                let listing = self
                    .society
                    .material_offers
                    .get(&offer_id)
                    .ok_or_else(|| SocietyError::UnknownOffer(offer_id.clone()))?
                    .clone();
                if listing.seller_id == actor_id {
                    return Err(SocietyError::SelfActionForbidden);
                }
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                economy.ledger.transfer(
                    now_s,
                    &Holder::Person(actor_id.to_string()),
                    &Holder::Person(listing.seller_id.clone()),
                    listing.price_cents,
                    &format!("material purchase {offer_id}"),
                )?;
                self.society.material_offers.remove(&offer_id);
                self.society
                    .credit_holding(actor_id, listing.material, listing.kg);
                format!(
                    "bought {:.2} kg {:?} from {} for {}c",
                    listing.kg, listing.material, listing.seller_id, listing.price_cents
                )
            }
            SocietyAction::CancelMaterialOffer { offer_id } => {
                validate_society_id(&offer_id, "offer_id")?;
                let listing = self
                    .society
                    .material_offers
                    .get(&offer_id)
                    .ok_or_else(|| SocietyError::UnknownOffer(offer_id.clone()))?
                    .clone();
                if listing.seller_id != actor_id {
                    return Err(SocietyError::NotOfferOwner(offer_id));
                }
                self.society.material_offers.remove(&offer_id);
                self.society
                    .credit_holding(actor_id, listing.material, listing.kg);
                format!("cancelled material offer {offer_id}")
            }
            SocietyAction::PostJobContract {
                job_id,
                reward_cents,
                description,
            } => {
                validate_society_id(&job_id, "job_id")?;
                if reward_cents <= 0 {
                    return Err(SocietyError::InvalidAmount(
                        "reward_cents must be positive".to_string(),
                    ));
                }
                if description.trim().is_empty() || description.len() > 256 {
                    return Err(SocietyError::InvalidAmount(
                        "description must be 1..=256 characters".to_string(),
                    ));
                }
                if self.society.jobs.contains_key(&job_id) {
                    return Err(SocietyError::DuplicateJob(job_id));
                }
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                economy.ledger.transfer(
                    now_s,
                    &Holder::Person(actor_id.to_string()),
                    &Holder::Escrow(format!("job:{job_id}")),
                    reward_cents,
                    &format!("job escrow {job_id}"),
                )?;
                self.society.jobs.insert(
                    job_id.clone(),
                    JobContract {
                        job_id: job_id.clone(),
                        employer_id: actor_id.to_string(),
                        worker_id: None,
                        reward_cents,
                        description,
                        posted_tick: tick,
                        settled_tick: None,
                        cancelled: false,
                    },
                );
                format!("posted job {job_id} with {reward_cents}c escrow")
            }
            SocietyAction::ClaimJobContract { job_id } => {
                validate_society_id(&job_id, "job_id")?;
                let job = self
                    .society
                    .jobs
                    .get_mut(&job_id)
                    .ok_or_else(|| SocietyError::UnknownJob(job_id.clone()))?;
                if job.employer_id == actor_id {
                    return Err(SocietyError::SelfActionForbidden);
                }
                if job.cancelled || job.settled_tick.is_some() || job.worker_id.is_some() {
                    return Err(SocietyError::JobStateInvalid(format!(
                        "job '{job_id}' is not open for claiming"
                    )));
                }
                job.worker_id = Some(actor_id.to_string());
                format!("claimed job {job_id}")
            }
            SocietyAction::SettleJobContract { job_id } => {
                validate_society_id(&job_id, "job_id")?;
                let job = self
                    .society
                    .jobs
                    .get(&job_id)
                    .ok_or_else(|| SocietyError::UnknownJob(job_id.clone()))?
                    .clone();
                if job.employer_id != actor_id {
                    return Err(SocietyError::NotJobEmployer(job_id));
                }
                if job.cancelled || job.settled_tick.is_some() {
                    return Err(SocietyError::JobStateInvalid(format!(
                        "job '{job_id}' is already closed"
                    )));
                }
                let Some(worker_id) = job.worker_id else {
                    return Err(SocietyError::JobStateInvalid(format!(
                        "job '{job_id}' has no assigned worker"
                    )));
                };
                self.require_living_inhabitant(&worker_id)?;
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                economy.ledger.transfer(
                    now_s,
                    &Holder::Escrow(format!("job:{job_id}")),
                    &Holder::Person(worker_id.clone()),
                    job.reward_cents,
                    &format!("job settled {job_id}"),
                )?;
                if let Some(j) = self.society.jobs.get_mut(&job_id) {
                    j.settled_tick = Some(tick);
                }
                format!(
                    "settled job {job_id} paying {}c to {worker_id}",
                    job.reward_cents
                )
            }
            SocietyAction::CancelJobContract { job_id } => {
                validate_society_id(&job_id, "job_id")?;
                let job = self
                    .society
                    .jobs
                    .get(&job_id)
                    .ok_or_else(|| SocietyError::UnknownJob(job_id.clone()))?
                    .clone();
                if job.employer_id != actor_id {
                    return Err(SocietyError::NotJobEmployer(job_id));
                }
                if job.cancelled || job.settled_tick.is_some() || job.worker_id.is_some() {
                    return Err(SocietyError::JobStateInvalid(format!(
                        "job '{job_id}' cannot be cancelled once claimed or closed"
                    )));
                }
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                economy.ledger.transfer(
                    now_s,
                    &Holder::Escrow(format!("job:{job_id}")),
                    &Holder::Person(actor_id.to_string()),
                    job.reward_cents,
                    &format!("job cancelled {job_id}"),
                )?;
                if let Some(j) = self.society.jobs.get_mut(&job_id) {
                    j.cancelled = true;
                }
                format!("cancelled job {job_id}")
            }
            SocietyAction::RegisterEnterprise {
                name,
                initial_capital_cents,
            } => {
                if name.trim().is_empty() || name.len() > MAX_SOCIETY_ID_LEN {
                    return Err(SocietyError::InvalidIdentifier(
                        "enterprise name must be 1..=128 characters".to_string(),
                    ));
                }
                if initial_capital_cents <= 0 {
                    return Err(SocietyError::InvalidAmount(
                        "initial_capital_cents must be positive".to_string(),
                    ));
                }
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                if economy.enterprise(&name).is_some() {
                    return Err(SocietyError::DuplicateEnterprise(name));
                }
                economy.ledger.transfer(
                    now_s,
                    &Holder::Person(actor_id.to_string()),
                    &Holder::Enterprise(name.clone()),
                    initial_capital_cents,
                    &format!("capitalise enterprise {name}"),
                )?;
                economy.enterprises.push(Enterprise::new(
                    &name,
                    vec![(Holder::Person(actor_id.to_string()), 1.0)],
                ));
                format!("registered enterprise '{name}' with {initial_capital_cents}c")
            }
            SocietyAction::OfferEmployment {
                offer_id,
                enterprise,
                candidate_id,
                hourly_cents,
                admin,
            } => {
                validate_society_id(&offer_id, "offer_id")?;
                if self.society.employment_offers.contains_key(&offer_id) {
                    return Err(SocietyError::DuplicateOffer(offer_id));
                }
                self.require_adult_for_contract(&candidate_id, &label)?;
                let pay = PayReference::from_reference(self.labour.library()).map_err(|e| {
                    SocietyError::InvalidAmount(format!("pay reference unavailable: {e:?}"))
                })?;
                if hourly_cents < pay.minimum_hourly_cents {
                    return Err(SocietyError::Enterprise(
                        EnterpriseError::BelowMinimumWage {
                            offered: hourly_cents,
                            minimum: pay.minimum_hourly_cents,
                        },
                    ));
                }
                let economy = self.money.as_ref().ok_or(SocietyError::EconomyNotOpened)?;
                let ent = economy
                    .enterprise(&enterprise)
                    .ok_or_else(|| SocietyError::UnknownEnterprise(enterprise.clone()))?;
                let actor_holder = Holder::Person(actor_id.to_string());
                if !ent.shareholders.iter().any(|(h, _)| h == &actor_holder) {
                    return Err(SocietyError::NotEnterpriseOwner(enterprise));
                }
                if ent.staff.iter().any(|e| e.person == candidate_id) {
                    return Err(SocietyError::Enterprise(EnterpriseError::AlreadyStaff {
                        person: candidate_id,
                        enterprise,
                    }));
                }
                self.society.employment_offers.insert(
                    offer_id.clone(),
                    EmploymentOffer {
                        offer_id: offer_id.clone(),
                        enterprise: enterprise.clone(),
                        employer_id: actor_id.to_string(),
                        candidate_id: candidate_id.clone(),
                        hourly_cents,
                        admin,
                        offered_tick: tick,
                        accepted: false,
                    },
                );
                format!("offered employment {offer_id} at '{enterprise}' to {candidate_id}")
            }
            SocietyAction::AcceptEmployment { offer_id } => {
                validate_society_id(&offer_id, "offer_id")?;
                let offer = self
                    .society
                    .employment_offers
                    .get(&offer_id)
                    .ok_or_else(|| SocietyError::UnknownOffer(offer_id.clone()))?
                    .clone();
                if offer.candidate_id != actor_id {
                    return Err(SocietyError::NotOfferCandidate(offer_id));
                }
                if offer.accepted {
                    return Err(SocietyError::JobStateInvalid(format!(
                        "employment offer '{offer_id}' already accepted"
                    )));
                }
                let pay = PayReference::from_reference(self.labour.library()).map_err(|e| {
                    SocietyError::InvalidAmount(format!("pay reference unavailable: {e:?}"))
                })?;
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                let ent = economy
                    .enterprises
                    .iter_mut()
                    .find(|e| e.name == offer.enterprise)
                    .ok_or_else(|| SocietyError::UnknownEnterprise(offer.enterprise.clone()))?;
                if offer.admin {
                    ent.hire_admin(&pay, actor_id, offer.hourly_cents)?;
                } else {
                    ent.hire(&pay, actor_id, offer.hourly_cents)?;
                }
                if let Some(o) = self.society.employment_offers.get_mut(&offer_id) {
                    o.accepted = true;
                }
                format!("accepted employment {offer_id} at '{}'", offer.enterprise)
            }
        };

        self.audit_society()?;
        Ok(SocietyActionOutcome {
            inhabitant_id: actor_id.to_string(),
            action_label: label,
            detail,
        })
    }

    /// Call payday now rather than at the end of the fortnight. The pay still
    /// has to be processed (`IslandLife::payroll_processors`). Returns how
    /// many businesses have pay waiting.
    pub fn call_payday_now(&mut self) -> Result<usize, SocietyError> {
        let now_s = self.sim_time_s;
        let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
        Ok(economy.call_payday(now_s))
    }

    /// What a job at `hourly_cents` is to `id`, whose pay came as far as
    /// `came` (0 to 1): the less they have beside it, the more it answers.
    fn job_for(
        &self,
        id: &str,
        enterprise: &str,
        (work, effort): (Work, f64),
        hourly_cents: Cents,
        came: f64,
        is_current: bool,
    ) -> EnterpriseJob {
        let fortnight_cents = hourly_cents as f64 * FORTNIGHT_HOURS;
        let savings = self.money.as_ref().map_or(0, |m| {
            m.ledger.balance(&Holder::Person(id.to_string())).max(0)
        }) as f64;
        EnterpriseJob {
            id: enterprise.to_string(),
            work,
            wage_need: came * fortnight_cents / (fortnight_cents + savings),
            effort,
            is_current,
        }
    }

    /// The grown townsperson without a job, among the `eligible`, who most
    /// wants one like this at `hourly_cents`, enough to learn it.
    pub(super) fn keenest_to_learn(
        &self,
        enterprise: &str,
        hourly_cents: Cents,
        eligible: impl Fn(&str) -> bool,
    ) -> Option<String> {
        let (work, effort) = work_at(enterprise, false);
        self.keenest_for(enterprise, work, effort, hourly_cents, false, eligible)
    }

    /// The job `id` has, as they see it, if it is one they could leave: they
    /// have only the one, and own no share of the business.
    fn present_job(&self, id: &str) -> Option<EnterpriseJob> {
        let economy = self.money.as_ref()?;
        let mut posts = economy
            .enterprises
            .iter()
            .flat_map(|e| e.staff.iter().map(move |s| (e, s)))
            .filter(|(_, s)| s.person == id);
        let (business, post) = posts.next()?;
        if posts.next().is_some() || economy.owns_a_share(id) {
            return None;
        }
        // What it still owes them is what they have not been paid.
        let owed = post.wages_owed as f64;
        let fortnight = post.hourly_cents as f64 * FORTNIGHT_HOURS;
        let came = 1.0 - (owed / fortnight.max(1.0)).min(1.0);
        let kind = work_at(&business.name, post.admin);
        Some(self.job_for(id, &business.name, kind, post.hourly_cents, came, true))
    }

    /// The grown townsperson, among the `eligible`, who most wants this job
    /// and would sooner have it than rest: one without a job, or, where
    /// `may_move`, one who would sooner have it than the job they have.
    fn keenest_for(
        &self,
        enterprise: &str,
        work: Work,
        effort: f64,
        hourly_cents: Cents,
        may_move: bool,
        eligible: impl Fn(&str) -> bool,
    ) -> Option<String> {
        let economy = self.money.as_ref()?;
        let mut keenest: Option<(f64, String)> = None;
        for id in self.townsfolk.iter().filter(|id| eligible(id)) {
            let has_job = economy
                .enterprises
                .iter()
                .any(|e| e.staff.iter().any(|s| &s.person == id));
            let present = self
                .present_job(id)
                .filter(|j| may_move && j.id != enterprise);
            let free = self.require_adult_for_contract(id, "HireAdmin").is_ok()
                && matches!(self.cognition_provider(id), CognitionProvider::Native)
                && (!has_job || present.is_some());
            let Some(human) = self.humans.registry.get_human(id).filter(|_| free) else {
                continue;
            };
            let job = self.job_for(id, enterprise, (work, effort), hourly_cents, 1.0, false);
            let openness = GeneticsSnapshot::from_profile(&human.profile).openness;
            let fatigue = human.needs.fatigue;
            let will = self.wills.view(&self.scenario.seed, id, openness);
            // They take it if they want it at least as much as rest, and
            // more than what they do now.
            let choices: Vec<EnterpriseJob> = std::iter::once(job.clone()).chain(present).collect();
            if !matches!(
                will.choose_enterprise_job(&choices, fatigue, fatigue, &[]),
                JobDecision::Take(_)
            ) {
                continue;
            }
            let score = will.enterprise_job_score(&job, fatigue, 0.5);
            if keenest.as_ref().is_none_or(|(best, _)| score > *best) {
                keenest = Some((score, id.clone()));
            }
        }
        keenest.map(|(_, id)| id)
    }

    /// What a pay run at `enterprise` leaves its staff thinking of the work.
    /// Pay that came makes them like it more, pay that did not makes them
    /// like it less, and whoever was left short and no longer finds it
    /// worth the effort walks out (R14). Owners and people outside agents act for do not.
    pub(super) fn weigh_the_job(&mut self, enterprise: &str, slips: &[Payslip]) {
        for slip in slips {
            let due = slip.paid + slip.kiwisaver_paid + slip.owed;
            let Some(post) = self
                .money
                .as_ref()
                .and_then(|m| m.enterprise(enterprise))
                .and_then(|e| e.staff.iter().find(|s| s.person == slip.person))
                .cloned()
                .filter(|_| due > 0 && self.is_alive(&slip.person))
            else {
                continue;
            };
            let id = &slip.person;
            if !matches!(self.cognition_provider(id), CognitionProvider::Native)
                || self.money.as_ref().is_some_and(|m| m.owns_a_share(id))
            {
                continue;
            }
            let came = 1.0 - slip.owed as f64 / due as f64;
            let kind = work_at(enterprise, post.admin);
            let outcome = if slip.owed == 0 {
                WORK_DONE
            } else {
                came - 1.0
            };
            self.will_of(id).learn(kind.0, outcome);
            if slip.owed == 0 {
                continue;
            }
            let job = self.job_for(id, enterprise, kind, post.hourly_cents, came, true);
            // Nobody gives up a job for being tired the hour they were paid.
            let leaves =
                self.will_of(id)
                    .choose_enterprise_job(std::slice::from_ref(&job), 0.0, 0.0, &[])
                    == JobDecision::QuitOrDecline;
            if leaves {
                if let Some(e) = self
                    .money
                    .as_mut()
                    .and_then(|m| m.enterprises.iter_mut().find(|e| e.name == enterprise))
                {
                    e.resign(id).expect("they were on the staff");
                }
            }
        }
    }

    /// The holiday pay of anybody who has died falls due, for their estate.
    pub(super) fn cash_in_the_leave_of_the_dead(&mut self) {
        let registry = &self.humans.registry;
        let staff = self.money.iter_mut().flat_map(|m| &mut m.enterprises);
        for employee in staff.flat_map(|e| &mut e.staff) {
            let dead = registry
                .get_human(&employee.person)
                .is_some_and(|h| !matches!(h.profile.status, HumanStatus::Alive));
            if dead && employee.leave_balance_hours > 0.0 {
                employee.cash_in_leave();
            }
        }
    }

    /// Whoever at `enterprise` has a fortnight's paid leave saved up, and
    /// nothing owed them, takes it until the next payday. Those who like the
    /// work wait until they have twice that. One is off at a time, and
    /// somebody with nobody to stand in for them takes a week.
    pub(super) fn take_a_holiday(&mut self, enterprise: &str) -> Result<(), IslandLifeError> {
        let Some(money) = self.money.as_ref() else {
            return Ok(());
        };
        let Some(business) = money.enterprise(enterprise) else {
            return Ok(());
        };
        if business.staff.iter().any(|s| s.leave_hours_unpaid > 0.0) {
            return Ok(());
        }
        let hours = if business.staff.len() > 1 {
            FORTNIGHT_HOURS
        } else {
            FORTNIGHT_HOURS / 2.0
        };
        let goes = business
            .staff
            .iter()
            .filter(|s| s.wages_owed == 0 && !money.owns_a_share(&s.person))
            .filter(|s| self.is_alive(&s.person))
            .filter(|s| {
                matches!(
                    self.cognition_provider(&s.person),
                    CognitionProvider::Native
                )
            })
            .filter(|s| {
                let (work, _) = work_at(enterprise, s.admin);
                let liking = self.what_they_want(&s.person).liking.get(&work).copied();
                let enough = if liking.unwrap_or(0.0) >= LIKES_IT {
                    2.0 * FORTNIGHT_HOURS
                } else {
                    FORTNIGHT_HOURS
                };
                s.leave_balance_hours >= enough
            })
            .max_by(|a, b| a.leave_balance_hours.total_cmp(&b.leave_balance_hours))
            .map(|s| s.person.clone());
        let Some(id) = goes else {
            return Ok(());
        };
        if let Some(business) = self
            .money
            .as_mut()
            .and_then(|m| m.enterprises.iter_mut().find(|e| e.name == enterprise))
        {
            business
                .take_leave(&id, hours)
                .map_err(|e| IslandLifeError::Economy(e.into()))?;
        }
        self.moves(&id, feelings::HOLIDAY);
        Ok(())
    }

    /// Once a day, a business that has paid what it owed offers the posts
    /// people left to whoever in the town wants one most, who leaves any job
    /// they have for it. Only somebody who has learnt it, or has
    /// done the work can doctor, nurse or teach.
    pub(super) fn fill_vacancies(&mut self) -> Result<(), SocietyError> {
        let Some(economy) = self.money.as_ref() else {
            return Ok(());
        };
        let open: Vec<(String, usize)> = economy
            .enterprises
            .iter()
            .filter(|e| !e.vacancies.is_empty() && !e.is_behind_on_pay())
            .flat_map(|e| (0..e.vacancies.len()).rev().map(|i| (e.name.clone(), i)))
            .collect();
        if open.is_empty() || self.dead_owners().len() == economy.owners.len() {
            return Ok(());
        }
        let pay = PayReference::from_reference(self.labour.library()).map_err(|e| {
            SocietyError::InvalidAmount(format!("pay reference unavailable: {e:?}"))
        })?;
        for (name, i) in open {
            let Some(business) = self.money.as_ref().and_then(|m| m.enterprise(&name)) else {
                continue;
            };
            let post = business.vacancies[i].clone();
            let takes = Profession::of_post(&name, post.place, post.admin);
            let (work, effort) = work_at(&name, post.admin);
            let taker = self.keenest_for(&name, work, effort, post.hourly_cents, true, |id| {
                takes.is_none_or(|p| id == post.left_by || self.has_learnt(id, p))
            });
            if let (Some(taker), Some(business)) = (
                taker,
                self.money
                    .as_mut()
                    .and_then(|m| m.enterprises.iter_mut().find(|e| e.name == name)),
            ) {
                business.take_post(&pay, i, &taker)?;
                // Whoever had a job gives it up for this one.
                let others = self.money.iter_mut().flat_map(|m| &mut m.enterprises);
                for old in others.filter(|e| e.name != name) {
                    if old.staff.iter().any(|s| s.person == taker) {
                        old.resign(&taker)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// On the owner's approval, the founders offer an administrator's job at
    /// `enterprise`, a business of theirs, to every grown townsperson without
    /// one. Each decides by their own will, and the keenest who would take it
    /// is hired. Returns who.
    pub fn hire_administrator(&mut self, enterprise: &str) -> Result<String, SocietyError> {
        const JOB: &str = "Clerical and administrative workers";
        let pay = PayReference::from_reference(self.labour.library()).map_err(|e| {
            SocietyError::InvalidAmount(format!("pay reference unavailable: {e:?}"))
        })?;
        let rate = pay
            .occupation_rate(JOB)
            .ok_or_else(|| SocietyError::InvalidAmount(format!("no wage for {JOB}")))?;
        let economy = self.money.as_ref().ok_or(SocietyError::EconomyNotOpened)?;
        let business = economy
            .enterprise(enterprise)
            .ok_or_else(|| SocietyError::UnknownEnterprise(enterprise.to_string()))?;
        if business.shareholders != economy.owners {
            return Err(SocietyError::NotEnterpriseOwner(enterprise.to_string()));
        }
        let dead = self.dead_owners();
        if dead.len() == economy.owners.len() {
            return Err(SocietyError::InhabitantDeceased(dead.join(", ")));
        }
        let person = self
            .keenest_for(
                enterprise,
                Work::ServeTown,
                DESK_EFFORT,
                rate,
                false,
                |_| true,
            )
            .ok_or_else(|| SocietyError::NobodyTookTheJob(enterprise.to_string()))?;
        let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
        economy
            .register_enterprise(enterprise)
            .hire_admin(&pay, &person, rate)?;
        Ok(person)
    }

    /// After a pay run: each payslip goes into its worker's folder, and wages
    /// paid to someone who has died go to their estate, or to its heirs if it
    /// has already been settled. Once a dead worker is owed nothing more they
    /// come off the staff.
    pub(crate) fn file_payslips(&mut self, slips: &[Payslip]) -> Result<(), SocietyError> {
        if let Some(store) = self.human_store_mut() {
            for slip in slips {
                store.record_payslip(slip);
            }
        }
        let dead: BTreeSet<String> = slips
            .iter()
            .filter(|slip| !self.is_alive(&slip.person))
            .map(|slip| slip.person.clone())
            .collect();
        let (now_s, tick) = (self.sim_time_s, self.tick);
        for id in dead {
            if let Some(settled) = self.social_lifecycle.settled_estates.get(&id) {
                let heirs: Vec<Holder> = settled
                    .heirs
                    .iter()
                    .filter(|heir| self.is_alive(heir))
                    .map(|heir| Holder::Person(heir.clone()))
                    .collect();
                let heirs = if heirs.is_empty() {
                    vec![Holder::Bank]
                } else {
                    heirs
                };
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                let from = Holder::Person(id.clone());
                let late = economy.ledger.balance(&from);
                let n = heirs.len() as Cents;
                for (i, heir) in heirs.iter().enumerate() {
                    let share = late / n + Cents::from((i as Cents) < late % n);
                    if share > 0 {
                        economy.ledger.transfer(
                            now_s,
                            &from,
                            heir,
                            share,
                            &format!("late wages of {id}"),
                        )?;
                    }
                }
            } else {
                let money = self.money.as_ref();
                self.society.freeze_estate_on_death(&id, tick, money);
                if let (Some(hold), Some(money)) = (self.society.estates.get_mut(&id), money) {
                    hold.frozen_balance_cents = money.ledger.balance(&Holder::Person(id.clone()));
                }
            }
            if let Some(economy) = self.money.as_mut() {
                economy.release_paid_up(&id);
            }
        }
        Ok(())
    }

    pub(super) fn is_alive(&self, id: &str) -> bool {
        self.humans
            .registry
            .get_human(id)
            .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive))
    }

    /// Those of the estate's owners who are not living people.
    fn dead_owners(&self) -> Vec<String> {
        self.money
            .iter()
            .flat_map(|m| &m.owners)
            .filter_map(|(owner, _)| match owner {
                Holder::Person(id) if self.is_alive(id) => None,
                Holder::Person(id) => Some(id.clone()),
                other => Some(format!("{other:?}")),
            })
            .collect()
    }

    /// Move `cents` from the estate's owners, by share, into `enterprise`, on the
    /// owner's approval. Only a business that is wholly theirs may be
    /// funded, and only while all are alive: a dead owner's money is their
    /// estate's.
    pub fn fund_enterprise(&mut self, enterprise: &str, cents: Cents) -> Result<(), SocietyError> {
        if let Some(dead) = self.dead_owners().into_iter().next() {
            return Err(SocietyError::InhabitantDeceased(dead));
        }
        let now_s = self.sim_time_s;
        let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
        let business = economy
            .enterprise(enterprise)
            .ok_or_else(|| SocietyError::UnknownEnterprise(enterprise.to_string()))?;
        if business.shareholders != economy.owners {
            return Err(SocietyError::NotEnterpriseOwner(enterprise.to_string()));
        }
        economy.fund_capital_expansion(now_s, enterprise, cents, "founders' capital")?;
        self.audit_society()
    }

    /// Atomically import reconciled citizen balances, open escrowed jobs, and
    /// land parcels from a gateway SQLite database into `IslandLife`, rejecting
    /// duplicates, invalid bindings, or conservation violations before mutating.
    pub fn reconcile_gateway_ledger(
        &mut self,
        import: GatewayReconciliationImport,
    ) -> Result<ReconciliationReport, SocietyError> {
        validate_society_id(&import.reconciliation_id, "reconciliation_id")?;
        if self
            .society
            .applied_reconciliations
            .contains(&import.reconciliation_id)
        {
            return Err(SocietyError::DuplicateReconciliation(
                import.reconciliation_id,
            ));
        }
        if self.money.is_none() {
            return Err(SocietyError::EconomyNotOpened);
        }

        let (rows, cols) = (
            self.domain.rows(DomainLevel::Medium),
            self.domain.cols(DomainLevel::Medium),
        );
        let mut seen_citizens = BTreeSet::new();
        let mut total_cents: Cents = 0;

        for c in &import.citizens {
            if !seen_citizens.insert(c.inhabitant_id.clone()) {
                return Err(SocietyError::InvalidAmount(format!(
                    "duplicate reconciled citizen '{}'",
                    c.inhabitant_id
                )));
            }
            if c.balance_cents < 0 {
                return Err(SocietyError::InvalidAmount(format!(
                    "negative balance for '{}'",
                    c.inhabitant_id
                )));
            }
            self.require_living_inhabitant(&c.inhabitant_id)?;
            let Some(binding) = self.embodiments.binding_by_account(&c.account_id) else {
                return Err(SocietyError::InvalidSnapshot(format!(
                    "reconciled account '{}' is not bound",
                    c.account_id
                )));
            };
            if binding.inhabitant_id != c.inhabitant_id {
                return Err(SocietyError::InvalidSnapshot(format!(
                    "account '{}' is bound to '{}', not '{}'",
                    c.account_id, binding.inhabitant_id, c.inhabitant_id
                )));
            }
            total_cents = total_cents
                .checked_add(c.balance_cents)
                .ok_or_else(|| SocietyError::InvalidAmount("total cents overflow".to_string()))?;
        }

        let mut seen_jobs = BTreeSet::new();
        for job in &import.open_jobs {
            validate_society_id(&job.job_id, "job_id")?;
            if !seen_jobs.insert(job.job_id.clone()) || self.society.jobs.contains_key(&job.job_id)
            {
                return Err(SocietyError::DuplicateJob(job.job_id.clone()));
            }
            if job.reward_cents <= 0 {
                return Err(SocietyError::InvalidAmount(
                    "reconciled job reward_cents must be positive".to_string(),
                ));
            }
            self.require_living_inhabitant(&job.employer_inhabitant_id)?;
            if let Some(worker) = &job.worker_inhabitant_id {
                if worker == &job.employer_inhabitant_id {
                    return Err(SocietyError::SelfActionForbidden);
                }
                self.require_living_inhabitant(worker)?;
            }
            total_cents = total_cents
                .checked_add(job.reward_cents)
                .ok_or_else(|| SocietyError::InvalidAmount("total cents overflow".to_string()))?;
        }

        let mut seen_parcels = BTreeSet::new();
        for p in &import.parcels {
            if !seen_parcels.insert((p.row, p.col)) {
                return Err(SocietyError::ParcelAlreadyOwned {
                    row: p.row,
                    col: p.col,
                    owner: p.owner_inhabitant_id.clone(),
                });
            }
            if p.row >= rows || p.col >= cols {
                return Err(SocietyError::InvalidCell {
                    row: p.row,
                    col: p.col,
                });
            }
            if !*self.physical.geophysics.land_mask.get(p.row, p.col) {
                return Err(SocietyError::SeaNotClaimable {
                    row: p.row,
                    col: p.col,
                });
            }
            if self.on_estate_land((p.row, p.col)) || self.town_cell == Some((p.row, p.col)) {
                return Err(SocietyError::ProtectedEstateOrTown {
                    row: p.row,
                    col: p.col,
                });
            }
            if let Some(existing) = self.society.parcels.get(&(p.row, p.col)) {
                return Err(SocietyError::ParcelAlreadyOwned {
                    row: p.row,
                    col: p.col,
                    owner: existing.owner_id.clone(),
                });
            }
            self.require_living_inhabitant(&p.owner_inhabitant_id)?;
        }

        // All preflight checks passed; commit atomically.
        let now_s = self.sim_time_s;
        let tick = self.tick;
        let economy = self.money.as_mut().expect("checked above");
        let memo = format!("gateway reconciliation {}", import.reconciliation_id);

        for c in &import.citizens {
            if c.balance_cents > 0 {
                economy.ledger.issue(
                    now_s,
                    Holder::Person(c.inhabitant_id.clone()),
                    c.balance_cents,
                    &memo,
                )?;
            }
        }
        for job in &import.open_jobs {
            economy.ledger.issue(
                now_s,
                Holder::Escrow(format!("job:{}", job.job_id)),
                job.reward_cents,
                &memo,
            )?;
            self.society.jobs.insert(
                job.job_id.clone(),
                JobContract {
                    job_id: job.job_id.clone(),
                    employer_id: job.employer_inhabitant_id.clone(),
                    worker_id: job.worker_inhabitant_id.clone(),
                    reward_cents: job.reward_cents,
                    description: memo.clone(),
                    posted_tick: tick,
                    settled_tick: None,
                    cancelled: false,
                },
            );
        }
        for p in &import.parcels {
            self.society.parcels.insert(
                (p.row, p.col),
                LandParcel {
                    cell: (p.row, p.col),
                    owner_id: p.owner_inhabitant_id.clone(),
                    acquired_tick: tick,
                    structure_ids: Vec::new(),
                },
            );
        }
        self.society
            .applied_reconciliations
            .insert(import.reconciliation_id.clone());
        self.audit_society()?;

        Ok(ReconciliationReport {
            reconciliation_id: import.reconciliation_id,
            citizens_imported: import.citizens.len(),
            jobs_imported: import.open_jobs.len(),
            parcels_imported: import.parcels.len(),
            total_cents_imported: total_cents,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn society_state_is_empty_by_default() {
        let state = SocietyState::default();
        assert!(state.is_empty());
        assert_eq!(state.total_attributed_kg(Material::Wood), 0.0);
    }

    #[test]
    fn holdings_credit_and_debit_conserve_amounts() {
        let mut state = SocietyState::default();
        state.credit_holding("ext-1", Material::Wood, 25.0);
        assert_eq!(state.holding("ext-1", Material::Wood), 25.0);
        assert_eq!(state.total_attributed_kg(Material::Wood), 25.0);

        assert!(state.debit_holding("ext-1", Material::Wood, 30.0).is_err());
        state
            .debit_holding("ext-1", Material::Wood, 10.0)
            .expect("debit");
        assert_eq!(state.holding("ext-1", Material::Wood), 15.0);
        state
            .debit_holding("ext-1", Material::Wood, 15.0)
            .expect("debit remainder");
        assert_eq!(state.holding("ext-1", Material::Wood), 0.0);
        assert!(state.holdings.is_empty());
    }
}
