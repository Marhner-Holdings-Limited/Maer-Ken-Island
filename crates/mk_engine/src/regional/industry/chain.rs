//! The island's oil chain run as one plant (Phase 4b Tasks 4-5).
//!
//! [`IndustryChain`] holds every field and the refinery's product store.
//! Each step every field produces ([`PetroleumField::produce`]) and all the
//! crude in their tanks is refined ([`refine`]); the products wait in the
//! store until something takes them. The chain's material carbon -- the
//! fields' tanks and the store -- changes by exactly the ledger's net flow
//! into [`Reservoir::MaterialCarbon`], so it can be audited with the rest
//! of the island's materials.
//!
//! The refinery is the plan's default skid-mounted unit of about 500
//! barrels a day of nameplate capacity (the owner may change it), and the
//! fields are choked back to what it can take, oil first from the largest
//! field. The plant runs itself: nobody is employed to run it until Task
//! 6's jobs (D58).
//!
//! The fields' gas goes to the gas plant ([`super::gas_plant`]), which
//! burns its own use and stores sales gas and LPG beside the refinery's
//! products.

use serde::{Deserialize, Serialize};

use mk_core::flux::{FluxEntry, FluxKind, Ledger, Reservoir};

use crate::conservation::O2_PER_CARBON;

use super::gas_plant::{process, GasDelivery, GasPlantModel, GasStore};
use super::petroleum::{PetroleumField, PetroleumModel, BARREL_M3};
use super::refinery::{products_kgc, refine, reform_naphtha, Product, RefineryModel, PRODUCTS};
use crate::regional::deposits::MineralDeposit;
use crate::regional::economy::island::{IslandEconomy, IslandEconomyError, PETROLEUM};
use crate::regional::economy::money::{split_by_share, Cents, Holder, MoneyError};

const SECONDS_PER_YEAR: f64 = 365.25 * 86_400.0;

/// The plan's default refinery nameplate (barrels of crude a day): the
/// smallest real modular refineries (Phase 4b plan, Defaults). The owner may
/// change it.
pub const DEFAULT_REFINERY_BBL_PER_DAY: f64 = 500.0;

/// Days of the refinery's full output its tanks hold. A choice: nobody buys
/// most of what it makes, so it runs in campaigns and stops when they fill.
pub const TANK_DAYS: f64 = 30.0;

/// How low diesel or naphtha runs, as a share of its tank, before a refinery
/// stopped by a full tank clears it and starts again. A choice.
pub const RESTART_SHARE: f64 = 0.1;

/// The models the chain runs on.
#[derive(Debug, Clone, PartialEq)]
pub struct ChainModels {
    pub petroleum: PetroleumModel,
    pub refinery: RefineryModel,
    pub gas_plant: GasPlantModel,
    /// Nameplate capacity (barrels of crude a day).
    pub refinery_bbl_per_day: f64,
}

impl ChainModels {
    pub fn from_reference(
        library: &crate::validation::ReferenceLibrary,
    ) -> Result<Self, super::petroleum::MissingReference> {
        Ok(Self {
            petroleum: PetroleumModel::from_reference(library)?,
            refinery: RefineryModel::from_reference(library)?,
            gas_plant: GasPlantModel::from_reference(library)?,
            refinery_bbl_per_day: DEFAULT_REFINERY_BBL_PER_DAY,
        })
    }

    pub fn load_default() -> Result<Self, super::petroleum::MissingReference> {
        Ok(Self {
            petroleum: PetroleumModel::load_default()?,
            refinery: RefineryModel::load_default()?,
            gas_plant: GasPlantModel::load_default()?,
            refinery_bbl_per_day: DEFAULT_REFINERY_BBL_PER_DAY,
        })
    }
}

