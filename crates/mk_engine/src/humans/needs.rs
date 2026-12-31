//! Needs Snapshot - Metabolic survival state (hunger, thirst, fatigue, glucose/ATP)
//!
//! Human bodies require food, water, and sleep. This module turns the
//! long-unused `mk_core::human::schema` bio-systems config (metabolic
//! baselines, drive sensitivities, processing rates) into a stepped runtime
//! snapshot, coupled to the actual world (local biome resource abundance,
//! ambient temperature) the same way `crate::agents::physiology` already
//! couples non-human agents to their surroundings.

use super::rates::DAY_YEARS;
use crate::agents::AgentWorldObservation;
use mk_core::human::HumanProfile;
use serde::{Deserialize, Serialize};

/// Fraction of the hydration reserve lost per day at rest in a temperate
/// climate. The reserve spans full hydration (1.0) to a lethal deficit
/// (0.0) of ~15% of body mass, ~10.5 L for a 70 kg adult (Adolph 1947);
/// obligatory losses at rest are ~2-2.5 L/day (IOM 2005). 2.1 / 10.5 = 0.2,
/// so a person without water dies in 4-5 days
/// (fixtures/reference/humans/physiology.json `survival_without_water`).
pub const HYDRATION_LOSS_PER_DAY: f64 = 0.2;
/// Most water a person can take in per day, as a fraction of the reserve,
/// with full access: drinking ~1 L/h for a waking day is ~10x the resting
/// loss (kidneys can clear up to ~0.7-1 L/h; Hew-Butler et al. 2015).
/// Access scales it, so even modest water access (a stream, rain) keeps
/// a person hydrated, as it does in reality; only near-zero access kills.
pub const MAX_DRINKING_PER_DAY: f64 = 10.0 * HYDRATION_LOSS_PER_DAY;
/// The hydration reserve in litres: the lethal deficit of ~15% of body mass
/// for a 70 kg adult (Adolph 1947), as [`HYDRATION_LOSS_PER_DAY`] reckons it.
pub const HYDRATION_RESERVE_L: f64 = 10.5;
/// The same, as a share of body mass.
pub const HYDRATION_RESERVE_SHARE: f64 = 0.15;
/// How fast a person drinks water: healthy adults swallow over 10 mL/s in
/// the timed water swallow test (Nathadwarawala, Nicklin & Wiles 1992,
/// *J Neurol Neurosurg Psychiatry* 55:822-825).
pub const DRINKING_ML_PER_SECOND: f64 = 10.0;
/// Water a person takes in while actually drinking, in reserves per day.
pub const DRINKING_RATE_PER_DAY: f64 =
    DRINKING_ML_PER_SECOND * 86_400.0 / (HYDRATION_RESERVE_L * 1_000.0);
/// Air temperature above which sweating raises water loss (°C).
const SWEATING_ONSET_C: f64 = 25.0;
/// Extra water loss per °C above `SWEATING_ONSET_C`, as a multiple of the
/// resting loss: at 40 °C losses are ~2.5x resting (Adolph 1947, resting
/// desert subjects losing 5-6 L/day).
const SWEAT_LOSS_PER_C: f64 = 0.1;

/// Days of energy expenditure the glycogen store (`glucose`) holds: ~500 g
/// of liver and muscle glycogen, ~2,000 kcal, about one day's expenditure
/// (Cahill 2006, Annu. Rev. Nutr. 26:1).
pub const GLYCOGEN_DAYS: f64 = 1.0;
/// Days of energy expenditure the fat and mobilisable protein stores
/// (`energy_reserve`) hold for a normal-weight adult: ~12 kg fat at
/// 7,700 kcal/kg plus ~6 kg lean tissue at ~1,000 kcal/kg ≈ 98,000 kcal,
/// spent at a fasting expenditure of ~1,650 kcal/day (BMR falls ~20% in
/// starvation; Keys et al. 1950). Total starvation kills in 45-75 days
/// with water (Leiter & Marliss 1982; reference `survival_without_food`).
pub const STORED_ENERGY_DAYS: f64 = 60.0;
/// Most food energy a person can eat and absorb per day with full access,
/// in days of expenditure: refeeding and high-intake studies reach
/// ~4,000-5,000 kcal/day, about 3x a resting day's expenditure (Keys et
/// al. 1950). Foraging access scales it, so a moderately productive
/// biome feeds a person; only barren ground starves them.
pub const MAX_EATING_DAYS_PER_DAY: f64 = 3.0;
/// Minutes a day adults spend eating and drinking as their main activity:
/// 64.5 (American Time Use Survey 2014-16, Eating & Health Module; USDA
/// ERS Economic Information Bulletin 213).
pub const EATING_MINUTES_PER_DAY: f64 = 64.5;
/// Food a person takes in while actually eating, in days of expenditure per
/// day: the day's ceiling ([`MAX_EATING_DAYS_PER_DAY`]) eaten in the time
/// people spend at it. A meal refills an empty glycogen store in about
/// twenty minutes.
pub const MEAL_RATE_DAYS_PER_DAY: f64 =
    MAX_EATING_DAYS_PER_DAY * 24.0 * 60.0 / EATING_MINUTES_PER_DAY;
