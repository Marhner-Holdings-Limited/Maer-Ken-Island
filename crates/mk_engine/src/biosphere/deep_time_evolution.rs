use crate::biosphere::evolution::Species;
use crate::biosphere::genetics::Genome;
/// Phase 4 Deep-Time Evolution
use mk_core::rng::{RngKey, RngRegistry, SubsystemId};
use serde::{Deserialize, Serialize};

// Phase 4 locked evolution inputs
pub const BASELINE_MUTATION_PRESSURE: f64 = 1.0e-6;
pub const STRESS_MUTATION_AMPLIFICATION_CEILING: f64 = 3.4;
pub const SELECTION_RESPONSE_GAIN: f64 = 0.18;
pub const TRAIT_DRIFT_DAMPING: f64 = 0.07;
pub const ISOLATION_THRESHOLD: f64 = 0.78;
pub const DIVERGENCE_THRESHOLD: f64 = 0.34;
pub const MINIMUM_SPECIATION_TIMESCALE_YEARS: f64 = 18000.0;
pub const MAX_ADAPTIVE_RADIATION_AMPLIFICATION: f64 = 2.8;
pub const RECOVERY_DELAY_BASELINE_YEARS: f64 = 340.0;
pub const DEEP_COLLAPSE_RECOVERY_TIMELINE_YEARS: f64 = 4200.0;

/// Background per-year hazard rate for a stochastic extinction-trigger event.
/// This crate has no population-growth mechanism (population only shrinks via
/// selection/mortality or drifts by a small +/-1%; the only source of new
/// individuals is speciation, itself gated by `MINIMUM_SPECIATION_TIMESCALE_YEARS`).
/// A per-step probability that scales linearly with `dt_years` (`rate * dt_years`)
/// blows past 1.0 for large coarse-sampling steps and, worse, fires so often at
/// realistic step sizes that the biosphere is driven to total, irreversible
/// extinction well before a 100kyr verification horizon completes. Using the
/// proper Poisson survival form `1 - exp(-rate * dt_years)` keeps the
/// per-step probability bounded in (0, 1) for any `dt_years`, and this rate is
/// tuned so a 100kyr run sees a small number of background extinction events
/// (enough to satisfy the "extinction_count > 0" Phase 6 gate) without wiping
/// out the biosphere long before the horizon ends.
pub const EXTINCTION_HAZARD_RATE_PER_YEAR: f64 = 3.0e-5;

/// Sub-sampling granularity for the extinction hazard, in years.
///
/// The Phase 6 bounded-artifacts verification profile samples ~200 coarse
/// steps regardless of horizon length, so `dt_years` per call scales with
/// the horizon (500y at 100kyr, up to 50,000y at 10myr). Evaluating the
/// Poisson trigger probability once against the *whole* `dt_years` chunk
/// still saturates near-certain at large step sizes (e.g. ~78% at
/// dt_years=50,000), which reproduces the same total-biosphere-collapse
/// failure this rate was tuned to avoid, just via a larger step. Splitting
/// each call into fixed-size sub-steps and rolling an independent trial per
/// sub-step keeps the per-trial probability at the same (tested-safe)
/// magnitude regardless of how coarsely the caller samples, while the
/// expected event count still scales correctly with total elapsed time.
pub const EXTINCTION_SUBSTEP_YEARS: f64 = 500.0;

/// Intrinsic per-year population growth rate toward a species' carrying
/// capacity (logistic growth). This model previously had no growth term at
/// all — population could only shrink (selection pressure, extinction
/// mortality) or drift by a trivial +/-1%, so any sustained positive
/// extinction hazard eventually drove every species to zero given a long
/// enough horizon, no matter how low the hazard rate was tuned. Chosen so a
/// species recovers substantially within a few thousand years after a
/// mortality event, matching the order of magnitude of
/// `DEEP_COLLAPSE_RECOVERY_TIMELINE_YEARS` already used elsewhere in this
/// module for post-extinction recovery pacing.
pub const POPULATION_INTRINSIC_GROWTH_RATE_PER_YEAR: f64 = 0.005;

/// Deep-time evolution system
/// NOTE: `step_evolution_processes` stages this state with an explicit field list.
/// When adding a mutable field, update both its staging initializer and commit block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeepTimeEvolution {
    pub current_time_years: f64,
    pub last_speciation_times: Vec<(u64, f64)>,
    pub extinction_events: Vec<ExtinctionEvent>,
    pub recovery_state: RecoveryState,
    pub intelligence_regression_active: bool,
    pub adaptive_radiation_potential: f64,
    /// Per-species carrying capacity for logistic population growth, keyed
    /// by `species_id`. Recorded the first time a species is observed (its
    /// starting/natural population), so growth recovers a species toward its
    /// own baseline after a mortality event rather than toward an unrelated
    /// external quantity. `geographic_range` was considered as the capacity
    /// basis but is on a wildly different numeric scale than
    /// `population_size` in this codebase (~0.2-0.8 vs. hundreds of
    /// thousands), so using it collapsed every population toward
    /// near-zero instead of supporting growth.
    ///
    /// Ordered map so the serialized state (and therefore the world hash)
    /// is independent of hash-map iteration order.
    pub carrying_capacities: std::collections::BTreeMap<u64, f64>,
    /// Number of evolution steps taken. Keys every RNG draw, so each step —
    /// however small its `dt_years` — draws fresh values instead of reusing
    /// the draws of every other step within the same simulated year.
    #[serde(default)]
    pub step_index: u64,
}

/// Extinction event for Phase 4
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtinctionEvent {
    pub event_id: u64,
    pub start_time_years: f64,
    pub duration_years: f64,
    pub severity: ExtinctionSeverity,
    pub affected_species: Vec<u64>,
}

/// Extinction severity levels
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ExtinctionSeverity {
    Background,
    Minor,
    Moderate,
    Major,
    Mass,
}

/// Recovery state after extinction
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryState {
    pub time_since_extinction_years: f64,
    pub recovery_rate_multiplier: f64,
    pub available_niches: u32,
    pub adaptive_radiation_potential: f64,
}

/// Validate the upstream geographic-range fraction before any evolution state changes.
///
/// The biosphere templates express range as a fraction of planetary surface, so
/// every live species must occupy a finite, non-zero share no greater than one.
fn drifted_geographic_range(
    species_id: u64,
    current: f64,
    drift_factor: f64,
) -> Result<f64, String> {
    if !current.is_finite() || current <= 0.0 || current > 1.0 {
        return Err(format!(
            "Species {species_id} has invalid geographic range {current:?}; expected a finite fraction in (0, 1]"
        ));
    }
    let next = current * (1.0 + drift_factor);
    if !next.is_finite() || next <= 0.0 {
        return Err(format!(
            "Species {species_id} geographic-range drift produced invalid fraction {next:?}"
        ));
    }
    Ok(next.min(1.0))
}

fn validate_geographic_ranges(species: &[Species]) -> Result<(), String> {
    for sp in species {
        drifted_geographic_range(sp.species_id, sp.geographic_range, 0.0)?;
    }
    Ok(())
}

/// The live climate integration supplies a normalised global stress in [0, 1].
/// Reject invalid direct inputs instead of allowing NaN to collapse population
/// arithmetic or out-of-domain values to distort mutation and selection.
fn validate_environmental_stress(value: f64) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err("environmental stress must be finite and within [0, 1]".to_string());
    }
    Ok(())
}