/// The fields and the refinery's store.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct IndustryChain {
    pub fields: Vec<PetroleumField>,
    /// Products in store (t), in [`PRODUCTS`] order.
    pub store_t: [f64; 4],
    /// Their carbon (kg C), kept exactly as each run made it.
    pub store_kgc: [f64; 4],
    /// Crude refined since the island began (m³).
    pub refined_m3: f64,
    /// Carbon of the leaked methane still in the air (kg C); it oxidises to
    /// CO₂ with methane's perturbation lifetime.
    #[serde(default)]
    pub atmos_ch4_kgc: f64,
    /// The gas plant's sales gas and LPG waiting to be taken.
    #[serde(default)]
    pub gas: GasStore,
    /// Optional per-product storage capacities (t) in [`PRODUCTS`] order.
    /// When any product reaches its cap, refining campaigns pause until drawn down.
    #[serde(default)]
    pub max_store_t: Option<[f64; 4]>,
    /// Optional override for the refinery nameplate (bbl/day), allowing
    /// minimal initial sizing and later founder-funded expansion.
    #[serde(default)]
    pub nameplate_bbl_per_day: Option<f64>,
    /// Products put back down the wells for want of a buyer (t).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub returned_t: f64,
}

fn is_zero(t: &f64) -> bool {
    *t == 0.0
}

/// What a step did.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ChainStep {
    pub oil_m3: f64,
    pub gas_gj: f64,
    pub leaked_kgc: f64,
    pub refined_m3: f64,
    pub burned_kgc: f64,
    /// Unsold products put back down the wells, as carbon (kg C).
    pub returned_kgc: f64,
    /// Methane carbon oxidised to CO₂ this step (kg C).
    pub oxidised_kgc: f64,
    /// Gas the plant took from the fields (GJ).
    pub plant_gas_gj: f64,
    /// Gas the plant burned to run itself, as carbon (kg C).
    pub plant_burned_kgc: f64,
    pub lpg_t: f64,
    pub sales_gas_gj: f64,
}

fn slot(product: Product) -> usize {
    PRODUCTS.iter().position(|p| *p == product).expect("listed")
}

impl IndustryChain {
    /// One field per petroleum deposit; an island without petroleum has an
    /// empty chain.
    pub fn survey(deposits: &[MineralDeposit], models: &ChainModels, seed: &[u8; 32]) -> Self {
        Self {
            fields: PetroleumField::survey(deposits, &models.petroleum, seed),
            ..Self::default()
        }
    }

    /// Carbon the chain holds as material (kg C): crude and gas in the
    /// fields' tanks, the refinery's products and the gas plant's.
    pub fn material_kgc(&self, models: &ChainModels) -> f64 {
        self.fields
            .iter()
            .map(|f| f.tank_kgc(&models.petroleum))
            .sum::<f64>()
            + self.store_kgc.iter().sum::<f64>()
            + self.gas.kgc()
    }

    /// Give a chain that has none tanks for [`TANK_DAYS`] of the refinery's
    /// full output, and for the gas that reforming all of its naphtha gives
    /// off: distilling crude makes none of its own.
    pub fn build_tanks(&mut self, models: &ChainModels) {
        if self.max_store_t.is_none() {
            let crude_m3 = self.effective_nameplate_bbl_per_day(models) * BARREL_M3 * TANK_DAYS;
            let run = refine(&models.refinery, crude_m3, &mut Ledger::new());
            let mut tanks_t = run.products_t;
            let naphtha_t = run.product_t(Product::Naphtha);
            tanks_t[slot(Product::RefineryGas)] +=
                reform_naphtha(&models.refinery, naphtha_t, 0.0).offgas_t;
            self.max_store_t = Some(tanks_t);
        }
    }

    /// Whether any product tank has reached its configured storage cap.
    pub fn tanks_full(&self) -> bool {
        let Some(caps) = self.max_store_t else {
            return false;
        };
        self.store_t
            .iter()
            .zip(caps.iter())
            .any(|(&held, &cap)| cap.is_finite() && cap >= 0.0 && held >= cap)
    }

