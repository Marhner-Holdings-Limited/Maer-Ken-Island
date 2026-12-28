//! Turning up for work: shifts, sick leave, annual leave and warnings (owner,
//! 2026-12-28).
//!
//! A full-time job is five shifts a week of eight paid hours, with half an
//! hour for a meal. The island's sun takes 36 hours, so nobody's body clock
//! keeps to it (`humans::circadian`) and a start by the clock would come to
//! fall in the night of some of them. A shift starts instead an hour after
//! its worker gets up.
//!
//! Whoever is not coming either rings in sick, is on leave they asked for and
//! were given, or simply does not come. The business keeps the record; what
//! is done about it waits for its manager, or Gem-D while it has none
//! (`IslandLife::attendance_reviewers`).

use serde::{Deserialize, Serialize};

use super::enterprise::ROSTER_DAY_S;

/// Paid sick days in a year (owner, 2026-12-28). New Zealand's minimum has
/// been ten since 2021; five was the minimum before that.
pub const SICK_DAYS_A_YEAR: u32 = 5;
pub const YEAR_S: u64 = 365 * ROSTER_DAY_S;

/// Paid hours in a shift and the unpaid meal break in it.
pub const SHIFT_H: f64 = 8.0;
pub const MEAL_BREAK_S: u64 = 1_800;
pub const SHIFTS_A_WEEK: u32 = 5;
const WEEK_S: u64 = 7 * ROSTER_DAY_S;

/// From getting up to being due at work. A choice.
const TO_GET_READY_S: u64 = 3_600;
/// The least sleep that makes a night of it: whoever wakes from less was
/// napping, or will go back to bed. A choice.
const NIGHT_S: u64 = 3 * 3_600;
/// The least time between the starts of two shifts, however they slept. A
/// choice.
const BETWEEN_STARTS_S: u64 = 16 * 3_600;

/// Leave is asked for in weeks, a fortnight ahead. Choices.
pub const LEAVE_SHIFTS: u32 = SHIFTS_A_WEEK;
pub const LEAVE_NOTICE_S: u64 = 14 * ROSTER_DAY_S;

/// How long going through one business's attendance takes. A choice.
pub const REVIEW_S: f64 = 900.0;

/// Shifts in a year of 52 weeks less the four on leave.
const SHIFTS_A_YEAR: f64 = 48.0 * SHIFTS_A_WEEK as f64;
/// Days off sick in a year, New Zealand, 2024
/// (`industry/attendance.json`, `days_absent_per_employee`).
pub const SICK_DAYS_TAKEN_A_YEAR: f64 = 6.7;
/// Chance that somebody ill on one shift still is on the next: two days off
/// at a time on average. A choice.
const STILL_ILL: f64 = 0.5;

/// Chance that somebody of usual conscientiousness does not come to a shift
/// and says nothing, and how many times as likely each standard deviation
/// less conscientious makes it. That the less conscientious miss more work
/// is measured (Störmer & Fahr 2010); both sizes are choices.
const NO_SHOW: f64 = 0.01;
const NO_SHOW_PER_SD: f64 = 2.0;

/// Chance of falling ill for a shift, given how they were for the last one.
/// It settles at [`SICK_DAYS_TAKEN_A_YEAR`].
pub fn chance_ill(ill_last_shift: bool) -> f64 {
    let share = SICK_DAYS_TAKEN_A_YEAR / SHIFTS_A_YEAR;
    if ill_last_shift {
        STILL_ILL
    } else {
        share * (1.0 - STILL_ILL) / (1.0 - share)
    }
}

/// Chance of not coming and not saying so, for somebody this many standard
/// deviations more conscientious than usual.
pub fn chance_no_show(conscientiousness_sd: f64) -> f64 {
    (NO_SHOW * NO_SHOW_PER_SD.powf(-conscientiousness_sd)).min(1.0)
}

/// What somebody does about a shift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plan {
    GoingIn,
    /// Rang in sick; `paid` while they have sick days left.
    Sick {
        paid: bool,
    },
    OnLeave,
    /// Not going, and has told nobody.
    NotGoing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shift {
    pub start_s: u64,
    pub plan: Plan,
    pub worked_s: f64,
    /// There was a time in it when there was no work to be done.
    #[serde(default)]
    pub nothing_to_do: bool,
}

impl Shift {
    pub fn end_s(&self) -> u64 {
        self.start_s + (SHIFT_H * 3_600.0) as u64 + MEAL_BREAK_S
    }

