//! A topping refinery (Phase 4b Task 5, core).
//!
//! Crude is distilled into the cuts of a published assay, the Equinor Troll
//! Blend's atmospheric cuts by weight (`troll_atmospheric_cut_yields`), and
//! each cut is a product by where it boils, against New Zealand's fuel
//! specifications (Engine Fuel Specifications Regulations 2011, as amended
//! to 2026):
//!
//! - the light gases (to C4) are refinery gas;
//! - cuts boiling off by petrol's 210 °C final boiling point are naphtha.
//!   Straight-run naphtha is not petrol: its octane needs a reformer,
//!   which this plant does not have (D16);
//! - cuts boiling off by diesel's 360 °C T95 are diesel-range distillate;
//! - the rest is atmospheric residue.
//!
//! The plant runs on its own crude. Refining uses 606 MJ per barrel, the
//! world's volume-weighted average (Jing et al. 2020); the plant burns its
//! refinery gas first and residue for the rest, at IPCC 2006's calorific
//! values (Vol. 2, Table 1.2), so its fuel is about a tenth of the crude,
//! as Downey's 8-12% has it. The burned carbon leaves as CO₂, binding
//! oxygen. Each product carries IPCC's carbon content for its kind (Table
//! 1.3), scaled by one factor so the products and the fuel hold exactly
//! the crude's carbon; the factor is reported and is close to one.

use serde::{Deserialize, Serialize};

use mk_core::flux::{FluxEntry, FluxKind, Ledger, Reservoir};

use super::petroleum::{MissingReference, BARREL_M3};
use crate::conservation::O2_PER_CARBON;
use crate::validation::{ReferenceDomain, ReferenceLibrary, ReferenceTable};

/// What a cut becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Product {
    RefineryGas,
    Naphtha,
    Distillate,
    Residue,
}

pub const PRODUCTS: [Product; 4] = [
    Product::RefineryGas,
    Product::Naphtha,
    Product::Distillate,
    Product::Residue,
];

impl Product {
    pub const fn index(self) -> usize {
        match self {
            Self::RefineryGas => 0,
            Self::Naphtha => 1,
            Self::Distillate => 2,
            Self::Residue => 3,
        }
    }

    /// The IPCC 2006 fuel row whose calorific value and carbon content the
    /// product takes.
    fn ipcc_row(self) -> &'static str {
        match self {
            Self::RefineryGas => "Refinery Gas",
            Self::Naphtha => "Naphtha",
            Self::Distillate => "Gas/Diesel Oil",
            Self::Residue => "Residual Fuel Oil",
        }
    }
}

/// One cut of the assay.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub label: String,
    /// Where it stops boiling (°C); `None` for the light gases' cut, which
    /// the assay names by carbon number, and infinite for the residue.
    pub end_c: Option<f64>,
    /// Share of the crude by weight.
    pub weight_fraction: f64,
}

/// Rounded assay yields are accepted within 0.01 percentage points of 100%.
const ASSAY_YIELD_SUM_TOLERANCE_FRACTION: f64 = 0.0001;

/// Reject invalid assay weights before they can be normalised into plausible-looking
/// product fractions. The source reports percentages rounded to three decimals.
fn validate_assay_yields(cuts: &[Cut]) -> Result<(), MissingReference> {
    if cuts.is_empty() {
        return Err(MissingReference(
            "troll_atmospheric_cut_yields: assay contains no cuts".into(),
        ));
    }

    let mut total = 0.0;
    for cut in cuts {
        if !cut.weight_fraction.is_finite()
            || cut.weight_fraction < 0.0
            || cut.weight_fraction > 1.0
        {
            return Err(MissingReference(format!(
                "troll_atmospheric_cut_yields/{}: yield must be finite and between 0 and 100 wt%",
                cut.label
            )));
        }
        total += cut.weight_fraction;
    }

    if !total.is_finite() || (total - 1.0).abs() > ASSAY_YIELD_SUM_TOLERANCE_FRACTION {
        return Err(MissingReference(format!(
            "troll_atmospheric_cut_yields: weight yields sum to {:.6}%, expected 100% ± 0.01 percentage points",
            total * 100.0
        )));
    }

    Ok(())
}