    /// When a full tank has stopped the refinery and what the town does buy is
    /// nearly gone, empty the full tanks back down the wells, as the North
    /// Slope's topping plants return the residue and naphtha they cannot use
    /// to the oil line (Alaska Division of Oil and Gas 2007). It is not
    /// counted as oil that can be produced again. Returns its carbon (kg C).
    fn return_unsold(&mut self, ledger: &mut Ledger) -> f64 {
        let Some(caps) = self.max_store_t else {
            return 0.0;
        };
        let full = |held: f64, cap: f64| cap.is_finite() && cap >= 0.0 && held >= cap;
        let low = [Product::Distillate, Product::Naphtha]
            .map(slot)
            .into_iter()
            .any(|k| self.store_t[k] < RESTART_SHARE * caps[k]);
        if !low || self.fields.is_empty() || !self.tanks_full() {
            return 0.0;
        }
        let mut kgc = 0.0;
        for (k, cap) in caps.into_iter().enumerate() {
            if full(self.store_t[k], cap) {
                self.returned_t += std::mem::take(&mut self.store_t[k]);
                kgc += std::mem::take(&mut self.store_kgc[k]);
            }
        }
        if kgc > 0.0 {
            ledger.push(FluxEntry::new(
                Reservoir::MaterialCarbon,
                Reservoir::CrustCarbon,
                kgc,
                FluxKind::Carbon,
            ));
        }
        kgc
    }

    /// Active refinery nameplate capacity (bbl/day), using any per-island
    /// override when set.
    pub fn effective_nameplate_bbl_per_day(&self, models: &ChainModels) -> f64 {
        self.nameplate_bbl_per_day
            .unwrap_or(models.refinery_bbl_per_day)
            .max(0.0)
    }

    /// Expand the island's refinery nameplate by `add_bbl_per_day` (bbl/day),
    /// starting from `base_bbl_per_day` if no override was set yet.
    pub fn expand_nameplate(&mut self, add_bbl_per_day: f64, base_bbl_per_day: f64) -> f64 {
        let current = self
            .nameplate_bbl_per_day
            .unwrap_or(base_bbl_per_day)
            .max(0.0);
        if add_bbl_per_day.is_finite() && add_bbl_per_day > 0.0 {
            let next = current + add_bbl_per_day;
            self.nameplate_bbl_per_day = Some(next);
            next
        } else {
            current
        }
    }