impl DeepTimeEvolution {
    fn rng_key(&self, salt: u32) -> RngKey {
        RngKey::new(SubsystemId::Biosphere, salt, 0, self.step_index)
    }

    /// Like `rng_key`, but with an explicit epoch component so a single
    /// coarse `dt_years` step can be sub-sampled into several independent,
    /// deterministic trials (see `EXTINCTION_SUBSTEP_YEARS`).
    fn rng_key_epoch(&self, salt: u32, epoch: u32) -> RngKey {
        RngKey::new(SubsystemId::Biosphere, salt, epoch, self.step_index)
    }

    pub fn new() -> Self {
        Self {
            current_time_years: 0.0,
            last_speciation_times: Vec::new(),
            extinction_events: Vec::new(),
            recovery_state: RecoveryState {
                time_since_extinction_years: 0.0,
                recovery_rate_multiplier: 1.0,
                available_niches: 1000,
                adaptive_radiation_potential: 1.0,
            },
            intelligence_regression_active: false,
            adaptive_radiation_potential: 1.0,
            carrying_capacities: std::collections::BTreeMap::new(),
            step_index: 0,
        }
    }

    pub fn step_deep_time_evolution(
        &mut self,
        species: &mut Vec<Species>,
        dt_years: f64,
        environmental_stress: f64,
        rng: &mut RngRegistry,
    ) -> Result<Vec<String>, String> {
        let mut events =
            self.step_evolution_processes(species, dt_years, environmental_stress, rng)?;
        events.extend(self.step_extinction_processes(species, dt_years, rng));
        Ok(events)
    }

    /// Everything except extinction: population growth, mutation,
    /// selection, drift, speciation, intelligence regression and recovery
    /// dynamics, advancing the model's clock by `dt_years`.
    ///
    /// The per-step preflight deliberately excludes append-only histories to
    /// avoid rescanning them every tick. Call `validate` first when stepping
    /// restored or externally-mutated state; snapshot restore paths do this.
    pub fn step_evolution_processes(
        &mut self,
        species: &mut Vec<Species>,
        dt_years: f64,
        environmental_stress: f64,
        rng: &mut RngRegistry,
    ) -> Result<Vec<String>, String> {
        if !dt_years.is_finite() || dt_years < 0.0 {
            return Err("deep-time step duration must be finite and non-negative".to_string());
        }
        // The world integration normalises climate stress to [0, 1]. Keep the
        // same fail-fast contract for direct engine callers before cloning or
        // staging any state.
        validate_environmental_stress(environmental_stress)?;
        self.validate_evolution_step_state(species)?;

        let next_recovery_time = self.recovery_state.time_since_extinction_years + dt_years;
        if !next_recovery_time.is_finite() {
            return Err("deep-time recovery clock overflowed".to_string());
        }

        // Mutation and drift can fail after earlier phases have changed the
        // clock, carrying capacities, genomes or populations. Stage mutable
        // per-step state only. Both extinction_events and last_speciation_times
        // are append-only histories: keep them in the original state for reads
        // and stage only newly-created speciation timestamps. Cloning either
        // history on every tick would make long-horizon runtime grow with the
        // accumulated log rather than the current step's working set.
        let mut staged_evolution = Self {
            current_time_years: self.current_time_years,
            last_speciation_times: Vec::new(),
            extinction_events: Vec::new(),
            recovery_state: self.recovery_state.clone(),
            intelligence_regression_active: self.intelligence_regression_active,
            adaptive_radiation_potential: self.adaptive_radiation_potential,
            carrying_capacities: self.carrying_capacities.clone(),
            step_index: self.step_index,
        };
        let mut staged_species = species.clone();
        let mut staged_rng = rng.clone();

        let events = staged_evolution.step_evolution_processes_inner(
            &mut staged_species,
            dt_years,
            environmental_stress,
            &self.last_speciation_times,
            &mut staged_rng,
        )?;

        // Commit only fields owned by this evolution pipeline. Both original
        // append-only histories remain in place; only newly-created speciation
        // timestamps from the staging object are appended after success.
        self.current_time_years = staged_evolution.current_time_years;
        self.last_speciation_times
            .extend(staged_evolution.last_speciation_times);
        self.recovery_state = staged_evolution.recovery_state;
        self.intelligence_regression_active = staged_evolution.intelligence_regression_active;
        self.adaptive_radiation_potential = staged_evolution.adaptive_radiation_potential;
        self.carrying_capacities = staged_evolution.carrying_capacities;
        self.step_index = staged_evolution.step_index;
        *species = staged_species;
        *rng = staged_rng;
        Ok(events)
    }

    fn step_evolution_processes_inner(
        &mut self,
        species: &mut Vec<Species>,
        dt_years: f64,
        environmental_stress: f64,
        prior_speciation_history: &[(u64, f64)],
        rng: &mut RngRegistry,
    ) -> Result<Vec<String>, String> {
        if !dt_years.is_finite() || dt_years < 0.0 {
            return Err("deep-time step duration must be finite and non-negative".to_string());
        }
        validate_geographic_ranges(species)?;
        if !self.current_time_years.is_finite() || self.current_time_years < 0.0 {
            return Err("deep-time clock must be finite and non-negative".to_string());
        }
        let next_time_years = self.current_time_years + dt_years;
        if !next_time_years.is_finite() {
            return Err("deep-time clock overflowed".to_string());
        }
        let next_step_index = self
            .step_index
            .checked_add(1)
            .ok_or_else(|| "deep-time step index overflowed".to_string())?;

        let mut events = Vec::new();

        self.step_index = next_step_index;
        self.current_time_years = next_time_years;

        // Apply population growth toward each species' carrying capacity.
        // This is the only counterbalance to mortality (selection pressure,
        // extinction events) in this model; without it, any sustained
        // positive extinction hazard drives every species to zero given a
        // long enough horizon, regardless of how low the hazard rate is
        // tuned (see EXTINCTION_HAZARD_RATE_PER_YEAR).
        self.apply_population_growth(species, dt_years);

        // Apply mutation pressure
        self.apply_mutations(species, dt_years, environmental_stress, rng)?;

        // Apply selection pressure
        self.apply_selection(species, dt_years, environmental_stress, rng);

        // Apply genetic drift
        self.apply_drift(species, dt_years, rng)?;

        // Check for speciation
        self.process_speciation(
            species,
            dt_years,
            rng,
            &mut events,
            prior_speciation_history,
        );

        // Apply intelligence regression
        self.apply_intelligence_regression(species, dt_years, &mut events);

        // Update recovery dynamics
        self.update_recovery_dynamics(dt_years, &mut events);

        Ok(events)
    }

    /// Stochastic extinction-trigger events over the `dt_years` just
    /// advanced by [`Self::step_evolution_processes`].
    pub fn step_extinction_processes(
        &mut self,
        species: &mut Vec<Species>,
        dt_years: f64,
        rng: &mut RngRegistry,
    ) -> Vec<String> {
        let mut events = Vec::new();
        self.process_extinction_events(species, dt_years, rng, &mut events);
        events
    }

