//! What the town's school and clinic are paid (Phase 4b Task 8).
//!
//! Gem School and Gem Health get nothing from a government: the island has
//! none (D62). They charge what New Zealand ones charge people the state does
//! not pay for:
//!
//! - **The school** charges each child of school age a full year's tuition
//!   (`unfunded_primary_tuition_2026`), month by month with the home's other
//!   bills (`housing.rs`), and only for the teaching that was done: a month in
//!   which its teachers worked half their hours costs half as much.
//! - **The clinic** charges for each consultation
//!   (`unfunded_gp_consultation_fee_2026`). A household comes to need one as
//!   often as New Zealanders see a doctor (`gp_visits_per_patient_year`). An
//!   adult of it then goes, once the doctor is at work and there is the money
//!   beyond a month's food, and it takes the length of an appointment.

use mk_core::human::HumanStatus;

use super::economy::enterprise::ROSTER_DAY_S;
use super::economy::money::{BillingAccount, Cents, Holder, CENTS_PER_DOLLAR};
use super::embodiment::{CognitionProvider, MINIMUM_ADULT_CONSENT_AGE_YEARS};
use super::housing::SECONDS_PER_YEAR;
use super::labour::LabourError;
use super::life::{answers_the_body, is_working, IslandLife, IslandLifeError};
use super::society::FORTNIGHT_HOURS;
use super::town;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// What schooling and seeing a doctor cost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServiceModels {
    pub tuition_cents_per_year: f64,
    pub consultation_cents: Cents,
    pub visits_per_person_year: f64,
    pub consultation_s: f64,
}

impl ServiceModels {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let point = |key: &str| {
            library
                .item(ReferenceDomain::Industry, key)
                .and_then(|i| i.point())
                .ok_or_else(|| format!("industry/{key} is missing"))
        };
        let dollar = CENTS_PER_DOLLAR as f64;
        Ok(Self {
            tuition_cents_per_year: point("unfunded_primary_tuition_2026")? * dollar,
            consultation_cents: (point("unfunded_gp_consultation_fee_2026")? * dollar).round()
                as Cents,
            visits_per_person_year: point("gp_visits_per_patient_year")?,
            consultation_s: point("gp_appointment_minutes_2026")? * 60.0,
        })
    }

    /// Tuition for `children` over a month of which `taught` (0 to 1) was
    /// taught.
    pub fn tuition_cents(&self, children: usize, month_s: u64, taught: f64) -> Cents {
        (self.tuition_cents_per_year * children as f64 * month_s as f64 / SECONDS_PER_YEAR
            * taught.clamp(0.0, 1.0))
        .round() as Cents
    }
}

impl IslandLife {
    pub(super) fn service_models(&self) -> Result<ServiceModels, IslandLifeError> {
        ServiceModels::from_reference(self.labour.library())
            .map_err(|e| IslandLifeError::Labour(LabourError::MissingReference(e)))
    }

    /// The share of a month's teaching that `hours` of it make (0 to 1).
    pub(super) fn share_taught(&self, hours: f64, month_s: u64) -> f64 {
        let teachers = self
            .money
            .as_ref()
            .and_then(|m| m.enterprise(town::SCHOOL))
            .map_or(0, |e| {
                e.staff.iter().filter(|s| !s.admin).count()
                    + e.vacancies.iter().filter(|v| !v.admin).count()
            });
        let fortnights = month_s as f64 / (14 * ROSTER_DAY_S) as f64;
        let full = teachers as f64 * FORTNIGHT_HOURS * fortnights;
        if full > 0.0 {
            (hours / full).min(1.0)
        } else {
            0.0
        }
    }

    /// Whether the town's doctor is at work this minute.
    pub(super) fn doctor_is_in(&self) -> bool {
        self.town_doctor().is_some_and(|doctor| {
            self.is_free_in_town(&doctor)
                && self
                    .humans
                    .registry
                    .get_human(&doctor)
                    .is_some_and(|h| is_working(h.economy_action.kind))
        })
    }

    /// Whether `id` is alive, awake and on the town's cell.
    pub(super) fn is_in_town(&self, id: &str) -> bool {
        self.town_cell.is_some_and(|cell| {
            self.humans.registry.get_human(id).is_some_and(|h| {
                matches!(h.profile.status, HumanStatus::Alive)
                    && !h.circadian.asleep
                    && (h.position.row, h.position.col) == (cell.0 as i32, cell.1 as i32)
            })
        })
    }

    /// Whether `id` is in the town and not already busy.
    pub(super) fn is_free_in_town(&self, id: &str) -> bool {
        self.is_in_town(id) && !self.is_on_an_errand(id)
    }