    /// Run the chain for `dt_s` seconds: produce, send every field's gas
    /// through the gas plant, then refine every field's crude.
    pub fn step(&mut self, dt_s: f64, models: &ChainModels, ledger: &mut Ledger) -> ChainStep {
        let mut out = ChainStep::default();
        if dt_s.is_nan() || dt_s <= 0.0 {
            return out;
        }
        let dt_years = dt_s / SECONDS_PER_YEAR;
        out.returned_kgc = self.return_unsold(ledger);
        let active_bbl_per_day = if self.tanks_full() {
            0.0
        } else {
            self.effective_nameplate_bbl_per_day(models)
        };
        let mut capacity_m3 = active_bbl_per_day * BARREL_M3 * dt_s / 86_400.0;
        // The biggest field first, so the refinery runs on one field while
        // it can.
        let mut order: Vec<usize> = (0..self.fields.len()).collect();
        order.sort_by(|&a, &b| {
            self.fields[b]
                .remaining_oil_m3()
                .total_cmp(&self.fields[a].remaining_oil_m3())
                .then(a.cmp(&b))
        });
        for i in order {
            let field = &mut self.fields[i];
            let made = field.produce_up_to(dt_years, capacity_m3, &models.petroleum, ledger);
            capacity_m3 = (capacity_m3 - made.oil_m3).max(0.0);
            out.oil_m3 += made.oil_m3;
            out.gas_gj += made.gas_gj;
            out.leaked_kgc += made.leaked_kgc;
            let (gas_gj, gas_kgc) = field.take_gas(f64::INFINITY, &models.petroleum);
            if gas_gj > 0.0 || gas_kgc > 0.0 {
                let plant = process(&models.gas_plant, gas_gj, gas_kgc, ledger);
                self.gas.add(&plant);
                out.plant_gas_gj += plant.raw_gj;
                out.plant_burned_kgc += plant.burned_kgc;
                out.lpg_t += plant.lpg_t;
                out.sales_gas_gj += plant.sales_gj;
            }
            let crude = field.take_oil(f64::INFINITY);
            if crude <= 0.0 {
                continue;
            }
            let run = refine(&models.refinery, crude, ledger);
            // What the run's products hold, split by product on the run's
            // own carbon scale, so the store keeps every kilogram exactly.
            let total = products_kgc(&models.refinery, &run);
            let raw: Vec<f64> = PRODUCTS
                .iter()
                .map(|p| run.product_t(*p) * models.refinery.carbon_per_kg(*p))
                .collect();
            let raw_sum: f64 = raw.iter().sum();
            for (k, r) in raw.iter().enumerate() {
                self.store_t[k] += run.products_t[k];
                if raw_sum > 0.0 {
                    self.store_kgc[k] += total * r / raw_sum;
                }
            }
            self.refined_m3 += crude;
            out.refined_m3 += crude;
            out.burned_kgc += run.burned_kgc;
        }
        // Methane in the air, last step's and this step's leaks, oxidises:
        // CH4 + 2 O2 -> CO2 + 2 H2O. The oxygen bound into the CO2 is booked;
        // the water's is not, as for respiration (`regional::materials`).
        self.atmos_ch4_kgc += out.leaked_kgc;
        let tau = models.petroleum.methane_lifetime_years;
        if tau > 0.0 && self.atmos_ch4_kgc > 0.0 {
            let oxidised = self.atmos_ch4_kgc * (1.0 - (-dt_years / tau).exp());
            self.atmos_ch4_kgc -= oxidised;
            out.oxidised_kgc = oxidised;
            ledger.push(FluxEntry::new(
                Reservoir::AtmosCH4,
                Reservoir::AtmosCO2,
                oxidised,
                FluxKind::Carbon,
            ));
            ledger.push(FluxEntry::new(
                Reservoir::AtmosO2,
                Reservoir::AtmosCO2,
                oxidised * O2_PER_CARBON,
                FluxKind::Oxygen,
            ));
        }
        out
    }

    /// Take up to `tonnes` of a product out of the store; returns the tonnes
    /// and the carbon (kg C) taken, in proportion to what is held.
    pub fn take(&mut self, product: Product, tonnes: f64) -> (f64, f64) {
        let k = slot(product);
        let taken = tonnes.max(0.0).min(self.store_t[k]);
        if taken <= 0.0 {
            return (0.0, 0.0);
        }
        let kgc = self.store_kgc[k] * taken / self.store_t[k];
        self.store_t[k] -= taken;
        self.store_kgc[k] -= kgc;
        (taken, kgc)
    }

    /// Put enough naphtha through the reformer for up to `tonnes` of petrol;
    /// returns the petrol made and its carbon (kg C). The off-gas joins the
    /// refinery gas in store.
    pub fn take_petrol(&mut self, models: &ChainModels, tonnes: f64) -> (f64, f64) {
        let petrol_share = models.refinery.reformate_yield_wt_fraction;
        if petrol_share <= 0.0 {
            return (0.0, 0.0);
        }
        let (naphtha_t, naphtha_kgc) = self.take(Product::Naphtha, tonnes / petrol_share);
        let run = reform_naphtha(&models.refinery, naphtha_t, naphtha_kgc);
        let gas = slot(Product::RefineryGas);
        self.store_t[gas] += run.offgas_t;
        self.store_kgc[gas] += run.offgas_kgc;
        (run.petrol_t, run.petrol_kgc)
    }

    /// Deliver up to `wanted_sales_gj` of sales gas and `wanted_lpg_t` of LPG
    /// from the gas plant store for town use without inventing fuel, booking
    /// combustion carbon and oxygen into `ledger`.
    pub fn deliver_gas_to_town_use(
        &mut self,
        models: &ChainModels,
        wanted_sales_gj: f64,
        wanted_lpg_t: f64,
        ledger: &mut Ledger,
    ) -> GasDelivery {
        self.gas
            .deliver_to_town_use(&models.gas_plant, wanted_sales_gj, wanted_lpg_t, ledger)
    }