    /// Whether they should be at work now.
    pub fn is_on(&self, now_s: u64) -> bool {
        self.plan == Plan::GoingIn && now_s < self.end_s() && self.worked_s < SHIFT_H * 3_600.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    Sick { paid: bool },
    Leave,
    NoShow,
}

/// A shift somebody was not at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Absence {
    pub shift_s: u64,
    pub reason: Reason,
    /// Whoever has been through it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_by: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WarningLevel {
    First,
    Second,
    Final,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub at_s: u64,
    pub level: WarningLevel,
    pub by: String,
    /// The shift they did not come to.
    pub shift_s: u64,
}

/// Annual leave somebody has asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeaveRequest {
    pub from_s: u64,
    pub shifts_left: u32,
    /// Waiting for an answer until somebody approves it.
    #[serde(default)]
    pub approved: bool,
}

/// One worker's attendance at one business.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attendance {
    /// When they went to sleep, while they are.
    pub asleep_since_s: Option<u64>,
    /// When they got up from a night's sleep, until they are due at work that
    /// day or have the day off.
    pub got_up_s: Option<u64>,
    pub shift: Option<Shift>,
    pub last_start_s: Option<u64>,
    pub week: u64,
    pub shifts_this_week: u32,
    pub ill: bool,
    /// The year of the job they are in, and sick days taken in it.
    pub started_s: Option<u64>,
    pub sick_year: u64,
    pub sick_days_taken: u32,
    pub leave: Option<LeaveRequest>,
    /// Asked, and told no: they do not ask again before this.
    pub ask_again_s: u64,
    pub absences: Vec<Absence>,
    pub warnings: Vec<Warning>,
}

/// What became of a worker's roster in a step, for the caller to book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Began {
    Nothing,
    PaidSickDay,
    LeaveDay,
}

/// What came of going through somebody's attendance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    NothingWrong,
    Warned,
    Sacked,
}

impl Attendance {
    pub fn sick_days_left(&self) -> u32 {
        SICK_DAYS_A_YEAR.saturating_sub(self.sick_days_taken)
    }

    /// Whether anything here waits for the manager.
    pub fn needs_a_look(&self) -> bool {
        self.absences.iter().any(|a| a.seen_by.is_none())
            || self.leave.as_ref().is_some_and(|l| !l.approved)
    }

    /// One step of the roster: end the shift that is over, and start the
    /// next when it is due. `draws` are even draws in [0, 1), made only when
    /// a shift starts.
    pub fn step(
        &mut self,
        now_s: u64,
        asleep: bool,
        conscientiousness_sd: f64,
        leave_balance_h: f64,
        draws: impl FnOnce() -> [f64; 2],
    ) -> Began {
        let started_s = *self.started_s.get_or_insert(now_s);
        let year = (now_s - started_s) / YEAR_S;
        if year != self.sick_year {
            self.sick_year = year;
            self.sick_days_taken = 0;
        }
        if asleep {
            self.asleep_since_s.get_or_insert(now_s);
        } else if self
            .asleep_since_s
            .take()
            .is_some_and(|since| now_s >= since + NIGHT_S)
        {
            self.got_up_s = Some(now_s);
        }
        if let Some(shift) = self.shift.take_if(|s| now_s >= s.end_s()) {
            let came = shift.worked_s > 0.0 || shift.nothing_to_do;
            if matches!(shift.plan, Plan::GoingIn | Plan::NotGoing) && !came {
                self.absent(shift.start_s, Reason::NoShow);
            }
        }
        let week = now_s / WEEK_S;
        if week != self.week {
            self.week = week;
            self.shifts_this_week = 0;
        }
        if self
            .got_up_s
            .take_if(|up| now_s >= *up + TO_GET_READY_S)
            .is_none()
        {
            return Began::Nothing;
        }
        let day_off = self.shift.is_some()
            || self.shifts_this_week >= SHIFTS_A_WEEK
            || self
                .last_start_s
                .is_some_and(|s| now_s < s + BETWEEN_STARTS_S);
        if day_off {
            return Began::Nothing;
        }
        self.shifts_this_week += 1;
        self.last_start_s = Some(now_s);
        let [health, will] = draws();
        self.ill = health < chance_ill(self.ill);
        let (plan, began) = if self.on_leave_from(now_s, leave_balance_h) {
            self.absent(now_s, Reason::Leave);
            (Plan::OnLeave, Began::LeaveDay)
        } else if self.ill {
            let paid = self.sick_days_left() > 0;
            self.sick_days_taken += 1;
            self.absent(now_s, Reason::Sick { paid });
            let began = if paid {
                Began::PaidSickDay
            } else {
                Began::Nothing
            };
            (Plan::Sick { paid }, began)
        } else if will < chance_no_show(conscientiousness_sd) {
            (Plan::NotGoing, Began::Nothing)
        } else {
            (Plan::GoingIn, Began::Nothing)
        };
        self.shift = Some(Shift {
            start_s: now_s,
            plan,
            worked_s: 0.0,
            nothing_to_do: false,
        });
        if self.leave.is_none()
            && now_s >= self.ask_again_s
            && leave_balance_h >= LEAVE_SHIFTS as f64 * SHIFT_H
        {
            self.leave = Some(LeaveRequest {
                from_s: now_s + LEAVE_NOTICE_S,
                shifts_left: LEAVE_SHIFTS,
                approved: false,
            });
        }
        began
    }