    fn apply_mutations(
        &self,
        species: &mut [Species],
        dt_years: f64,
        environmental_stress: f64,
        rng: &mut RngRegistry,
    ) -> Result<(), String> {
        let mutation_rate = BASELINE_MUTATION_PRESSURE
            * (1.0 + environmental_stress * (STRESS_MUTATION_AMPLIFICATION_CEILING - 1.0))
                .min(STRESS_MUTATION_AMPLIFICATION_CEILING);

        // Mutations arrive as a Poisson process at `mutation_rate` per year,
        // so the chance of at least one over the step is `1 − e^(−rate·dt)`.
        // The linear `rate·dt` overstates it for long steps and passes 1.
        let mutation_probability = -(-mutation_rate * dt_years.max(0.0)).exp_m1();
        for sp in species.iter_mut() {
            if rng.gen_f64_01(self.rng_key(sp.species_id as u32)) < mutation_probability {
                self.mutate_genome(&mut sp.representative_genome, sp.species_id as u32, rng)?;

                if sp.representative_genome.intelligence_index()
                    > crate::biosphere::genetics::PRE_SAPIENT_CEILING
                {
                    return Err(format!(
                        "Species {} exceeded intelligence ceiling",
                        sp.species_id
                    ));
                }
            }
        }

        Ok(())
    }

    fn mutate_genome(
        &self,
        genome: &mut Genome,
        lineage: u32,
        rng: &mut RngRegistry,
    ) -> Result<(), String> {
        let key = |salt: u32| self.rng_key_epoch(salt, lineage);
        match rng.gen_u32(key(10_001)) % 4 {
            0 => {
                let delta = rng.gen_i32_range(key(10_002), -1, 2) as i8;
                genome.structural.size_modifier =
                    (genome.structural.size_modifier as i8 + delta).clamp(0, 15) as u8;
            }
            1 => {
                let delta = rng.gen_i32_range(key(10_003), -1, 2) as i8;
                genome.metabolic.basal_rate =
                    (genome.metabolic.basal_rate as i8 + delta).clamp(0, 15) as u8;
            }
            2 => {
                let delta = rng.gen_i32_range(key(10_004), -1, 2) as i8;
                genome.sensory.visual_bandwidth =
                    (genome.sensory.visual_bandwidth as i8 + delta).clamp(0, 15) as u8;
            }
            3 if rng.gen_f64_01(key(10_005)) < 0.1 => {
                genome.neural.processing_capacity =
                    (genome.neural.processing_capacity as i8 - 1).max(0) as u8;
            }
            _ => {}
        }

        Ok(())
    }

    /// Logistic population growth toward carrying capacity, using the
    /// closed-form solution (not forward-Euler) so it stays numerically
    /// stable for any `dt_years` — including the 50,000-year coarse steps
    /// used by the 10myr bounded-artifacts verification profile, where a
    /// naive `N += r*N*(1-N/K)*dt` update would overshoot wildly since
    /// `r*dt` exceeds the stability bound for such large steps.
    fn apply_population_growth(&mut self, species: &mut [Species], dt_years: f64) {
        for sp in species.iter_mut() {
            let n0 = sp.population_size as f64;
            if n0 <= 0.0 {
                continue;
            }
            let capacity = *self
                .carrying_capacities
                .entry(sp.species_id)
                .or_insert_with(|| n0.max(1.0));

            // Use the decaying-exponential form of the logistic solution.
            // exp(+r·dt) overflows for long but finite horizons, turning
            // inf/inf into NaN and collapsing the population to one.
            let decay = (-POPULATION_INTRINSIC_GROWTH_RATE_PER_YEAR * dt_years).exp();
            let capacity_to_initial_ratio = capacity / n0;
            let denominator = 1.0 + (capacity_to_initial_ratio - 1.0) * decay;
            let n_t = capacity / denominator;
            sp.population_size = n_t.max(1.0).round() as u64;
        }
    }

    fn apply_selection(
        &self,
        species: &mut [Species],
        dt_years: f64,
        environmental_stress: f64,
        _rng: &mut RngRegistry,
    ) {
        for sp in species.iter_mut() {
            let fitness = self.calculate_fitness(sp, environmental_stress);
            let selection_pressure =
                SELECTION_RESPONSE_GAIN * environmental_stress * (1.0 - fitness);
            // Selection removes the unfit at `selection_pressure · 10⁻⁴` per
            // year, compounded over the step (the closed form, so a long step
            // cannot overshoot), and rounded rather than truncated so short
            // steps carry no downward bias of one individual per step.
            let removal_rate = selection_pressure * 0.0001;
            let surviving = (-removal_rate * dt_years.max(0.0)).exp();
            sp.population_size = (sp.population_size as f64 * surviving).round().max(1.0) as u64;
        }
    }

    fn calculate_fitness(&self, species: &Species, environmental_stress: f64) -> f64 {
        let size_fitness = match species.representative_genome.structural.size_modifier {
            0..=5 => {
                if environmental_stress < 0.5 {
                    0.8
                } else {
                    0.4
                }
            }
            6..=10 => {
                if environmental_stress < 0.7 {
                    0.9
                } else {
                    0.3
                }
            }
            _ => {
                if environmental_stress < 0.3 {
                    0.7
                } else {
                    0.2
                }
            }
        };

        let intelligence_penalty =
            species.representative_genome.intelligence_index() * environmental_stress * 0.5;
        (size_fitness - intelligence_penalty).max(0.1f64)
    }

    /// Random drift of population and range. Drift is zero-mean noise, so
    /// its spread over an interval grows with the square root of the
    /// interval: each step's kick scales with `√dt`, which keeps a year of
    /// short steps as noisy as one yearly step.
    fn apply_drift(
        &self,
        species: &mut [Species],
        dt_years: f64,
        rng: &mut RngRegistry,
    ) -> Result<(), String> {
        let noise_scale = dt_years.sqrt();
        // RngRegistry derives each stream from its key, so these range draws
        // are repeatable and do not consume a shared mutable random stream.
        // Validate every candidate before mutating any species in this phase.
        let next_ranges = species
            .iter()
            .map(|sp| {
                let range_drift =
                    rng.gen_f64_range(self.rng_key(sp.species_id as u32 ^ 20_002), -0.005, 0.005)
                        * TRAIT_DRIFT_DAMPING
                        * noise_scale
                        * 0.0001;
                drifted_geographic_range(sp.species_id, sp.geographic_range, range_drift)
            })
            .collect::<Result<Vec<_>, _>>()?;

        for (sp, next_range) in species.iter_mut().zip(next_ranges) {
            let drift_factor =
                rng.gen_f64_range(self.rng_key(sp.species_id as u32 ^ 20_001), -0.01, 0.01)
                    * TRAIT_DRIFT_DAMPING
                    * noise_scale
                    * 0.0001;
            sp.population_size = (sp.population_size as f64 * (1.0 + drift_factor))
                .round()
                .max(1.0) as u64;
            sp.geographic_range = next_range;
        }
        Ok(())
    }

