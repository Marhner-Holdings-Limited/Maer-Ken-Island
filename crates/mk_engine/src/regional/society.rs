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

use super::choice::{EnterpriseJob, JobDecision, Work};
use super::economy::enterprise::{Enterprise, EnterpriseError, PayReference, Payslip};
use super::economy::island::{IslandEconomy, IslandEconomyError};
use super::economy::money::{split, Cents, Holder, MoneyError, OWNER};
use super::embodiment::{
    valid_identifier, CognitionProvider, EmbodimentError, MINIMUM_ADULT_CONSENT_AGE_YEARS,
};
use super::geophysics::RegionalGeophysics;
use super::life::IslandLife;
use super::materials::{Material, MaterialLedger, ALL_MATERIALS};
use super::training::{Study, Trade, SPARE};
use crate::humans::genetics::GeneticsSnapshot;
use crate::humans::HumanSystem;

/// Ordinary hours in a fortnight, for weighing an offered wage.
pub(super) const FORTNIGHT_HOURS: f64 = 80.0;
/// How much of a day's effort desk work takes, 0 to 1. A modelling choice.
const DESK_EFFORT: f64 = 0.2;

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
    #[serde(default)]
    pub died_s: u64,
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
    /// Every owner is dead or a child, with nobody to act for them.
    NobodyActsForTheOwner,
    EconomyNotOpened,
    /// Nobody free in the town wanted the job offered at this business.
    NobodyTookTheJob(String),
    /// The business has a manager already.
    HasAManager(String),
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
                "nobody free in the town took the job offered at '{name}'"
            ),
            Self::HasAManager(name) => write!(f, "'{name}' has a manager already"),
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
            Self::NobodyActsForTheOwner => {
                write!(f, "nobody living acts for whoever owns the business")
            }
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
    /// Everybody's will, the living's and the dead's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wills: BTreeMap<String, super::wills::Will>,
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
            && self.wills.is_empty()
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

    /// Freeze a deceased inhabitant's balance, parcels, and attributed materials
    /// in place so no assets are silently transferred to another body.
    pub fn freeze_estate_on_death(
        &mut self,
        deceased_id: &str,
        (tick, now_s): (u64, u64),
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
        let owns_a_business =
            money.is_some_and(|m| m.owns_a_business(&Holder::Person(deceased_id.to_string())));
        let wages_due = money.is_some_and(|m| m.owes_wages(deceased_id));
        if frozen_balance_cents != 0
            || wages_due
            || owns_a_business
            || !frozen_parcels.is_empty()
            || !frozen_materials.is_empty()
        {
            self.estates.insert(
                deceased_id.to_string(),
                DeceasedEstateHold {
                    deceased_id: deceased_id.to_string(),
                    died_at_tick: tick,
                    died_s: now_s,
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
        domain: &IslandDomain,
        geophysics: &RegionalGeophysics,
    ) -> Result<(), SocietyError> {
        for (owner, map) in &self.holdings {
            if humans.registry.get_human(owner).is_none()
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
                if self.at_home((row, col)) || self.town_cell == Some((row, col)) {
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

    /// On the owner's approval, the founders offer an administrator's job at
    /// `enterprise`, a business of theirs, to every grown townsperson without
    /// one. Each decides by their own will, and the keenest who would take it
    /// is hired. Returns who.
    pub fn hire_administrator(&mut self, enterprise: &str) -> Result<String, SocietyError> {
        let rate = self.occupation_rate("Clerical and administrative workers")?;
        self.offer_a_job(enterprise, rate, None, Enterprise::hire_admin)
    }

    /// The same for the manager's job, which one person at a time has.
    pub fn hire_manager(&mut self, enterprise: &str) -> Result<String, SocietyError> {
        let has_one = self
            .money
            .as_ref()
            .and_then(|m| m.enterprise(enterprise))
            .is_some_and(|e| {
                e.staff
                    .iter()
                    .any(|s| s.manager && self.is_alive(&s.person))
            });
        if has_one {
            return Err(SocietyError::HasAManager(enterprise.to_string()));
        }
        let rate = self.occupation_rate("Managers")?;
        self.offer_a_job(enterprise, rate, None, Enterprise::hire_manager)
    }

    fn occupation_rate(&self, job: &str) -> Result<Cents, SocietyError> {
        self.pay_reference()?
            .occupation_rate(job)
            .ok_or_else(|| SocietyError::InvalidAmount(format!("no wage for {job}")))
    }

    /// Offer every empty place at the founders' businesses to the townspeople
    /// trained for it. Nobody may be, or want it today.
    pub(crate) fn fill_places(&mut self) -> Result<(), SocietyError> {
        let mut empty: Vec<(String, String)> = Vec::new();
        for business in self.money.iter().flat_map(|m| &m.enterprises) {
            for (role, wanted) in &business.places {
                let have = business
                    .staff
                    .iter()
                    .filter(|s| s.role.as_ref() == Some(role) && self.is_alive(&s.person))
                    .count();
                let missing = (*wanted as usize).saturating_sub(have);
                empty.extend(vec![(business.name.clone(), role.clone()); missing]);
            }
        }
        for (enterprise, role) in empty {
            let pay = self.pay_reference()?;
            let rate = super::town::hourly_cents(&pay, &enterprise)
                .ok_or_else(|| SocietyError::InvalidAmount(format!("no wage for {enterprise}")))?;
            let taken = self.offer_a_job(
                &enterprise,
                rate,
                Trade::for_role(&role),
                |business, pay, person, cents| business.hire_as(pay, person, cents, &role),
            );
            match taken {
                Ok(_)
                | Err(SocietyError::NobodyTookTheJob(_) | SocietyError::InhabitantDeceased(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Once a day: for each trade the town's businesses need, somebody
    /// without a job who wants it takes up its study, until there are enough
    /// trained or in training to fill the empty places and [`SPARE`] more.
    pub(crate) fn take_up_study(&mut self) -> Result<(), SocietyError> {
        let mut wanted: BTreeMap<Trade, (usize, String)> = BTreeMap::new();
        for business in self.money.iter().flat_map(|m| &m.enterprises) {
            for (role, places) in &business.places {
                if let Some(trade) = Trade::for_role(role) {
                    let entry = wanted.entry(trade).or_insert((0, business.name.clone()));
                    entry.0 += *places as usize;
                }
            }
        }
        for (trade, (places, enterprise)) in wanted {
            let trained = self
                .training
                .trained
                .iter()
                .filter(|(id, trades)| trades.contains(&trade) && self.is_alive(id))
                .count();
            let studying = self.training.studying.values();
            let coming = studying.filter(|s| s.trade == trade).count();
            if trained + coming >= places + SPARE {
                continue;
            }
            let pay = self.pay_reference()?;
            let Some(rate) = super::town::hourly_cents(&pay, &enterprise) else {
                continue;
            };
            let keenest = self.keenest_for(&enterprise, rate, |life, id| {
                !life.training.studying.contains_key(id) && !life.training.is_trained(id, trade)
            });
            if let Some(id) = keenest {
                let study = Study::new(trade, self.sim_time_s);
                self.training.studying.insert(id, study);
            }
        }
        Ok(())
    }

    fn pay_reference(&self) -> Result<PayReference, SocietyError> {
        PayReference::from_reference(self.labour.library())
            .map_err(|e| SocietyError::InvalidAmount(format!("pay reference unavailable: {e:?}")))
    }

    /// Offer a job at `hourly_cents` to every grown townsperson without one,
    /// trained for `trade` if it needs that, and take on the keenest as
    /// `hire` does. A student is asked only if nobody else will, and gives up
    /// their studies for it.
    fn offer_a_job(
        &mut self,
        enterprise: &str,
        hourly_cents: Cents,
        trade: Option<Trade>,
        hire: impl Fn(&mut Enterprise, &PayReference, &str, Cents) -> Result<(), EnterpriseError>,
    ) -> Result<String, SocietyError> {
        if self.acting_owner().is_none() {
            return Err(SocietyError::NobodyActsForTheOwner);
        }
        let pay = self.pay_reference()?;
        let economy = self.money.as_ref().ok_or(SocietyError::EconomyNotOpened)?;
        let owners = &economy.owners;
        let business = economy
            .enterprise(enterprise)
            .ok_or_else(|| SocietyError::UnknownEnterprise(enterprise.to_string()))?;
        if business.shareholders != *owners {
            return Err(SocietyError::NotEnterpriseOwner(enterprise.to_string()));
        }
        let fit = |life: &Self, id: &str| trade.is_none_or(|t| life.training.is_trained(id, t));
        let person = self
            .keenest_for(enterprise, hourly_cents, |life, id| {
                fit(life, id) && !life.training.studying.contains_key(id)
            })
            .or_else(|| self.keenest_for(enterprise, hourly_cents, fit))
            .ok_or_else(|| SocietyError::NobodyTookTheJob(enterprise.to_string()))?;
        let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
        hire(
            economy.register_enterprise(enterprise),
            &pay,
            &person,
            hourly_cents,
        )?;
        self.training.studying.remove(&person);
        Ok(person)
    }

    /// Of the grown townspeople without a job, not sacked from `enterprise`
    /// and `fit` for it, whoever wants work there at `hourly_cents` most.
    /// Each decides by their own will, and they take it if they want it at
    /// least as much as rest.
    fn keenest_for(
        &self,
        enterprise: &str,
        hourly_cents: Cents,
        fit: impl Fn(&Self, &str) -> bool,
    ) -> Option<String> {
        let economy = self.money.as_ref()?;
        let business = economy.enterprise(enterprise)?;
        let fortnight_cents = hourly_cents as f64 * FORTNIGHT_HOURS;
        let mut keenest: Option<(f64, String)> = None;
        for id in &self.townsfolk {
            let free = self.require_adult_for_contract(id, "HireAdmin").is_ok()
                && matches!(self.cognition_provider(id), CognitionProvider::Native)
                && !economy
                    .enterprises
                    .iter()
                    .any(|e| e.staff.iter().any(|s| &s.person == id))
                && !business.sacked.iter().any(|s| &s.person == id)
                && fit(self, id);
            let Some(human) = self.humans.registry.get_human(id).filter(|_| free) else {
                continue;
            };
            let savings = economy.ledger.balance(&Holder::Person(id.clone())).max(0) as f64;
            let job = EnterpriseJob {
                id: enterprise.to_string(),
                work: Work::ServeTown,
                // The less they have beside the pay, the more it answers.
                wage_need: fortnight_cents / (fortnight_cents + savings),
                effort: DESK_EFFORT,
                is_current: false,
            };
            let openness = GeneticsSnapshot::from_profile(&human.profile).openness;
            let fatigue = human.needs.fatigue;
            let will = self.wills.view(&self.scenario.seed, id, openness);
            if !matches!(
                will.choose_enterprise_job(std::slice::from_ref(&job), fatigue, fatigue, &[]),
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
                let mut heirs: Vec<(Holder, f64)> = settled
                    .shares()
                    .into_iter()
                    .filter(|(heir, _)| self.is_alive(heir))
                    .map(|(heir, share)| (Holder::Person(heir), share))
                    .collect();
                let whole: f64 = heirs.iter().map(|(_, share)| share).sum();
                for (_, share) in &mut heirs {
                    *share /= whole;
                }
                if heirs.is_empty() {
                    heirs.push((Holder::Bank, 1.0));
                }
                let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
                let from = Holder::Person(id.clone());
                let late = economy.ledger.balance(&from);
                for (heir, share) in split(late, &heirs) {
                    if share > 0 {
                        economy.ledger.transfer(
                            now_s,
                            &from,
                            &heir,
                            share,
                            &format!("late wages of {id}"),
                        )?;
                    }
                }
            } else {
                let money = self.money.as_ref();
                self.society
                    .freeze_estate_on_death(&id, (tick, now_s), money);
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

    fn is_alive(&self, id: &str) -> bool {
        self.humans
            .registry
            .get_human(id)
            .is_some_and(|h| matches!(h.profile.status, HumanStatus::Alive))
    }

    /// Whoever runs what the owners have: one of them, or somebody for them.
    fn acting_owner(&self) -> Option<String> {
        self.money
            .as_ref()?
            .owners
            .iter()
            .find_map(|(h, _)| match h {
                Holder::Person(id) => self.acts_for(id),
                _ => None,
            })
    }

    /// Whose money `id` shops with: Gem-K, who lives with him, shops with
    /// Gem-D's until his estate is shared out; everybody else with their own.
    pub(super) fn purse_of(&self, id: &str) -> Holder {
        let settled = &self.social_lifecycle.settled_estates;
        let shared = is_founder(id) && !settled.contains_key(OWNER);
        Holder::Person(if shared { OWNER } else { id }.to_string())
    }

    /// Move `cents` from the owners into `enterprise`, on the project owner's
    /// approval. Only a business that is theirs may be funded, and only while
    /// they are alive: the money of the dead is not for whoever looks after
    /// it to invest.
    pub fn fund_enterprise(&mut self, enterprise: &str, cents: Cents) -> Result<(), SocietyError> {
        let owners = self
            .money
            .as_ref()
            .ok_or(SocietyError::EconomyNotOpened)?
            .owners
            .clone();
        for (owner, _) in &owners {
            match owner {
                Holder::Person(id) if self.is_alive(id) => {}
                Holder::Person(id) => return Err(SocietyError::InhabitantDeceased(id.clone())),
                _ => return Err(SocietyError::NobodyActsForTheOwner),
            }
        }
        let now_s = self.sim_time_s;
        let economy = self.money.as_mut().ok_or(SocietyError::EconomyNotOpened)?;
        let business = economy
            .enterprise(enterprise)
            .ok_or_else(|| SocietyError::UnknownEnterprise(enterprise.to_string()))?;
        if business.shareholders != owners {
            return Err(SocietyError::NotEnterpriseOwner(enterprise.to_string()));
        }
        economy.fund_capital_expansion(now_s, enterprise, cents, "owner's capital")?;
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
            if self.at_home((p.row, p.col)) || self.town_cell == Some((p.row, p.col)) {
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