/// Glycogen level that fat and protein mobilisation (gluconeogenesis,
/// ketosis) defends while stores last: fasting humans stay hungry and weak
/// but functional until the stores run out.
pub const FASTING_GLUCOSE_FLOOR: f64 = 0.15;
/// Fraction of surplus food energy stored as fat (the rest is the
/// metabolic cost of storage; Flatt 1987).
const FAT_STORAGE_EFFICIENCY: f64 = 0.75;

fn default_energy_reserve() -> f64 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurvivalStatus {
    Nourished,
    Strained,
    Critical,
}

/// Per-resource effort multiplier applied to `NeedsSnapshot::step`'s gain
/// terms — the real effect of a human actively focusing on acquiring a
/// resource this tick vs. not trying at all. Each field is a bounded
/// multiplier ([1.0, 1.5] once clamped by `step`); 1.0 means "no extra
/// effort applied," matching prior behavior exactly.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct EffortFocus {
    pub food: f64,
    pub water: f64,
    pub shelter: f64,
    /// Energy expenditure of the current activity as a multiple of the
    /// activity level the drain rates are calibrated for (light daily
    /// activity, ~1.5 MET). 1.0, or the zero a `Default` leaves, means
    /// the baseline and changes nothing; heavy labour scales the glucose
    /// drain and, through breathing and sweat, the water loss (see
    /// `regional::labour::effort_for_met`).
    #[serde(default)]
    pub activity: f64,
    /// Whether food is taken in over this step (see [`Meals`]).
    #[serde(default)]
    pub meals: Meals,
    /// Whether water is taken in over this step (see [`Drinks`]).
    #[serde(default)]
    pub drinks: Drinks,
    /// Share of the hydration reserve sweated and breathed out by work and
    /// heat over the step ([`super::heat`]). Without it the air's
    /// temperature and `activity` set the loss.
    #[serde(default)]
    pub sweated: Option<f64>,
}

/// How water reaches a person over a step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Drinks {
    /// A step too long to resolve one drink from the next: drinking is
    /// within it, at the day's rate wherever there is water.
    #[default]
    Implicit,
    /// The person is drinking, at [`DRINKING_RATE_PER_DAY`] scaled by the
    /// water within reach.
    Drinking,
    /// The person is doing something else: no water this step.
    NotDrinking,
}

/// How food reaches a person over a step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Meals {
    /// A step too long to resolve one meal from the next: meals are within
    /// it, at the day's rate wherever there is food. The rate the drain was
    /// calibrated with, and the only meaningful one for a day-long step.
    #[default]
    Implicit,
    /// The person is eating, at [`MEAL_RATE_DAYS_PER_DAY`] scaled by the
    /// food within reach.
    Eating,
    /// The person is doing something else: no food this step.
    NotEating,
}

impl EffortFocus {
    /// No active resource focus — every gain term behaves exactly as
    /// before this parameter existed.
    pub fn none() -> Self {
        Self {
            food: 1.0,
            water: 1.0,
            shelter: 1.0,
            activity: 1.0,
            meals: Meals::Implicit,
            drinks: Drinks::Implicit,
            sweated: None,
        }
    }
}

/// Highest activity multiple the needs model accepts (~12 MET on a 1.5 MET
/// baseline).
pub const MAX_ACTIVITY_MULTIPLE: f64 = 8.0;
/// Extra water loss per unit of activity above the baseline: breathing and
/// sweat rise with metabolic rate, by roughly half as much.
const WATER_LOSS_PER_EXTRA_ACTIVITY: f64 = 0.5;