/// The end temperature of an assay cut from its label: `IBP-C4` is the
/// light gases; `a-b C` ends at `b`; `C5-65 C` at 65; `370 C-FBP` boils to
/// the end.
fn cut_end_c(label: &str) -> Result<Option<f64>, String> {
    let invalid = || format!("invalid refinery cut label: {label}");
    let head = label.split(" (").next().unwrap_or(label).trim();

    // The assay's light-gas cut is the only valid cut without a numeric end point.
    if head == "IBP-C4" {
        return Ok(None);
    }

    // The atmospheric residue is the only valid infinite-end cut.
    if let Some(start) = head.strip_suffix(" C-FBP") {
        let start = start.parse::<f64>().map_err(|_| invalid())?;
        if !start.is_finite() || start < 0.0 {
            return Err(invalid());
        }
        return Ok(Some(f64::INFINITY));
    }

    let range = head.strip_suffix(" C").ok_or_else(invalid)?;
    let (start, end) = range.split_once('-').ok_or_else(invalid)?;
    let start = start
        .strip_prefix('C')
        .unwrap_or(start)
        .trim()
        .parse::<f64>()
        .map_err(|_| invalid())?;
    let end = end.trim().parse::<f64>().map_err(|_| invalid())?;
    if !start.is_finite() || !end.is_finite() || start < 0.0 || end <= start {
        return Err(invalid());
    }

    Ok(Some(end))
}

/// The reference numbers the refinery runs on.
#[derive(Debug, Clone, PartialEq)]
pub struct RefineryModel {
    pub cuts: Vec<Cut>,
    pub crude_density_t_m3: f64,
    /// Crude's carbon (kg C per kg).
    pub crude_carbon_per_kg: f64,
    pub energy_mj_per_bbl: f64,
    pub petrol_final_boiling_c: f64,
    pub diesel_t95_c: f64,
    /// C5+ reformate yield (wt% / 100) for a semi-regenerative catalytic reformer
    /// upgrading straight-run naphtha to motor petrol.
    pub reformate_yield_wt_fraction: f64,
    /// Per product: net calorific value (GJ/t) and carbon (kg C per kg).
    ncv_gj_t: [f64; 4],
    carbon_per_kg: [f64; 4],
}

impl RefineryModel {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, MissingReference> {
        let item = |key: &str| {
            library
                .item(ReferenceDomain::Industry, key)
                .ok_or_else(|| MissingReference(key.into()))
        };
        let table = |key: &str| -> Result<ReferenceTable, MissingReference> {
            item(key)?
                .table()
                .cloned()
                .ok_or_else(|| MissingReference(key.into()))
        };
        let point = |key: &str| {
            item(key)?
                .point()
                .ok_or_else(|| MissingReference(key.into()))
        };
        let assay = table("troll_atmospheric_cut_yields")?;
        let cuts = assay
            .rows
            .iter()
            .map(|r| {
                let weight = assay
                    .get(&r.label, "yield_wt_pct")
                    .ok_or_else(|| MissingReference(format!("cut {}", r.label)))?;
                Ok(Cut {
                    label: r.label.clone(),
                    end_c: cut_end_c(&r.label).map_err(MissingReference)?,
                    weight_fraction: weight / 100.0,
                })
            })
            .collect::<Result<Vec<_>, MissingReference>>()?;
        validate_assay_yields(&cuts)?;
        let ipcc = table("ipcc_ncv_and_carbon_content")?;
        let cell = |row: &str, column: &str| {
            ipcc.get(row, column)
                .ok_or_else(|| MissingReference(format!("ipcc_ncv_and_carbon_content/{row}")))
        };
        let mut ncv_gj_t = [0.0; 4];
        let mut carbon_per_kg = [0.0; 4];
        for (k, p) in PRODUCTS.iter().enumerate() {
            ncv_gj_t[k] = cell(p.ipcc_row(), "ncv_tj_per_gg")?;
            carbon_per_kg[k] = ncv_gj_t[k] * cell(p.ipcc_row(), "carbon_kg_per_gj")? / 1_000.0;
        }
        let reformer = table("catalytic_reformate_yield_wt_semiregen")?;
        let reform_min = reformer
            .get("reformate_yield_wt_pct", "min")
            .ok_or_else(|| MissingReference("catalytic_reformate_yield_wt_semiregen/min".into()))?;
        let reform_max = reformer
            .get("reformate_yield_wt_pct", "max")
            .ok_or_else(|| MissingReference("catalytic_reformate_yield_wt_semiregen/max".into()))?;
        let reformate_yield_wt_fraction = (reform_min + reform_max) / 2.0 / 100.0;
        if !reformate_yield_wt_fraction.is_finite()
            || reformate_yield_wt_fraction <= 0.0
            || reformate_yield_wt_fraction >= 1.0
        {
            return Err(MissingReference(
                "catalytic_reformate_yield_wt_semiregen: yield must be in (0, 100) wt%".into(),
            ));
        }
        Ok(Self {
            cuts,
            crude_density_t_m3: point("troll_density_15c")?,
            crude_carbon_per_kg: cell("Crude Oil", "ncv_tj_per_gg")?
                * cell("Crude Oil", "carbon_kg_per_gj")?
                / 1_000.0,
            energy_mj_per_bbl: point("refinery_energy_use_global")?,
            petrol_final_boiling_c: point("petrol_final_boiling_point_max")?,
            diesel_t95_c: point("diesel_t95_max")?,
            reformate_yield_wt_fraction,
            ncv_gj_t,
            carbon_per_kg,
        })
    }