    fn process_extinction_events(
        &mut self,
        species: &mut Vec<Species>,
        dt_years: f64,
        rng: &mut RngRegistry,
        events: &mut Vec<String>,
    ) {
        // Sub-sample `dt_years` into fixed-size chunks so the per-trial
        // trigger probability stays at the tested-safe magnitude regardless
        // of how coarsely the caller samples (see EXTINCTION_SUBSTEP_YEARS).
        let n_substeps = (dt_years / EXTINCTION_SUBSTEP_YEARS).ceil().max(1.0) as u32;
        let substep_years = dt_years / n_substeps as f64;
        let trigger_probability = 1.0 - (-EXTINCTION_HAZARD_RATE_PER_YEAR * substep_years).exp();

        for substep in 0..n_substeps {
            if rng.gen_f64_01(self.rng_key_epoch(30_001, substep)) < trigger_probability {
                let severity = if rng.gen_f64_01(self.rng_key_epoch(30_002, substep)) < 0.1 {
                    ExtinctionSeverity::Mass
                } else if rng.gen_f64_01(self.rng_key_epoch(30_003, substep)) < 0.3 {
                    ExtinctionSeverity::Major
                } else {
                    ExtinctionSeverity::Moderate
                };

                let extinction_event = ExtinctionEvent {
                    event_id: rng.gen_u64(self.rng_key_epoch(30_004, substep)),
                    start_time_years: self.current_time_years + substep as f64 * substep_years,
                    duration_years: 1000.0
                        + rng.gen_f64_01(self.rng_key_epoch(30_005, substep)) * 9000.0,
                    severity: severity.clone(),
                    affected_species: species.iter().map(|s| s.species_id).collect(),
                };

                self.extinction_events.push(extinction_event.clone());
                events.push(format!("EXTINCTION EVENT: {:?}", severity));

                self.apply_extinction_effects(species, &severity, events);

                if species.is_empty() {
                    break;
                }
            }
        }
    }

    fn apply_extinction_effects(
        &mut self,
        species: &mut Vec<Species>,
        severity: &ExtinctionSeverity,
        events: &mut Vec<String>,
    ) {
        let mortality_rate = match severity {
            ExtinctionSeverity::Background => 0.01,
            ExtinctionSeverity::Minor => 0.1,
            ExtinctionSeverity::Moderate => 0.3,
            ExtinctionSeverity::Major => 0.6,
            ExtinctionSeverity::Mass => 0.9,
        };

        for sp in species.iter_mut() {
            sp.population_size =
                (sp.population_size as f64 * (1.0 - mortality_rate)).max(0.0) as u64;

            if sp.population_size == 0 {
                events.push(format!("Species {} extinct", sp.species_id));
            }
        }

        species.retain(|s| s.population_size > 0);

        if matches!(
            severity,
            ExtinctionSeverity::Major | ExtinctionSeverity::Mass
        ) {
            self.recovery_state.time_since_extinction_years = 0.0;
            self.recovery_state.available_niches = 1000;
            events.push("Recovery phase initiated".to_string());
        }
    }

    fn process_speciation(
        &mut self,
        species: &mut Vec<Species>,
        dt_years: f64,
        rng: &mut RngRegistry,
        events: &mut Vec<String>,
        prior_speciation_history: &[(u64, f64)],
    ) {
        let mut new_species = Vec::new();

        for parent in species.iter() {
            // The history is append-chronological; the cooldown must use
            // the most recent event for this parent, not its first speciation.
            let last_speciation = self
                .last_speciation_times
                .iter()
                .rev()
                .find(|(id, _)| *id == parent.species_id)
                .map(|(_, time)| *time)
                .or_else(|| {
                    prior_speciation_history
                        .iter()
                        .rev()
                        .find(|(id, _)| *id == parent.species_id)
                        .map(|(_, time)| *time)
                })
                .unwrap_or(0.0);

            if self.current_time_years - last_speciation < MINIMUM_SPECIATION_TIMESCALE_YEARS {
                continue;
            }

            let population_factor = (parent.population_size as f64 / 10000.0).min(1.0);
            let geographic_factor = (parent.geographic_range / 10000.0).min(1.0);
            let recovery_factor = self.recovery_state.adaptive_radiation_potential;

            let speciation_probability =
                0.0001 * population_factor * geographic_factor * recovery_factor * dt_years;

            if rng.gen_f64_01(self.rng_key(parent.species_id as u32 ^ 40_001))
                < speciation_probability
            {
                let mut new_genome = parent.representative_genome.clone();
                // The child lineage draws its own mutation, distinct from
                // any mutation its parent drew this step.
                let child_lineage = (parent.species_id as u32) ^ 0x5EED_0001;
                if let Err(reason) = self.mutate_genome(&mut new_genome, child_lineage, rng) {
                    // `mutate_genome` currently always returns `Ok(())` (no
                    // branch produces an `Err`), so this is defensive: if a
                    // future mutation branch ever does fail, the new
                    // species must not silently clone the parent's genome
                    // unmutated with no signal — record it in the same real
                    // event log this function already writes speciation
                    // successes into.
                    events.push(format!(
                        "Speciation: parent {} genome mutation failed ({reason}), new species created as unmutated clone",
                        parent.species_id
                    ));
                }

                let new_species_id = species.iter().map(|s| s.species_id).max().unwrap_or(0) + 1;
                let new_spec = Species::new(
                    new_species_id,
                    new_genome,
                    (parent.population_size as f64 * 0.1).max(10.0) as u64,
                    parent.geographic_range * 0.5,
                );

                new_species.push(new_spec);
                self.last_speciation_times
                    .push((parent.species_id, self.current_time_years));
                events.push(format!(
                    "Speciation: parent {} -> child {}",
                    parent.species_id, new_species_id
                ));
            }
        }

        species.extend(new_species);
    }

    fn apply_intelligence_regression(
        &mut self,
        species: &mut [Species],
        _dt_years: f64,
        events: &mut Vec<String>,
    ) {
        for sp in species.iter_mut() {
            let current_intelligence = sp.representative_genome.intelligence_index();

            if current_intelligence > crate::biosphere::genetics::PRE_SAPIENT_CEILING * 0.7
                && sp.representative_genome.neural.processing_capacity > 0
            {
                sp.representative_genome.neural.processing_capacity -= 1;
                events.push(format!(
                    "Intelligence regression in species {}",
                    sp.species_id
                ));
            }
        }
    }

    fn update_recovery_dynamics(&mut self, dt_years: f64, _events: &mut Vec<String>) {
        self.recovery_state.time_since_extinction_years += dt_years;

        let recovery_phase =
            if self.recovery_state.time_since_extinction_years < RECOVERY_DELAY_BASELINE_YEARS {
                "Immediate Aftermath"
            } else if self.recovery_state.time_since_extinction_years
                < DEEP_COLLAPSE_RECOVERY_TIMELINE_YEARS
            {
                "Recovery"
            } else {
                "Full Recovery"
            };

        if recovery_phase == "Recovery" {
            self.recovery_state.adaptive_radiation_potential =
                (self.recovery_state.time_since_extinction_years
                    / DEEP_COLLAPSE_RECOVERY_TIMELINE_YEARS
                    * MAX_ADAPTIVE_RADIATION_AMPLIFICATION)
                    .min(MAX_ADAPTIVE_RADIATION_AMPLIFICATION);
        } else if recovery_phase == "Full Recovery" {
            self.recovery_state.adaptive_radiation_potential = 1.0;
        }

        if self.recovery_state.available_niches > 0 {
            self.recovery_state.available_niches = self
                .recovery_state
                .available_niches
                .saturating_sub((dt_years * 0.0001) as u32);
        }
    }