/// Hours of socialising and communicating that satisfy somebody who had none:
/// what people do of it in an average day (`time_use` in the relationships
/// pack; BLS 2024).
pub const COMPANY_SATISFIES_H: f64 = 0.57;
/// Time constant (hours) over which the satisfaction of company wears off:
/// after 10 hours alone people crave company as they crave food after 10 hours
/// without (Tomova et al. 2020, *Nat. Neurosci.* 23:1597).
pub const COMPANY_WEARS_OFF_H: f64 = 10.0;
/// Hours out and about that satisfy somebody who had none: what people of 15
/// and over do in an average day of sport, exercise and recreation, and of
/// leisure other than company, television, reading, games and thinking
/// (`outings` in the pack `hard_work_and_outings`; BLS 2026).
pub const OUTINGS_SATISFY_H: f64 = 0.72;
/// Time constant (hours) over which that wears off. A choice: most people go
/// out again the next day.
pub const OUTINGS_WEAR_OFF_H: f64 = 24.0;
/// The youngest the time-use survey asked (years). Children go on exploring:
/// it is most of what they do.
pub const OUTINGS_SATISFY_FROM_YEARS: f64 = 15.0;

fn is_none_at_all(value: &f64) -> bool {
    *value == 0.0
}

/// Where want becomes strain: glycogen or water left, sleep pressure (16
/// hours awake after 8 asleep brings 0.62), and fat and protein left.
const STRAINED_STORE: f64 = 0.35;
const STRAINED_FATIGUE: f64 = 0.75;
const STRAINED_RESERVE: f64 = 0.5;

/// Runtime metabolic/survival snapshot for a human.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NeedsSnapshot {
    /// Blood glucose / usable energy reserve (0.0 = depleted, 1.0 = full)
    pub glucose: f64,
    /// Hydration reserve (0.0 = dehydrated, 1.0 = fully hydrated)
    pub hydration: f64,
    /// Homeostatic sleep pressure (process S; 0.0 = rested, 1.0 =
    /// exhausted). Owned by [`super::circadian::CircadianClock::step`],
    /// which raises it while awake and dissipates it in sleep; `step` here
    /// leaves it unchanged.
    pub fatigue: f64,
    /// Fat and mobilisable protein stores (1.0 = normal stores, 0.0 =
    /// exhausted). They hold `STORED_ENERGY_DAYS` of expenditure; once they
    /// are gone the glycogen store empties and the human starves.
    #[serde(default = "default_energy_reserve")]
    pub energy_reserve: f64,
    /// Subjective hunger drive, rises as glucose depletes
    pub hunger: f64,
    /// Subjective thirst drive, rises as hydration depletes
    pub thirst: f64,
    /// How far the company they have had lately satisfies them (0.0 = none,
    /// 1.0 = as much as they want); see [`Self::pass_time_in_company`].
    /// Absent, so none, in states saved before company satisfied anybody.
    #[serde(default, skip_serializing_if = "is_none_at_all")]
    pub company: f64,
    /// How far having been out and about lately satisfies them (0.0 to 1.0);
    /// see [`Self::pass_time_out`].
    #[serde(default, skip_serializing_if = "is_none_at_all")]
    pub outings: f64,
    /// How cold they feel ([`super::warmth::Warmth::cold`]).
    #[serde(default, skip_serializing_if = "is_none_at_all")]
    pub cold: f64,
    /// How hot they feel ([`super::heat::Heat::felt`]).
    #[serde(default, skip_serializing_if = "is_none_at_all")]
    pub hot: f64,
    pub status: SurvivalStatus,

    // Per-individual sensitivities/rates, taken from the canonical schema's
    // `core_systems.biosys` block when present (else sane defaults).
    hunger_sensitivity: f64,
    thirst_sensitivity: f64,
    fatigue_sensitivity: f64,
    somnolence_sensitivity: f64,
    atp_consumption_rate: f64,
    glucose_atp_conversion: f64,
}

impl NeedsSnapshot {
    /// `hours` have passed, spent talking with somebody or not: company
    /// satisfies, and the wish for it comes back. In a step longer than a day
    /// it has all come back by the end.
    pub fn pass_time_in_company(&mut self, hours: f64, talking: bool) {
        if hours > 24.0 {
            self.company = 0.0;
            return;
        }
        if talking {
            self.company += hours / COMPANY_SATISFIES_H;
        }
        self.company = self.company.clamp(0.0, 1.0) * (-hours / COMPANY_WEARS_OFF_H).exp();
    }