    pub fn load_default() -> Result<Self, MissingReference> {
        let library = ReferenceLibrary::load(&crate::validation::default_reference_dir())
            .map_err(|e| MissingReference(e.to_string()))?;
        Self::from_reference(&library)
    }

    /// IPCC's carbon (kg C per kg) for a product, before a run's scale.
    pub fn carbon_per_kg(&self, product: Product) -> f64 {
        self.carbon_per_kg[product.index()]
    }

    /// The product a cut is.
    pub fn product_of(&self, cut: &Cut) -> Product {
        match cut.end_c {
            None => Product::RefineryGas,
            Some(end) if end <= self.petrol_final_boiling_c => Product::Naphtha,
            Some(end) if end <= self.diesel_t95_c => Product::Distillate,
            Some(_) => Product::Residue,
        }
    }

    /// Each product's share of the crude by weight, as distilled.
    pub fn distilled_fractions(&self) -> [f64; 4] {
        let mut shares = [0.0; 4];
        let total: f64 = self.cuts.iter().map(|c| c.weight_fraction).sum();
        for cut in &self.cuts {
            let k = PRODUCTS
                .iter()
                .position(|p| *p == self.product_of(cut))
                .expect("every product is listed");
            shares[k] += cut.weight_fraction / total;
        }
        shares
    }
}

/// What one batch of crude made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefineryRun {
    pub crude_t: f64,
    /// Product made, by [`PRODUCTS`] order (t).
    pub products_t: [f64; 4],
    /// Burned as the plant's fuel (t): refinery gas, then residue.
    pub fuel_gas_t: f64,
    pub fuel_residue_t: f64,
    /// Carbon burned to CO₂ (kg C).
    pub burned_kgc: f64,
    /// The factor on IPCC's product carbon contents that closes the
    /// crude's carbon.
    pub carbon_scale: f64,
}

impl RefineryRun {
    pub fn product_t(&self, product: Product) -> f64 {
        self.products_t[product.index()]
    }
}

/// Refine `crude_m3` of crude, booking the fuel's carbon and oxygen in
/// `ledger`. The crude's carbon is already material; only what is burned
/// moves.
pub fn refine(model: &RefineryModel, crude_m3: f64, ledger: &mut Ledger) -> RefineryRun {
    let crude_m3 = crude_m3.max(0.0);
    let crude_t = crude_m3 * model.crude_density_t_m3;
    let distilled = model.distilled_fractions();
    let mut made: [f64; 4] = std::array::from_fn(|k| distilled[k] * crude_t);
    // Fuel: refinery gas first, residue for the rest of the energy.
    let energy_gj = crude_m3 / BARREL_M3 * model.energy_mj_per_bbl / 1_000.0;
    let (gas, residue) = (0, 3);
    let fuel_gas_t = made[gas].min(energy_gj / model.ncv_gj_t[gas]);
    let left_gj = (energy_gj - fuel_gas_t * model.ncv_gj_t[gas]).max(0.0);
    let fuel_residue_t = made[residue].min(left_gj / model.ncv_gj_t[residue]);
    made[gas] -= fuel_gas_t;
    made[residue] -= fuel_residue_t;
    // One factor on every IPCC content so the carbon closes.
    let raw_kgc = |tonnes: f64, k: usize| tonnes * 1_000.0 * model.carbon_per_kg[k];
    let raw_total: f64 = (0..4).map(|k| raw_kgc(made[k], k)).sum::<f64>()
        + raw_kgc(fuel_gas_t, gas)
        + raw_kgc(fuel_residue_t, residue);
    let crude_kgc = crude_t * 1_000.0 * model.crude_carbon_per_kg;
    let carbon_scale = if raw_total > 0.0 {
        crude_kgc / raw_total
    } else {
        1.0
    };
    let burned_kgc = (raw_kgc(fuel_gas_t, gas) + raw_kgc(fuel_residue_t, residue)) * carbon_scale;
    if burned_kgc > 0.0 {
        ledger.push(FluxEntry::new(
            Reservoir::MaterialCarbon,
            Reservoir::AtmosCO2,
            burned_kgc,
            FluxKind::Carbon,
        ));
        ledger.push(FluxEntry::new(
            Reservoir::AtmosO2,
            Reservoir::AtmosCO2,
            burned_kgc * O2_PER_CARBON,
            FluxKind::Oxygen,
        ));
    }
    RefineryRun {
        crude_t,
        products_t: made,
        fuel_gas_t,
        fuel_residue_t,
        burned_kgc,
        carbon_scale,
    }
}