    /// Validate mutable numeric state used by each evolution step.
    ///
    /// Append-only event and speciation histories are deliberately excluded:
    /// they are checked by `validate` at persistence boundaries. Scanning
    /// those histories on every 10-year step makes long runs scale with the
    /// accumulated history rather than the current working set.
    fn validate_evolution_step_state(&self, species: &[Species]) -> Result<(), String> {
        if !self.current_time_years.is_finite() || self.current_time_years < 0.0 {
            return Err("deep-time clock must be finite and non-negative".to_string());
        }
        if !self.adaptive_radiation_potential.is_finite() || self.adaptive_radiation_potential < 0.0
        {
            return Err("adaptive radiation potential must be finite and non-negative".to_string());
        }
        if !self.recovery_state.time_since_extinction_years.is_finite()
            || self.recovery_state.time_since_extinction_years < 0.0
        {
            return Err("recovery clock must be finite and non-negative".to_string());
        }
        if !self.recovery_state.recovery_rate_multiplier.is_finite()
            || self.recovery_state.recovery_rate_multiplier < 0.0
        {
            return Err("recovery rate multiplier must be finite and non-negative".to_string());
        }
        if !self.recovery_state.adaptive_radiation_potential.is_finite()
            || !(0.0..=MAX_ADAPTIVE_RADIATION_AMPLIFICATION)
                .contains(&self.recovery_state.adaptive_radiation_potential)
        {
            return Err(
                "recovery adaptive radiation potential must be finite and within [0, max]"
                    .to_string(),
            );
        }
        for (&species_id, &capacity) in &self.carrying_capacities {
            if !capacity.is_finite() || capacity < 1.0 || capacity > u64::MAX as f64 {
                return Err(format!(
                    "Species {species_id} has invalid carrying capacity {capacity:?}; expected a finite value in [1, u64::MAX]"
                ));
            }
        }
        validate_geographic_ranges(species)?;

        for sp in species {
            if sp.representative_genome.intelligence_index()
                > crate::biosphere::genetics::PRE_SAPIENT_CEILING
            {
                return Err(format!(
                    "Species {} exceeds intelligence ceiling",
                    sp.species_id
                ));
            }
        }

        Ok(())
    }

    /// Validate append-only histories once when persisted state is restored or audited.
    fn validate_append_only_history(&self) -> Result<(), String> {
        for event in &self.extinction_events {
            if !event.start_time_years.is_finite() || event.start_time_years < 0.0 {
                return Err(format!(
                    "Extinction event {} has an invalid start time",
                    event.event_id
                ));
            }
            if !event.duration_years.is_finite() || event.duration_years < 0.0 {
                return Err(format!(
                    "Extinction event {} has an invalid duration",
                    event.event_id
                ));
            }
            if !(event.start_time_years + event.duration_years).is_finite() {
                return Err(format!(
                    "Extinction event {} has an overflowing end time",
                    event.event_id
                ));
            }
        }

        // A speciation timestamp cannot lie beyond the persisted simulation clock.
        // These values are append-only history, so this O(history) validation is
        // performed at restore/audit boundaries rather than on every evolution tick.
        let mut times_by_species: std::collections::HashMap<u64, Vec<f64>> =
            std::collections::HashMap::new();
        let mut previous_speciation_time: Option<f64> = None;
        for &(species_id, speciation_time) in &self.last_speciation_times {
            if !speciation_time.is_finite()
                || speciation_time < 0.0
                || speciation_time > self.current_time_years
            {
                return Err(format!(
                    "Species {species_id} has an invalid speciation time"
                ));
            }
            if let Some(previous) = previous_speciation_time {
                if speciation_time < previous {
                    return Err("speciation history is not append-chronological".to_string());
                }
            }
            previous_speciation_time = Some(speciation_time);
            times_by_species
                .entry(species_id)
                .or_default()
                .push(speciation_time);
        }
        for (species_id, mut times) in times_by_species {
            times.sort_by(f64::total_cmp);
            for pair in times.windows(2) {
                if pair[1] - pair[0] < MINIMUM_SPECIATION_TIMESCALE_YEARS {
                    return Err(format!("Species {} speciated too recently", species_id));
                }
            }
        }

        Ok(())
    }

    /// Validate the complete persisted state before it is trusted by a restore.
    ///
    /// Snapshot loaders call this full validator. The per-step hot path uses
    /// `validate_evolution_step_state` and does not rescan append-only histories.
    pub fn validate(&self, species: &[Species]) -> Result<(), String> {
        self.validate_evolution_step_state(species)?;
        self.validate_append_only_history()
    }
}

impl Default for DeepTimeEvolution {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod geographic_range_tests {
    use super::*;
    use mk_core::ids::KenzIeSubclass;

    fn test_species(range: f64, rng: &RngRegistry) -> Species {
        Species::new(
            7,
            Genome::new(7, rng, KenzIeSubclass::Alpha),
            100_000,
            range,
        )
    }

    #[test]
    fn validation_rejects_nonfinite_and_negative_speciation_times_without_panicking() {
        for invalid_time in [f64::NAN, f64::INFINITY, -1.0] {
            let mut evolution = DeepTimeEvolution::new();
            evolution.last_speciation_times.push((7, invalid_time));
            let error = evolution
                .validate(&[])
                .expect_err("invalid speciation time");
            assert!(error.contains("Species 7 has an invalid speciation time"));
        }
    }

    #[test]
    fn full_validation_rejects_speciation_timestamps_after_the_simulation_clock() {
        let mut evolution = DeepTimeEvolution::new();
        evolution.current_time_years = 100.0;
        evolution.last_speciation_times.push((7, 100.0001));

        let error = evolution
            .validate(&[])
            .expect_err("future speciation history cannot be restored");

        assert!(error.contains("Species 7 has an invalid speciation time"));
    }

    #[test]
    fn full_validation_rejects_out_of_order_speciation_history() {
        let mut evolution = DeepTimeEvolution::new();
        evolution.current_time_years = 100.0;
        evolution.last_speciation_times = vec![(7, 80.0), (8, 60.0)];

        let error = evolution
            .validate(&[])
            .expect_err("append-only speciation history must be chronological");

        assert_eq!(error, "speciation history is not append-chronological");
    }

    #[test]
    fn hot_path_validation_excludes_append_only_histories_but_full_validation_checks_them() {
        let mut evolution = DeepTimeEvolution::new();
        evolution.extinction_events.push(ExtinctionEvent {
            event_id: 9,
            start_time_years: f64::NAN,
            duration_years: 0.0,
            severity: ExtinctionSeverity::Background,
            affected_species: vec![7],
        });

        assert!(
            evolution.validate_evolution_step_state(&[]).is_ok(),
            "the per-step validator must not rescan append-only event history"
        );
        assert!(
            evolution.validate(&[]).is_err(),
            "the full persistence-boundary validator must still reject invalid history"
        );
    }

    #[test]
    fn one_evolution_step_preserves_fractional_geographic_range() {
        let mut rng = RngRegistry::new([7; 32]);
        let mut species = vec![test_species(0.4, &rng)];
        let mut evolution = DeepTimeEvolution::new();

        evolution
            .step_evolution_processes(&mut species, 1.0, 0.0, &mut rng)
            .expect("valid fractional geographic range");

        let range = species[0].geographic_range;
        assert!(range > 0.39 && range < 0.41, "range jumped to {range}");
        assert_ne!(
            range, 1.0,
            "fractional range must not be forced to the whole planet"
        );
    }