    /// Whether this shift is one of leave: it was approved, has come, and
    /// they have the hours for it. An answer that never came is a no.
    fn on_leave_from(&mut self, now_s: u64, leave_balance_h: f64) -> bool {
        let Some(leave) = self.leave.as_mut().filter(|l| now_s >= l.from_s) else {
            return false;
        };
        if !leave.approved || leave.shifts_left == 0 || leave_balance_h < SHIFT_H {
            self.leave = None;
            return false;
        }
        leave.shifts_left -= 1;
        if leave.shifts_left == 0 {
            self.leave = None;
        }
        true
    }

    fn absent(&mut self, shift_s: u64, reason: Reason) {
        self.absences.push(Absence {
            shift_s,
            reason,
            // They were told already that they could have it.
            seen_by: (reason == Reason::Leave).then(String::new),
        });
    }

    /// `by` goes through what waits here: a warning if they have missed
    /// shifts without a word, or the sack if they have had their final one,
    /// and an answer to a request for leave, which is yes unless
    /// `another_away`. Whoever rang in sick is left alone, paid or not.
    pub fn go_through(&mut self, now_s: u64, by: &str, another_away: bool) -> Verdict {
        let mut missed = None;
        for absence in &mut self.absences {
            if absence.seen_by.is_none() {
                absence.seen_by = Some(by.to_string());
                if absence.reason == Reason::NoShow {
                    missed = Some(absence.shift_s);
                }
            }
        }
        // A warning counts for a year. A choice, though a usual one.
        let live: Vec<&Warning> = self
            .warnings
            .iter()
            .filter(|w| now_s < w.at_s + YEAR_S)
            .collect();
        let verdict = match missed {
            None => Verdict::NothingWrong,
            // Only a shift missed since they were told is held against them.
            Some(shift_s)
                if live
                    .iter()
                    .any(|w| w.level == WarningLevel::Final && shift_s > w.at_s) =>
            {
                return Verdict::Sacked;
            }
            Some(shift_s) => {
                let level = match live.len() {
                    0 => WarningLevel::First,
                    1 => WarningLevel::Second,
                    _ => WarningLevel::Final,
                };
                self.warnings.push(Warning {
                    at_s: now_s,
                    level,
                    by: by.to_string(),
                    shift_s,
                });
                Verdict::Warned
            }
        };
        if self.leave.as_ref().is_some_and(|l| !l.approved) {
            if another_away {
                self.leave = None;
                self.ask_again_s = now_s + LEAVE_NOTICE_S;
            } else if let Some(leave) = self.leave.as_mut() {
                leave.approved = true;
            }
        }
        verdict
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: u64 = 3_600;

    /// Run `days` with sleep from 16:00 to 24:00, working whatever they go
    /// in for, and return the attendance.
    fn run(
        a: &mut Attendance,
        days: u64,
        leave_h: f64,
        mut draws: impl FnMut(u64) -> [f64; 2],
    ) -> Vec<Began> {
        let mut began = Vec::new();
        for h in 0..days * 24 {
            let now = h * H;
            let b = a.step(now, h % 24 >= 16, 0.0, leave_h, || draws(h / 24));
            if b != Began::Nothing {
                began.push(b);
            }
            if let Some(shift) = a.shift.as_mut().filter(|s| s.is_on(now)) {
                shift.worked_s += H as f64;
            }
        }
        began
    }

    const WELL: [f64; 2] = [0.99, 0.99];

    #[test]
    fn a_week_is_five_shifts_of_eight_hours() {
        let mut a = Attendance::default();
        let mut worked = 0.0;
        for h in 0..7 * 24 {
            let now = h * H;
            a.step(now, h % 24 >= 16, 0.0, 0.0, || WELL);
            if let Some(shift) = a.shift.as_mut().filter(|s| s.is_on(now)) {
                shift.worked_s += H as f64;
                worked += 1.0;
            }
        }
        assert_eq!(a.shifts_this_week, 5);
        assert_eq!(worked, 40.0);
        assert!(a.absences.is_empty());
    }

    #[test]
    fn a_nap_is_not_a_night_and_nobody_starts_work_in_the_evening() {
        let mut a = Attendance::default();
        let mut starts = Vec::new();
        for h in 0..14 * 24 {
            // A night from 16:00, and a two-hour nap at 10:00.
            let asleep = h % 24 >= 16 || (10..12).contains(&(h % 24));
            a.step(h * H, asleep, 0.0, 0.0, || WELL);
            if a.last_start_s == Some(h * H) {
                starts.push(h % 24);
            }
        }
        assert_eq!(starts, [1; 10]);
    }

    #[test]
    fn the_sixth_sick_day_of_a_year_is_unpaid_and_a_new_year_starts_again() {
        let mut a = Attendance::default();
        // Ill for the first eight shifts.
        let began = run(&mut a, 10, 0.0, |_| [0.0, 0.99]);
        assert_eq!(began, [Began::PaidSickDay; 5]);
        assert_eq!(a.sick_days_left(), 0);
        let paid = |a: &Attendance| {
            a.absences
                .iter()
                .filter(|x| x.reason == Reason::Sick { paid: true })
                .count()
        };
        assert_eq!((paid(&a), a.absences.len()), (5, 8));
        // Being ill is no offence, with sick days left or without.
        assert_eq!(
            a.go_through(11 * 24 * H, "Gem-D", false),
            Verdict::NothingWrong
        );
        assert!(a.warnings.is_empty() && !a.needs_a_look());
        a.step(YEAR_S + H, false, 0.0, 0.0, || WELL);
        assert_eq!(a.sick_days_left(), SICK_DAYS_A_YEAR);
    }

    #[test]
    fn three_warnings_and_then_the_sack() {
        let mut a = Attendance::default();
        run(&mut a, 5, 0.0, |_| [0.99, 0.0]);
        assert!(a.absences.len() >= 4 && a.needs_a_look());
        assert!(a.warnings.is_empty(), "nobody has looked yet");
        // However many shifts it was, they are told once before the next.
        let day = |d: u64| d * 24 * H;
        assert_eq!(a.go_through(day(5), "Gem-D", false), Verdict::Warned);
        assert_eq!(a.go_through(day(5), "Gem-D", false), Verdict::NothingWrong);
        let miss = |a: &mut Attendance, d: u64| {
            a.absent(day(d), Reason::NoShow);
            a.go_through(day(d) + H, "Gem-D", false)
        };
        assert_eq!(miss(&mut a, 6), Verdict::Warned);
        assert_eq!(miss(&mut a, 7), Verdict::Warned);
        let levels: Vec<_> = a.warnings.iter().map(|w| w.level).collect();
        assert_eq!(
            levels,
            [
                WarningLevel::First,
                WarningLevel::Second,
                WarningLevel::Final
            ]
        );
        // A shift missed before the final warning was given is part of it.
        assert_eq!(
            {
                a.absent(day(7), Reason::NoShow);
                a.go_through(day(8), "Gem-D", false)
            },
            Verdict::Warned
        );
        let mut later = a.clone();
        assert_eq!(miss(&mut a, 9), Verdict::Sacked);
        // A year on the warnings no longer count.
        assert_eq!(miss(&mut later, 400), Verdict::Warned);
        assert_eq!(later.warnings.last().unwrap().level, WarningLevel::First);
    }

    #[test]
    fn leave_is_taken_only_once_it_has_been_given() {
        let ask = |answer: Option<bool>| {
            let mut a = Attendance::default();
            run(&mut a, 2, 40.0, |_| WELL);
            assert!(a.leave.is_some() && a.needs_a_look());
            if let Some(another_away) = answer {
                a.go_through(48 * H, "Gem-D", another_away);
            }
            let mut days = 0;
            for h in 48..40 * 24 {
                let b = a.step(h * H, h % 24 >= 16, 0.0, 40.0, || WELL);
                days += u32::from(b == Began::LeaveDay);
                if let Some(s) = a.shift.as_mut().filter(|s| s.is_on(h * H)) {
                    s.worked_s += H as f64;
                }
                // One week of it is enough to see.
                if days == LEAVE_SHIFTS {
                    break;
                }
            }
            assert!(a.warnings.is_empty());
            assert!(a.absences.iter().all(|x| x.reason == Reason::Leave));
            days
        };
        assert_eq!(ask(Some(false)), LEAVE_SHIFTS);
        assert_eq!(ask(Some(true)), 0, "somebody else was away");
        assert_eq!(ask(None), 0, "nobody answered");
    }

    #[test]
    fn illness_settles_at_the_measured_rate() {
        let well_to_ill = chance_ill(false);
        let share = well_to_ill / (well_to_ill + 1.0 - chance_ill(true));
        assert!((share * SHIFTS_A_YEAR - SICK_DAYS_TAKEN_A_YEAR).abs() < 1e-9);
    }

    #[test]
    fn the_less_conscientious_miss_more() {
        assert!(chance_no_show(-1.0) > chance_no_show(0.0));
        assert!(chance_no_show(0.0) > chance_no_show(1.0));
    }
}