    /// `id` and whoever shares their home in the town.
    fn at_home_with(&self, id: &str) -> Vec<String> {
        self.town_household(id)
            .and_then(|household| self.town_households().remove(&household))
            .unwrap_or_else(|| vec![id.to_string()])
    }

    /// Who the doctor should look at when `id` comes: themselves if they are
    /// ill, or whoever is at home.
    fn patient_of(&self, id: &str) -> Option<String> {
        if self.needs_the_doctor(id) {
            return Some(id.to_string());
        }
        self.at_home_with(id)
            .into_iter()
            .find(|member| self.needs_the_doctor(member))
    }

    /// Whether `id` has a consultation's fee beyond a month's food at home.
    pub(super) fn can_pay_the_doctor(&self, id: &str) -> Result<bool, IslandLifeError> {
        let Some(money) = self.money.as_ref() else {
            return Ok(false);
        };
        let food = self.month_of_food_cents(&self.at_home_with(id), money.month_s)?;
        let held = money.ledger.balance(&Holder::Person(self.purse_of(id)));
        Ok(held - food >= self.service_models()?.consultation_cents)
    }

    /// Whether `id` could see the doctor now: grown, in the town, ill or from
    /// a household that needs to, able to pay, and the doctor is somebody
    /// else and at work.
    pub(super) fn can_see_doctor(&self, id: &str) -> Result<bool, IslandLifeError> {
        let household = self.town_household(id);
        let needed = self.patient_of(id).is_some()
            || self.housing.as_ref().is_some_and(|h| {
                h.homes
                    .iter()
                    .any(|home| Some(&home.household) == household.as_ref() && home.care_due >= 1.0)
            });
        let grown = self
            .humans
            .registry
            .get_human(id)
            .is_some_and(|h| h.development.age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS);
        Ok(needed
            && grown
            && self.is_free_in_town(id)
            && self.doctor_is_in()
            && self.town_doctor().as_deref() != Some(id)
            && self.can_pay_the_doctor(id)?)
    }

    /// An hour of the town's need for a doctor, and whoever goes to see one.
    pub(super) fn town_care_step(&mut self, dt_s: f64) -> Result<(), IslandLifeError> {
        if self.housing.is_none() {
            return Ok(());
        }
        let per_s = self.service_models()?.visits_per_person_year / SECONDS_PER_YEAR;
        let households = self.town_households();
        if let Some(housing) = self.housing.as_mut() {
            for home in &mut housing.homes {
                let members = households.get(&home.household).map_or(0, Vec::len);
                home.care_due += per_s * dt_s * members as f64;
            }
        }
        // The town's people, and anybody ill who has walked in.
        let mut callers: Vec<String> = households.values().flatten().cloned().collect();
        let ill = &self.illness;
        for id in ill.infections.keys().chain(ill.aches.cystitis.keys()) {
            if !callers.contains(id) {
                callers.push(id.clone());
            }
        }
        for id in &callers {
            // Illness is a reason to get up.
            let willing = matches!(self.cognition_provider(id), CognitionProvider::Native)
                && (self.patient_of(id).is_some()
                    || self
                        .humans
                        .registry
                        .get_human(id)
                        .is_some_and(|h| !answers_the_body(h.economy_action.kind)));
            if willing && !self.actions.visit_in_hand() && self.can_see_doctor(id)? {
                self.submit_native_timed_action(super::actions::NativeTimedActionCommand {
                    inhabitant_id: id.clone(),
                    request: super::actions::TimedActionRequest::SeeDoctor,
                })
                .map_err(|e| IslandLifeError::Audit(e.to_string()))?;
            }
        }
        Ok(())
    }

    /// `id` has seen the doctor: they pay for it. Returns what they paid.
    pub(super) fn finish_consultation(&mut self, id: &str) -> Result<Cents, IslandLifeError> {
        let fee = self.service_models()?.consultation_cents;
        let household = self.town_household(id);
        let now_s = self.sim_time_s;
        if let Some(patient) = self.patient_of(id) {
            self.doctor_sees(&patient);
        }
        let purse = self.purse_of(id);
        let (Some(housing), Some(money)) = (self.housing.as_mut(), self.money.as_mut()) else {
            return Ok(0);
        };
        if let Some(home) = housing
            .homes
            .iter_mut()
            .find(|h| Some(&h.household) == household.as_ref())
        {
            home.care_due = (home.care_due - 1.0).max(0.0);
        }
        let mut account = BillingAccount::new();
        account.bill(now_s, fee);
        money
            .pay_bill(now_s, &purse, &mut account, town::HEALTH, fee)
            .map_err(IslandLifeError::Economy)
    }
}