    #[test]
    fn geographic_range_drift_never_exceeds_the_planetary_surface() {
        assert_eq!(drifted_geographic_range(7, 0.999, 0.01).unwrap(), 1.0);
    }

    #[test]
    fn geographic_range_drift_is_bit_repeatable_for_the_same_seed() {
        fn run(seed: [u8; 32]) -> (u64, u64, u64, u64) {
            let mut rng = RngRegistry::new(seed);
            let mut species = vec![test_species(0.4, &rng)];
            let mut evolution = DeepTimeEvolution::new();
            evolution
                .step_evolution_processes(&mut species, 1.0, 0.0, &mut rng)
                .expect("valid deterministic step");
            (
                species[0].population_size,
                species[0].geographic_range.to_bits(),
                evolution.step_index,
                evolution.current_time_years.to_bits(),
            )
        }

        assert_eq!(run([10; 32]), run([10; 32]));
    }

    #[test]
    fn invalid_environmental_stress_is_rejected_without_mutating_evolution_species_or_rng() {
        for invalid_stress in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01, 1.01] {
            let mut rng = RngRegistry::new([14; 32]);
            let mut species = vec![test_species(0.4, &rng)];
            let mut evolution = DeepTimeEvolution::new();
            let evolution_before = serde_json::to_vec(&evolution).expect("initial evolution");
            let species_before = serde_json::to_vec(&species).expect("initial species");
            let rng_before = serde_json::to_vec(&rng).expect("initial RNG");

            let error = evolution
                .step_evolution_processes(&mut species, 1.0, invalid_stress, &mut rng)
                .expect_err("invalid environmental stress must fail closed");

            assert_eq!(
                error,
                "environmental stress must be finite and within [0, 1]"
            );
            assert_eq!(
                serde_json::to_vec(&evolution).expect("unchanged evolution"),
                evolution_before
            );
            assert_eq!(
                serde_json::to_vec(&species).expect("unchanged species"),
                species_before
            );
            assert_eq!(serde_json::to_vec(&rng).expect("unchanged RNG"), rng_before);
        }
    }

    #[test]
    fn successful_staged_step_commits_speciation_history_and_matches_ordered_pipeline() {
        const DT_YEARS: f64 = 25_000.0;
        const SPECIES_ID: u64 = 7;
        const SPECIATION_ROLL_CEILING: f64 = 0.0005;

        // Find a deterministic seed whose keyed speciation draw is below the
        // minimum probability for this fixture. The range drift at this
        // horizon is bounded tightly enough that the threshold remains safe.
        let seed = (0_u64..100_000)
            .find_map(|candidate| {
                let mut seed = [0_u8; 32];
                seed[..8].copy_from_slice(&candidate.to_le_bytes());
                let probe = RngRegistry::new(seed);
                let key = RngKey::new(SubsystemId::Biosphere, SPECIES_ID as u32 ^ 40_001, 0, 1);
                (probe.gen_f64_01(key) < SPECIATION_ROLL_CEILING).then_some(seed)
            })
            .expect("a deterministic seed must reach the speciation probability");

        let mut staged_rng = RngRegistry::new(seed);
        let mut direct_rng = RngRegistry::new(seed);
        let mut staged_species = vec![test_species(1.0, &staged_rng)];
        let mut direct_species = vec![test_species(1.0, &direct_rng)];
        let mut staged_evolution = DeepTimeEvolution::new();
        let mut direct_evolution = DeepTimeEvolution::new();
        staged_evolution.recovery_state.adaptive_radiation_potential =
            MAX_ADAPTIVE_RADIATION_AMPLIFICATION;
        direct_evolution.recovery_state.adaptive_radiation_potential =
            MAX_ADAPTIVE_RADIATION_AMPLIFICATION;
        staged_evolution
            .last_speciation_times
            .push((SPECIES_ID, 0.0));
        direct_evolution
            .last_speciation_times
            .push((SPECIES_ID, 0.0));

        let history = ExtinctionEvent {
            event_id: 43,
            start_time_years: 1_000.0,
            duration_years: 250.0,
            severity: ExtinctionSeverity::Minor,
            affected_species: vec![7, 8],
        };
        staged_evolution.extinction_events.push(history.clone());
        direct_evolution.extinction_events.push(history);

        let staged_events = staged_evolution
            .step_evolution_processes(&mut staged_species, DT_YEARS, 0.0, &mut staged_rng)
            .expect("staged speciation step succeeds");
        let direct_events = direct_evolution
            .step_evolution_processes_inner(
                &mut direct_species,
                DT_YEARS,
                0.0,
                &[],
                &mut direct_rng,
            )
            .expect("ordered speciation pipeline succeeds");

        assert_eq!(staged_species.len(), 2, "the fixture must create one child");
        assert_eq!(
            staged_evolution.last_speciation_times,
            vec![(SPECIES_ID, 0.0), (SPECIES_ID, DT_YEARS)],
            "the staged transition must append the new timestamp without replacing prior history"
        );
        staged_evolution
            .validate(&staged_species)
            .expect("the appended history remains valid at the persistence boundary");
        assert!(
            staged_events
                .iter()
                .any(|event| event == "Speciation: parent 7 -> child 8"),
            "the staged transition must emit the speciation event"
        );
        assert_eq!(staged_events, direct_events);
        assert_eq!(
            serde_json::to_vec(&staged_evolution).expect("staged evolution"),
            serde_json::to_vec(&direct_evolution).expect("direct evolution"),
            "staging must preserve speciation history and every successful evolution-state bit"
        );
        assert_eq!(
            serde_json::to_vec(&staged_species).expect("staged species"),
            serde_json::to_vec(&direct_species).expect("direct species"),
            "staging must preserve the new lineage and its genome state"
        );
        assert_eq!(
            serde_json::to_vec(&staged_rng).expect("staged RNG"),
            serde_json::to_vec(&direct_rng).expect("direct RNG"),
            "staging must preserve the keyed RNG stream"
        );
    }

    #[test]
    fn speciation_cooldown_uses_the_most_recent_parent_timestamp() {
        const SPECIES_ID: u64 = 7;
        const SPECIATION_ROLL_CEILING: f64 = 0.0005;

        // This seed would speciate at the configured probability if the
        // cooldown incorrectly used the parent's first historical event.
        let seed = (0_u64..100_000)
            .find_map(|candidate| {
                let mut seed = [0_u8; 32];
                seed[..8].copy_from_slice(&candidate.to_le_bytes());
                let probe = RngRegistry::new(seed);
                let key = RngKey::new(SubsystemId::Biosphere, SPECIES_ID as u32 ^ 40_001, 0, 1);
                (probe.gen_f64_01(key) < SPECIATION_ROLL_CEILING).then_some(seed)
            })
            .expect("a deterministic seed must reach the speciation probability");

        let mut rng = RngRegistry::new(seed);
        let mut species = vec![test_species(1.0, &rng)];
        let mut evolution = DeepTimeEvolution::new();
        evolution.step_index = 1;
        evolution.current_time_years = 36_010.0;
        evolution.recovery_state.adaptive_radiation_potential =
            MAX_ADAPTIVE_RADIATION_AMPLIFICATION;
        evolution.last_speciation_times = vec![(SPECIES_ID, 18_000.0), (SPECIES_ID, 36_000.0)];

        let rng_before = serde_json::to_vec(&rng).expect("RNG before cooldown");
        let mut events = Vec::new();
        evolution.process_speciation(&mut species, 25_000.0, &mut rng, &mut events, &[]);

        assert_eq!(
            species.len(),
            1,
            "the latest speciation is only ten years old"
        );
        assert!(events.is_empty(), "a recent parent must remain in cooldown");
        assert_eq!(
            evolution.last_speciation_times,
            vec![(SPECIES_ID, 18_000.0), (SPECIES_ID, 36_000.0)]
        );
        assert_eq!(
            serde_json::to_vec(&rng).expect("RNG after cooldown"),
            rng_before,
            "a skipped cooldown must not consume the keyed speciation draw"
        );
    }