    /// `hours` have passed, spent looking around or not: an outing satisfies,
    /// and the wish for another comes back, as with company.
    pub fn pass_time_out(&mut self, hours: f64, exploring: bool) {
        if hours > 24.0 {
            self.outings = 0.0;
            return;
        }
        if exploring {
            self.outings += hours / OUTINGS_SATISFY_H;
        }
        self.outings = self.outings.clamp(0.0, 1.0) * (-hours / OUTINGS_WEAR_OFF_H).exp();
    }

    pub fn from_profile(profile: &HumanProfile) -> Self {
        let (hunger_sensitivity, thirst_sensitivity, fatigue_sensitivity, somnolence_sensitivity) =
            profile
                .canonical_schema()
                .map(|schema| {
                    let d = &schema.core_systems.biosys.drive_sensitivities;
                    (
                        d.hunger as f64,
                        d.thirst as f64,
                        d.fatigue as f64,
                        d.somnolence as f64,
                    )
                })
                .unwrap_or((0.65, 0.70, 0.72, 0.45));

        let (glucose, atp_consumption_rate, glucose_atp_conversion) = profile
            .canonical_schema()
            .map(|schema| {
                let m = &schema.core_systems.biosys.metabolic_baselines;
                let p = &schema.core_systems.biosys.processing_rates;
                let or_baseline = |value: f32, baseline: f64| {
                    if value > 0.0 {
                        value as f64
                    } else {
                        baseline
                    }
                };
                (
                    m.glucose as f64,
                    or_baseline(p.atp_consumption_rate, 0.085),
                    or_baseline(p.glucose_atp_conversion, 0.92),
                )
            })
            .unwrap_or((0.68, 0.085, 0.92));

        Self {
            glucose,
            hydration: 0.8,
            fatigue: 0.0,
            energy_reserve: 1.0,
            hunger: (1.0 - glucose).clamp(0.0, 1.0),
            thirst: 0.2,
            company: 0.0,
            outings: 0.0,
            cold: 0.0,
            hot: 0.0,
            status: SurvivalStatus::Nourished,
            hunger_sensitivity,
            thirst_sensitivity,
            fatigue_sensitivity,
            somnolence_sensitivity,
            atp_consumption_rate,
            glucose_atp_conversion,
        }
    }