    /// Deliver sales gas and LPG up to both physical store availability and the
    /// buyer's monetary budget, settling payment to [`PETROLEUM`] in
    /// `IslandEconomy` atomically before drawing down [`GasStore`] and booking
    /// carbon/oxygen fluxes into `ledger`.
    #[allow(clippy::too_many_arguments)]
    pub fn settle_gas_delivery(
        &mut self,
        models: &ChainModels,
        economy: &mut IslandEconomy,
        at_s: u64,
        buyer: Option<&str>,
        wanted_sales_gj: f64,
        wanted_lpg_t: f64,
        cents_per_gj: f64,
        ledger: &mut Ledger,
    ) -> Result<GasSettlementReport, IslandEconomyError> {
        if !cents_per_gj.is_finite() || cents_per_gj <= 0.0 {
            return Err(MoneyError::NotPositive(0).into());
        }
        let seller = economy
            .enterprise(PETROLEUM)
            .ok_or_else(|| IslandEconomyError::UnknownEnterprise(PETROLEUM.to_string()))?
            .holder();

        let available_budget_cents: Cents = match buyer {
            Some(buyer_id) => economy
                .ledger
                .balance(&Holder::Person(buyer_id.to_string()))
                .max(0),
            None => economy.diesel_budget().unwrap_or(0).max(0),
        };
        let max_affordable_gj = if available_budget_cents <= 0 {
            0.0
        } else {
            (((available_budget_cents - 1).max(0) as f64) / cents_per_gj).max(0.0)
        };

        let sales_wanted = if wanted_sales_gj.is_finite() && wanted_sales_gj > 0.0 {
            wanted_sales_gj
        } else {
            0.0
        };
        let lpg_wanted = if wanted_lpg_t.is_finite() && wanted_lpg_t > 0.0 {
            wanted_lpg_t
        } else {
            0.0
        };

        let sales_take = sales_wanted.min(self.gas.sales_gj).min(max_affordable_gj);
        let remaining_gj = (max_affordable_gj - sales_take).max(0.0);
        let ncv = models.gas_plant.lpg_ncv_gj_t.max(1e-12);
        let lpg_take = lpg_wanted.min(self.gas.lpg_t).min(remaining_gj / ncv);
        let energy_gj = sales_take + lpg_take * models.gas_plant.lpg_ncv_gj_t;
        let total_cents = (energy_gj * cents_per_gj).round() as Cents;

        if total_cents <= 0 || (sales_take <= 0.0 && lpg_take <= 0.0) {
            return Ok(GasSettlementReport::default());
        }

        let shares: Vec<(Holder, Cents)> = match buyer {
            Some(buyer_id) => vec![(Holder::Person(buyer_id.to_string()), total_cents)],
            None => split_by_share(total_cents, &economy.owners),
        };

        for (payer, share) in &shares {
            let held = economy.ledger.balance(payer);
            if held < *share {
                return Err(MoneyError::Insufficient {
                    holder: payer.clone(),
                    held,
                    asked: *share,
                }
                .into());
            }
        }
        for (payer, share) in &shares {
            if *share > 0 {
                economy
                    .ledger
                    .transfer(at_s, payer, &seller, *share, "sales gas and LPG")?;
            }
        }
        if let Some(company) = economy.enterprises.iter_mut().find(|e| e.name == PETROLEUM) {
            company.book_income(total_cents);
        }
        economy.ledger.audit()?;

        let delivery =
            self.gas
                .deliver_to_town_use(&models.gas_plant, sales_take, lpg_take, ledger);
        Ok(GasSettlementReport {
            delivery,
            total_cents,
            settled: true,
        })
    }
}

/// Result of delivering and settling sales gas and LPG into `IslandEconomy`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct GasSettlementReport {
    pub delivery: GasDelivery,
    pub total_cents: Cents,
    pub settled: bool,
}