    #[test]
    fn successful_staged_step_matches_ordered_pipeline_state_and_rng() {
        let seed = [13; 32];
        let mut staged_rng = RngRegistry::new(seed);
        let mut direct_rng = RngRegistry::new(seed);
        let mut staged_species = vec![test_species(0.4, &staged_rng)];
        let mut direct_species = vec![test_species(0.4, &direct_rng)];
        let mut staged_evolution = DeepTimeEvolution::new();
        let mut direct_evolution = DeepTimeEvolution::new();
        let history = ExtinctionEvent {
            event_id: 42,
            start_time_years: 100.0,
            duration_years: 500.0,
            severity: ExtinctionSeverity::Minor,
            affected_species: vec![7, 8, 9],
        };
        staged_evolution.extinction_events.push(history.clone());
        direct_evolution.extinction_events.push(history);

        let staged_events = staged_evolution
            .step_evolution_processes(&mut staged_species, 2_500.0, 0.2, &mut staged_rng)
            .expect("staged public step succeeds");
        let direct_events = direct_evolution
            .step_evolution_processes_inner(&mut direct_species, 2_500.0, 0.2, &[], &mut direct_rng)
            .expect("ordered inner pipeline succeeds");

        assert_eq!(staged_events, direct_events);
        assert_eq!(
            serde_json::to_vec(&staged_evolution).expect("staged evolution"),
            serde_json::to_vec(&direct_evolution).expect("direct evolution"),
            "staging must preserve every successful evolution-state bit"
        );
        assert_eq!(
            serde_json::to_vec(&staged_species).expect("staged species"),
            serde_json::to_vec(&direct_species).expect("direct species"),
            "staging must preserve successful species and genome state"
        );
        assert_eq!(
            serde_json::to_vec(&staged_rng).expect("staged RNG"),
            serde_json::to_vec(&direct_rng).expect("direct RNG"),
            "staging must preserve the keyed RNG stream"
        );
    }

    #[test]
    fn invalid_geographic_range_fails_before_evolution_state_changes() {
        let mut rng = RngRegistry::new([8; 32]);
        let mut species = vec![test_species(f64::NAN, &rng)];
        let population_before = species[0].population_size;
        let mut evolution = DeepTimeEvolution::new();

        let error = evolution
            .step_evolution_processes(&mut species, 1.0, 0.0, &mut rng)
            .expect_err("non-finite range must fail closed");

        assert!(error.contains("invalid geographic range"));
        assert_eq!(evolution.step_index, 0);
        assert_eq!(evolution.current_time_years, 0.0);
        assert_eq!(species[0].population_size, population_before);
    }

    #[test]
    fn negative_or_non_finite_step_duration_is_rejected_before_clock_advance() {
        for invalid_dt in [f64::NAN, f64::INFINITY, -1.0] {
            let mut rng = RngRegistry::new([9; 32]);
            let mut species = vec![test_species(0.4, &rng)];
            let mut evolution = DeepTimeEvolution::new();

            assert!(evolution
                .step_evolution_processes(&mut species, invalid_dt, 0.0, &mut rng)
                .is_err());
            assert_eq!(evolution.step_index, 0);
            assert_eq!(evolution.current_time_years, 0.0);
        }
    }

    #[test]
    fn clock_overflow_is_rejected_before_clock_or_species_mutation() {
        let mut rng = RngRegistry::new([11; 32]);
        let mut species = vec![test_species(0.4, &rng)];
        let population_before = species[0].population_size;
        let range_before = species[0].geographic_range.to_bits();
        let mut evolution = DeepTimeEvolution::new();
        evolution.current_time_years = f64::MAX;

        let error = evolution
            .step_evolution_processes(&mut species, f64::MAX, 0.0, &mut rng)
            .expect_err("finite inputs whose sum overflows must fail closed");

        assert_eq!(error, "deep-time clock overflowed");
        assert_eq!(evolution.step_index, 0);
        assert_eq!(evolution.current_time_years, f64::MAX);
        assert_eq!(species[0].population_size, population_before);
        assert_eq!(species[0].geographic_range.to_bits(), range_before);
    }

    #[test]
    fn step_index_overflow_is_rejected_before_clock_or_species_mutation() {
        let mut rng = RngRegistry::new([12; 32]);
        let mut species = vec![test_species(0.4, &rng)];
        let population_before = species[0].population_size;
        let range_before = species[0].geographic_range.to_bits();
        let mut evolution = DeepTimeEvolution::new();
        evolution.step_index = u64::MAX;

        let error = evolution
            .step_evolution_processes(&mut species, 1.0, 0.0, &mut rng)
            .expect_err("the RNG step counter must not wrap");

        assert_eq!(error, "deep-time step index overflowed");
        assert_eq!(evolution.step_index, u64::MAX);
        assert_eq!(evolution.current_time_years, 0.0);
        assert_eq!(species[0].population_size, population_before);
        assert_eq!(species[0].geographic_range.to_bits(), range_before);
    }

    #[test]
    fn failed_late_drift_does_not_commit_clock_capacity_population_or_rng() {
        let mut found_late_failure = false;

        // A maximal finite horizon makes the range-drift kick large enough
        // that deterministic seeds exercise the negative-range rejection.
        // Population growth is configured to change the species before drift,
        // proving that a later error cannot leak an earlier phase's mutation.
        for seed in 0u8..128 {
            let mut rng = RngRegistry::new([seed; 32]);
            let mut species = vec![test_species(0.4, &rng)];
            let mut evolution = DeepTimeEvolution::new();
            evolution.carrying_capacities.insert(7, 200_000.0);
            evolution.extinction_events.push(ExtinctionEvent {
                event_id: 43,
                start_time_years: 50.0,
                duration_years: 250.0,
                severity: ExtinctionSeverity::Background,
                affected_species: vec![7],
            });

            let evolution_before = serde_json::to_vec(&evolution).expect("evolution state");
            let species_before = serde_json::to_vec(&species).expect("species state");
            let rng_before = serde_json::to_vec(&rng).expect("RNG state");

            let result = evolution.step_evolution_processes(&mut species, f64::MAX, 0.0, &mut rng);

            let Err(error) = result else {
                continue;
            };
            assert!(
                error.contains("geographic-range drift produced invalid fraction"),
                "expected a late drift failure, got: {error}"
            );
            assert_eq!(
                serde_json::to_vec(&evolution).expect("evolution state after rejection"),
                evolution_before,
                "failed transition must not advance clock, step index or carrying capacity"
            );
            assert_eq!(
                serde_json::to_vec(&species).expect("species state after rejection"),
                species_before,
                "failed transition must not retain earlier population/genome mutations"
            );
            assert_eq!(
                serde_json::to_vec(&rng).expect("RNG state after rejection"),
                rng_before,
                "failed transition must not publish staged RNG state"
            );
            found_late_failure = true;
            break;
        }

        assert!(
            found_late_failure,
            "at least one deterministic seed should trigger the negative extreme range drift"
        );
    }