    /// Step needs forward by `dt_years` using local environmental access
    /// (biome resource abundance, ambient temperature) sampled from the
    /// world at the human's position — the same observation type already
    /// used to couple agents to the world.
    ///
    /// `physical_capacity` (see [`super::physical_capacity`]) multiplies
    /// the gain terms only — a worn-down body still benefits from abundant
    /// access, just converts it into real nourishment less effectively.
    /// Pass `1.0` for full effectiveness (the default/no-op case, and what
    /// every pre-existing caller/test in this module still uses).
    ///
    /// `effort` bounds a per-resource focus multiplier on the three gain
    /// terms (glucose/hydration/fatigue-recovery respectively) — see
    /// [`EffortFocus`]. Passing `EffortFocus::none()` reproduces prior
    /// behavior exactly (every pre-existing caller/test uses this). This
    /// module intentionally has no knowledge of *why* a human is focused on
    /// a resource (that's `super::autonomy::AutonomousMind`'s job, whose
    /// chosen action `lifecycle::step_lifecycle` turns into this focus, and
    /// which reads this same `hunger`/`thirst`/`fatigue` state when
    /// choosing) — it only applies the bounded
    /// effect of active effort once decided, keeping this module's
    /// dependency direction one-way.
    ///
    /// Rates are real physiology (see the constants above): a human with
    /// baseline schema sensitivities, full physical capacity and no water
    /// dies of dehydration in 4-5 days; with water but no food they empty
    /// their glycogen in about a day, live on fat and protein for about 60
    /// days, then starve. Food access above ~0.35 keeps glycogen topped up;
    /// water access above ~0.1 is enough to stay hydrated at rest. Rates are integrated over `dt_years`, so step length
    /// does not change the outcome.
    pub fn step(
        &self,
        observation: &AgentWorldObservation,
        physical_capacity: f64,
        effort: EffortFocus,
        dt_years: f64,
    ) -> Self {
        // Elapsed time in days: every rate below is per day.
        let dt = dt_years.max(0.0) / DAY_YEARS;
        let capacity = physical_capacity.clamp(0.05, 1.0);

        const HUNGER_SENSITIVITY_BASELINE: f64 = 0.65;
        const THIRST_SENSITIVITY_BASELINE: f64 = 0.70;
        // Canon metabolic baselines the drain is calibrated against: a
        // human turning over ATP faster burns glucose faster, one converting
        // glucose to ATP more efficiently burns less for the same work.
        const ATP_CONSUMPTION_BASELINE: f64 = 0.085;
        const GLUCOSE_ATP_CONVERSION_BASELINE: f64 = 0.92;
        let metabolic_demand = (self.atp_consumption_rate / ATP_CONSUMPTION_BASELINE)
            .clamp(0.25, 4.0)
            / (self.glucose_atp_conversion / GLUCOSE_ATP_CONVERSION_BASELINE).clamp(0.25, 4.0);

        // Work above the baseline activity burns proportionally more.
        let activity = effort.activity.clamp(1.0, MAX_ACTIVITY_MULTIPLE);
        let glucose_drain = (self.hunger_sensitivity / HUNGER_SENSITIVITY_BASELINE)
            * metabolic_demand
            * activity
            * dt
            / GLYCOGEN_DAYS;
        let glucose_gain = match effort.meals {
            Meals::Implicit => {
                observation.caloric_access
                    * MAX_EATING_DAYS_PER_DAY
                    * capacity
                    * effort.food.clamp(1.0, 1.5)
                    * dt
                    / GLYCOGEN_DAYS
            }
            Meals::Eating => {
                observation.caloric_access * MEAL_RATE_DAYS_PER_DAY * capacity * dt / GLYCOGEN_DAYS
            }
            Meals::NotEating => 0.0,
        };
        let mut glucose = self.glucose - glucose_drain + glucose_gain;
        let mut energy_reserve = self.energy_reserve.clamp(0.0, 1.0);
        // One unit of glycogen is this fraction of the fat/protein stores.
        let glycogen_per_reserve = STORED_ENERGY_DAYS / GLYCOGEN_DAYS;
        if glucose > 1.0 {
            // Surplus beyond full glycogen is laid down as fat.
            energy_reserve = (energy_reserve
                + (glucose - 1.0) * FAT_STORAGE_EFFICIENCY / glycogen_per_reserve)
                .min(1.0);
        } else if glucose < FASTING_GLUCOSE_FLOOR && energy_reserve > 0.0 {
            // Fasting: fat and protein are mobilised to hold the floor.
            let wanted = FASTING_GLUCOSE_FLOOR - glucose;
            let drawn = (wanted / glycogen_per_reserve).min(energy_reserve);
            energy_reserve -= drawn;
            glucose += drawn * glycogen_per_reserve;
        }
        let glucose = glucose.clamp(0.0, 1.0);

        let heat = (observation.ambient_temperature_c - SWEATING_ONSET_C).max(0.0);
        let lost = match effort.sweated {
            Some(share) => HYDRATION_LOSS_PER_DAY * dt + share,
            None => {
                HYDRATION_LOSS_PER_DAY
                    * (1.0 + SWEAT_LOSS_PER_C * heat)
                    * (1.0 + WATER_LOSS_PER_EXTRA_ACTIVITY * (activity - 1.0))
                    * dt
            }
        };
        let thirst_drain = (self.thirst_sensitivity / THIRST_SENSITIVITY_BASELINE) * lost;
        let hydration_gain = match effort.drinks {
            Drinks::Implicit => {
                observation.hydration_access
                    * capacity
                    * effort.water.clamp(1.0, 1.5)
                    * MAX_DRINKING_PER_DAY
                    * dt
            }
            Drinks::Drinking => {
                observation.hydration_access * capacity * DRINKING_RATE_PER_DAY * dt
            }
            Drinks::NotDrinking => 0.0,
        };
        let hydration = (self.hydration - thirst_drain + hydration_gain).clamp(0.0, 1.0);

        let fatigue = self.fatigue;

        let hunger = (1.0 - glucose).clamp(0.0, 1.0);
        let thirst = (1.0 - hydration).clamp(0.0, 1.0);

        let status = if glucose < 0.1 || hydration < 0.1 || fatigue > 0.95 || energy_reserve < 0.2 {
            SurvivalStatus::Critical
        } else if glucose < STRAINED_STORE
            || hydration < STRAINED_STORE
            || fatigue > STRAINED_FATIGUE
            || energy_reserve < STRAINED_RESERVE
        {
            SurvivalStatus::Strained
        } else {
            SurvivalStatus::Nourished
        };

        Self {
            company: self.company,
            outings: self.outings,
            cold: self.cold,
            hot: self.hot,
            glucose,
            hydration,
            fatigue,
            energy_reserve,
            hunger,
            thirst,
            status,
            hunger_sensitivity: self.hunger_sensitivity,
            thirst_sensitivity: self.thirst_sensitivity,
            fatigue_sensitivity: self.fatigue_sensitivity,
            somnolence_sensitivity: self.somnolence_sensitivity,
            atp_consumption_rate: self.atp_consumption_rate,
            glucose_atp_conversion: self.glucose_atp_conversion,
        }
    }