/// Carbon (kg C) in a run's products, on the run's own scale.
pub fn products_kgc(model: &RefineryModel, run: &RefineryRun) -> f64 {
    (0..4)
        .map(|k| run.products_t[k] * 1_000.0 * model.carbon_per_kg[k])
        .sum::<f64>()
        * run.carbon_scale
}

/// Output of upgrading straight-run naphtha through a semi-regenerative
/// catalytic reformer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ReformRun {
    pub naphtha_t: f64,
    pub petrol_t: f64,
    pub offgas_t: f64,
    pub petrol_kgc: f64,
    pub offgas_kgc: f64,
}

/// Upgrade straight-run naphtha through a semi-regenerative catalytic reformer
/// into motor petrol (reformate) and light off-gas, conserving total mass and
/// carbon exactly.
pub fn reform_naphtha(model: &RefineryModel, naphtha_t: f64, naphtha_kgc: f64) -> ReformRun {
    if !naphtha_t.is_finite() || naphtha_t <= 0.0 || !naphtha_kgc.is_finite() || naphtha_kgc < 0.0 {
        return ReformRun::default();
    }
    let petrol_t = naphtha_t * model.reformate_yield_wt_fraction;
    let offgas_t = (naphtha_t - petrol_t).max(0.0);
    let petrol_weight = petrol_t * model.carbon_per_kg(Product::Naphtha);
    let offgas_weight = offgas_t * model.carbon_per_kg(Product::RefineryGas);
    let weight_sum = petrol_weight + offgas_weight;
    let petrol_kgc = if weight_sum > 0.0 {
        naphtha_kgc * petrol_weight / weight_sum
    } else {
        0.0
    };
    let offgas_kgc = naphtha_kgc - petrol_kgc;
    ReformRun {
        naphtha_t,
        petrol_t,
        offgas_t,
        petrol_kgc,
        offgas_kgc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_labels_give_their_end_temperatures() {
        assert_eq!(
            cut_end_c("IBP-C4 (C1-C4 gases incl. LPG range)").unwrap(),
            None
        );
        assert_eq!(cut_end_c("C5-65 C (light naphtha)").unwrap(), Some(65.0));
        assert_eq!(cut_end_c("150-200 C").unwrap(), Some(200.0));
        assert_eq!(
            cut_end_c("370 C-FBP (residue)").unwrap(),
            Some(f64::INFINITY)
        );
    }

    #[test]
    fn unknown_or_malformed_cut_labels_are_rejected() {
        for label in ["IBP-C5", "mystery cut", "100-50 C", "not-a-number C-FBP"] {
            assert!(
                cut_end_c(label).is_err(),
                "accepted invalid cut label {label:?}"
            );
        }
    }
    #[test]
    fn assay_yields_must_be_finite_nonnegative_and_close_to_one_hundred_percent() {
        let cut = |label: &str, weight_fraction: f64| Cut {
            label: label.into(),
            end_c: Some(100.0),
            weight_fraction,
        };

        assert!(validate_assay_yields(&[cut("a", 0.4), cut("b", 0.60001)]).is_ok());

        let invalid = [
            Vec::new(),
            vec![cut("negative", -0.01), cut("positive", 1.01)],
            vec![cut("not-finite", f64::NAN)],
            vec![cut("underweight", 0.99)],
            vec![cut("overweight", 1.01)],
        ];
        for cuts in invalid {
            assert!(validate_assay_yields(&cuts).is_err(), "accepted {cuts:?}");
        }
    }

    #[test]
    fn product_index_matches_products_array_order() {
        for (i, product) in PRODUCTS.iter().enumerate() {
            assert_eq!(product.index(), i);
        }
    }
}