    #[test]
    fn persisted_numeric_state_validation_rejects_invalid_recovery_and_capacity_values() {
        let rng = RngRegistry::new([21; 32]);
        let species = vec![test_species(0.4, &rng)];

        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            let mut evolution = DeepTimeEvolution::new();
            evolution.recovery_state.time_since_extinction_years = invalid;
            assert!(evolution
                .validate(&species)
                .unwrap_err()
                .contains("recovery clock"));

            let mut evolution = DeepTimeEvolution::new();
            evolution.recovery_state.recovery_rate_multiplier = invalid;
            assert!(evolution
                .validate(&species)
                .unwrap_err()
                .contains("recovery rate multiplier"));

            let mut evolution = DeepTimeEvolution::new();
            evolution.adaptive_radiation_potential = invalid;
            assert!(evolution
                .validate(&species)
                .unwrap_err()
                .contains("adaptive radiation potential"));
        }

        for invalid in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            MAX_ADAPTIVE_RADIATION_AMPLIFICATION + 0.1,
        ] {
            let mut evolution = DeepTimeEvolution::new();
            evolution.recovery_state.adaptive_radiation_potential = invalid;
            assert!(evolution
                .validate(&species)
                .unwrap_err()
                .contains("recovery adaptive radiation"));
        }

        for invalid in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.0,
            -1.0,
            (u64::MAX as f64) * 2.0,
        ] {
            let mut evolution = DeepTimeEvolution::new();
            evolution.carrying_capacities.insert(7, invalid);
            assert!(evolution
                .validate(&species)
                .unwrap_err()
                .contains("carrying capacity"));
        }

        let mut valid = DeepTimeEvolution::new();
        valid.carrying_capacities.insert(7, 1.0);
        valid.carrying_capacities.insert(8, u64::MAX as f64);
        assert!(valid.validate(&species).is_ok());
    }

    #[test]
    fn persisted_extinction_history_rejects_invalid_times_and_overflow() {
        let rng = RngRegistry::new([22; 32]);
        let species = vec![test_species(0.4, &rng)];
        for (start, duration) in [
            (f64::NAN, 1.0),
            (0.0, f64::INFINITY),
            (-1.0, 1.0),
            (f64::MAX, f64::MAX),
        ] {
            let mut evolution = DeepTimeEvolution::new();
            evolution.extinction_events.push(ExtinctionEvent {
                event_id: 91,
                start_time_years: start,
                duration_years: duration,
                severity: ExtinctionSeverity::Minor,
                affected_species: vec![7],
            });
            assert!(evolution
                .validate(&species)
                .unwrap_err()
                .contains("Extinction event 91"));
        }
    }

    #[test]
    fn invalid_persisted_state_and_recovery_clock_overflow_fail_before_mutation() {
        let mut rng = RngRegistry::new([23; 32]);
        let mut species = vec![test_species(0.4, &rng)];
        let mut evolution = DeepTimeEvolution::new();
        evolution.carrying_capacities.insert(7, f64::NAN);

        let evolution_before = serde_json::to_vec(&evolution).expect("initial evolution");
        let species_before = serde_json::to_vec(&species).expect("initial species");
        let rng_before = serde_json::to_vec(&rng).expect("initial RNG");
        assert!(evolution
            .step_evolution_processes(&mut species, 1.0, 0.0, &mut rng)
            .unwrap_err()
            .contains("carrying capacity"));
        assert_eq!(serde_json::to_vec(&evolution).unwrap(), evolution_before);
        assert_eq!(serde_json::to_vec(&species).unwrap(), species_before);
        assert_eq!(serde_json::to_vec(&rng).unwrap(), rng_before);

        let mut evolution = DeepTimeEvolution::new();
        evolution.recovery_state.time_since_extinction_years = f64::MAX;
        let evolution_before = serde_json::to_vec(&evolution).expect("recovery clock");
        assert_eq!(
            evolution.step_evolution_processes(&mut species, f64::MAX, 0.0, &mut rng),
            Err("deep-time recovery clock overflowed".to_string())
        );
        assert_eq!(serde_json::to_vec(&evolution).unwrap(), evolution_before);
        assert_eq!(serde_json::to_vec(&species).unwrap(), species_before);
        assert_eq!(serde_json::to_vec(&rng).unwrap(), rng_before);
    }

    #[test]
    fn persisted_clock_validation_rejects_non_finite_and_negative_values() {
        for invalid_clock in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            let mut evolution = DeepTimeEvolution::new();
            evolution.current_time_years = invalid_clock;
            assert_eq!(
                evolution.validate(&[]),
                Err("deep-time clock must be finite and non-negative".to_string())
            );
        }
    }
}

#[cfg(test)]
mod population_growth_tests {
    use super::*;
    use mk_core::ids::KenzIeSubclass;

    fn test_species(population: u64, rng: &RngRegistry) -> Species {
        Species::new(
            7,
            Genome::new(7, rng, KenzIeSubclass::Alpha),
            population,
            0.4,
        )
    }

    #[test]
    fn logistic_growth_saturates_at_capacity_for_long_finite_horizons() {
        for initial_population in [100_000, 400_000] {
            let rng = RngRegistry::new([11; 32]);
            let mut species = vec![test_species(initial_population, &rng)];
            let mut evolution = DeepTimeEvolution::new();
            evolution.carrying_capacities.insert(7, 200_000.0);

            evolution.apply_population_growth(&mut species, 1_000_000.0);

            assert_eq!(
                species[0].population_size, 200_000,
                "population {initial_population} should converge to its capacity"
            );
        }
    }

    #[test]
    fn logistic_growth_preserves_the_closed_form_at_ordinary_horizons() {
        let rng = RngRegistry::new([12; 32]);
        let mut species = vec![test_species(100_000, &rng)];
        let mut evolution = DeepTimeEvolution::new();
        evolution.carrying_capacities.insert(7, 200_000.0);

        evolution.apply_population_growth(&mut species, 100.0);

        assert_eq!(species[0].population_size, 124_492);
    }

    #[test]
    fn zero_duration_does_not_change_population() {
        let rng = RngRegistry::new([13; 32]);
        let mut species = vec![test_species(100_000, &rng)];
        let mut evolution = DeepTimeEvolution::new();
        evolution.carrying_capacities.insert(7, 200_000.0);

        evolution.apply_population_growth(&mut species, 0.0);

        assert_eq!(species[0].population_size, 100_000);
    }

    #[test]
    fn speciation_history_handles_nan_timestamp_without_panicking() {
        let mut evolution = DeepTimeEvolution::new();
        evolution.current_time_years = 10_000_000.0;
        evolution.last_speciation_times.push((1, f64::NAN));
        evolution.last_speciation_times.push((1, 1000.0));
        assert!(evolution.validate_append_only_history().is_err());
    }
}