    /// How far want has gone past what an ordinary day brings (0-1): the
    /// worst of tiredness, hunger, thirst and wasting, each from where
    /// [`SurvivalStatus::Strained`] begins. Being ready for bed or for
    /// dinner is not hardship.
    pub fn strain(&self) -> f64 {
        [
            (self.fatigue, STRAINED_FATIGUE),
            (1.0 - self.glucose, 1.0 - STRAINED_STORE),
            (1.0 - self.hydration, 1.0 - STRAINED_STORE),
            (1.0 - self.energy_reserve, 1.0 - STRAINED_RESERVE),
        ]
        .into_iter()
        .map(|(level, from)| (level - from) / (1.0 - from))
        .fold(0.0, f64::max)
        .clamp(0.0, 1.0)
    }

    /// Eat `fraction` (0 to 1) of the food that would replace everything the
    /// body has spent since it last ate its fill: that share of the glycogen
    /// and of the fat and protein drawn on comes back.
    pub fn take_meal(&mut self, fraction: f64) {
        let fraction = fraction.clamp(0.0, 1.0);
        self.glucose += (1.0 - self.glucose) * fraction;
        self.energy_reserve += (1.0 - self.energy_reserve) * fraction;
        self.hunger = (1.0 - self.glucose).clamp(0.0, 1.0);
    }

    /// Drink `fraction` (0 to 1) of the water lost since they last drank
    /// their fill.
    pub fn take_drink(&mut self, fraction: f64) {
        self.hydration += (1.0 - self.hydration) * fraction.clamp(0.0, 1.0);
        self.thirst = (1.0 - self.hydration).clamp(0.0, 1.0);
    }

    /// Give away what the body would spend in `food_days` of ordinary living
    /// and the water it would lose in `water_days`, as a nursing mother does.
    /// Past the last of the glycogen it comes out of fat and protein.
    pub fn spend(&mut self, food_days: f64, water_days: f64) {
        let glycogen = food_days.max(0.0) / GLYCOGEN_DAYS;
        let floor = FASTING_GLUCOSE_FLOOR.min(self.glucose);
        let from_glycogen = glycogen.min(self.glucose - floor);
        self.glucose -= from_glycogen;
        let glycogen_per_reserve = STORED_ENERGY_DAYS / GLYCOGEN_DAYS;
        self.energy_reserve =
            (self.energy_reserve - (glycogen - from_glycogen) / glycogen_per_reserve).max(0.0);
        self.hunger = (1.0 - self.glucose).clamp(0.0, 1.0);
        self.hydration =
            (self.hydration - HYDRATION_LOSS_PER_DAY * water_days.max(0.0)).clamp(0.0, 1.0);
        self.thirst = 1.0 - self.hydration;
    }

    /// How much faster than baseline this human's sleep pressure builds:
    /// the canon fatigue and somnolence drive sensitivities relative to
    /// the defaults, bounded to the ±30% spread of human sleep need
    /// (7-9 h around 8 h; Hirshkowitz et al. 2015).
    pub fn sleep_pressure_rate_factor(&self) -> f64 {
        const BASELINE: f64 = 0.72 * 0.45;
        (self.fatigue_sensitivity * self.somnolence_sensitivity / BASELINE).clamp(0.75, 1.3)
    }

    /// Fraction of glucose this human converts into usable ATP.
    pub fn glucose_atp_conversion(&self) -> f64 {
        self.glucose_atp_conversion
    }

    /// Whether the human should die of starvation/dehydration this tick.
    pub fn is_lethal(&self) -> bool {
        self.glucose <= 0.0 || self.hydration <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk_core::human::{HumanId, HumanSchema};

    fn profile() -> HumanProfile {
        let schema = HumanSchema::canonical_minimal("needs_test");
        HumanProfile::from_canonical_schema(HumanId::new(1), schema)
    }

    #[test]
    fn from_profile_uses_schema_metabolic_baseline() {
        let snapshot = NeedsSnapshot::from_profile(&profile());
        assert!(snapshot.glucose > 0.0 && snapshot.glucose <= 1.0);
        assert!(matches!(snapshot.status, SurvivalStatus::Nourished));
    }

    #[test]
    fn company_satisfies_and_the_wish_for_it_comes_back() {
        let mut needs = NeedsSnapshot::from_profile(&profile());
        assert_eq!(needs.company, 0.0, "they start wanting it");
        for _ in 0..35 {
            needs.pass_time_in_company(1.0 / 60.0, true);
        }
        assert!(needs.company > 0.9, "{} after a chat", needs.company);
        for _ in 0..600 {
            needs.pass_time_in_company(1.0 / 60.0, false);
        }
        assert!(needs.company < 0.4, "{} after ten hours", needs.company);
        // A step of a week leaves nobody satisfied, as a week alone would not.
        needs.pass_time_in_company(168.0, true);
        assert_eq!(needs.company, 0.0);
    }

    #[test]
    fn an_outing_satisfies_until_about_the_next_day() {
        let mut needs = NeedsSnapshot::from_profile(&profile());
        for _ in 0..42 {
            needs.pass_time_out(1.0 / 60.0, true);
        }
        assert!(needs.outings > 0.9, "{} after an outing", needs.outings);
        for _ in 0..24 * 60 {
            needs.pass_time_out(1.0 / 60.0, false);
        }
        assert!(needs.outings < 0.4, "{} a day later", needs.outings);
        needs.pass_time_out(168.0, true);
        assert_eq!(needs.outings, 0.0);
    }

    #[test]
    fn a_meal_gives_back_the_share_of_the_loss_it_covers() {
        let mut needs = NeedsSnapshot::from_profile(&profile());
        (needs.glucose, needs.energy_reserve, needs.hunger) = (0.2, 0.6, 0.8);
        needs.take_meal(0.0);
        assert_eq!((needs.glucose, needs.energy_reserve), (0.2, 0.6));
        needs.take_meal(0.5);
        assert!((needs.glucose - 0.6).abs() < 1e-12);
        assert!((needs.energy_reserve - 0.8).abs() < 1e-12);
        assert!((needs.hunger - 0.4).abs() < 1e-12);
        // More food than was burned does not overfill the body.
        needs.take_meal(3.0);
        assert_eq!((needs.glucose, needs.energy_reserve), (1.0, 1.0));
    }

    #[test]
    fn starvation_depletes_glucose_without_food_access() {
        let snapshot = NeedsSnapshot::from_profile(&profile());
        let starved_observation = AgentWorldObservation {
            caloric_access: 0.0,
            hydration_access: 0.0,
            shelter_quality: 0.0,
            ..AgentWorldObservation::default()
        };

        let mut current = snapshot;
        for _ in 0..50 {
            current = current.step(&starved_observation, 1.0, EffortFocus::none(), 1.0);
        }

        assert!(current.glucose < 0.3);
        assert!(matches!(
            current.status,
            SurvivalStatus::Strained | SurvivalStatus::Critical
        ));
    }

    #[test]
    fn well_fed_environment_keeps_needs_nourished() {
        let snapshot = NeedsSnapshot::from_profile(&profile());
        let abundant_observation = AgentWorldObservation {
            caloric_access: 1.0,
            hydration_access: 1.0,
            shelter_quality: 1.0,
            ..AgentWorldObservation::default()
        };

        let mut current = snapshot;
        for _ in 0..20 {
            current = current.step(&abundant_observation, 1.0, EffortFocus::none(), 1.0);
        }

        assert!(matches!(current.status, SurvivalStatus::Nourished));
        assert!(!current.is_lethal());
    }

    #[test]
    fn low_physical_capacity_gains_less_from_identical_access() {
        let observation = AgentWorldObservation {
            caloric_access: 1.0,
            hydration_access: 1.0,
            shelter_quality: 1.0,
            ..AgentWorldObservation::default()
        };

        let mut capable = NeedsSnapshot::from_profile(&profile());
        let mut incapacitated = NeedsSnapshot::from_profile(&profile());
        for _ in 0..5 {
            capable = capable.step(&observation, 1.0, EffortFocus::none(), 0.5);
            incapacitated = incapacitated.step(&observation, 0.1, EffortFocus::none(), 0.5);
        }

        assert!(incapacitated.glucose < capable.glucose);
        assert!(incapacitated.hydration < capable.hydration);
    }

    #[test]
    fn active_food_focus_gains_more_glucose_than_no_focus_with_identical_access() {
        let observation = AgentWorldObservation {
            caloric_access: 0.5,
            hydration_access: 0.5,
            shelter_quality: 0.5,
            ..AgentWorldObservation::default()
        };
        let focused = EffortFocus {
            food: 1.5,
            water: 1.0,
            shelter: 1.0,
            activity: 1.0,
            meals: Meals::Implicit,
            sweated: None,
            drinks: Drinks::Implicit,
        };

        // Hourly steps: over longer ones both humans would fill their
        // glycogen stores and the difference would vanish.
        let hour = crate::humans::rates::HOUR_YEARS;
        let mut unfocused = NeedsSnapshot::from_profile(&profile());
        let mut food_focused = NeedsSnapshot::from_profile(&profile());
        for _ in 0..5 {
            unfocused = unfocused.step(&observation, 1.0, EffortFocus::none(), hour);
            food_focused = food_focused.step(&observation, 1.0, focused, hour);
        }

        assert!(food_focused.glucose > unfocused.glucose);
        // Focus on food specifically shouldn't also boost hydration.
        assert!((food_focused.hydration - unfocused.hydration).abs() < 1e-9);
    }

    #[test]
    fn eating_refills_glycogen_in_a_meal_and_not_eating_takes_in_nothing() {
        let observation = AgentWorldObservation {
            caloric_access: 1.0,
            hydration_access: 1.0,
            shelter_quality: 1.0,
            ..AgentWorldObservation::default()
        };
        let minute = crate::humans::rates::HOUR_YEARS / 60.0;
        let mut hungry = NeedsSnapshot::from_profile(&profile());
        hungry.glucose = 0.3;
        let eating = EffortFocus {
            meals: Meals::Eating,
            ..EffortFocus::none()
        };
        let not_eating = EffortFocus {
            meals: Meals::NotEating,
            ..EffortFocus::none()
        };
        let mut fed = hungry.clone();
        let mut unfed = hungry.clone();
        for _ in 0..20 {
            fed = fed.step(&observation, 1.0, eating, minute);
            unfed = unfed.step(&observation, 1.0, not_eating, minute);
        }
        // Twenty minutes at the table takes an empty-ish store most of the
        // way to full; twenty minutes of anything else only drains it.
        assert!(fed.glucose > 0.9, "fed {}", fed.glucose);
        assert!(unfed.glucose < hungry.glucose);
        // 64.5 minutes of eating a day carries the day's intake ceiling.
        let day_at_table = MEAL_RATE_DAYS_PER_DAY * EATING_MINUTES_PER_DAY / (24.0 * 60.0);
        assert!((day_at_table - MAX_EATING_DAYS_PER_DAY).abs() < 1e-12);
    }

    #[test]
    fn drinking_takes_water_at_swallowing_speed_and_not_drinking_none() {
        let observation = AgentWorldObservation {
            caloric_access: 1.0,
            hydration_access: 1.0,
            shelter_quality: 1.0,
            ..AgentWorldObservation::default()
        };
        let minute = crate::humans::rates::HOUR_YEARS / 60.0;
        let mut thirsty = NeedsSnapshot::from_profile(&profile());
        thirsty.hydration = 0.5;
        let drinking = EffortFocus {
            drinks: Drinks::Drinking,
            ..EffortFocus::none()
        };
        let not_drinking = EffortFocus {
            drinks: Drinks::NotDrinking,
            ..EffortFocus::none()
        };
        let drunk = thirsty.step(&observation, 1.0, drinking, minute);
        let dry = thirsty.step(&observation, 1.0, not_drinking, minute);
        // A minute at 10 mL/s is 0.6 L of a 10.5 L reserve.
        let gained = drunk.hydration - dry.hydration;
        assert!(
            (gained - 0.6 / HYDRATION_RESERVE_L).abs() < 1e-9,
            "gained {gained}"
        );
        assert!(dry.hydration < thirsty.hydration);
    }
}
