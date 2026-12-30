//! When babies learn to move about and to speak (D50).
//!
//! Each child has two places of their own among children, one for moving and
//! one for speaking, and keeps them, since they are read off their genome: a
//! child who sits early walks early.
//! Moving follows the ages the World Health Organization measured in 816
//! children (2006); speaking follows what the parents of 41,465 American
//! children said they could do by a given age (Sheldrick et al. 2019).
//!
//! Figures: `fixtures/reference/humans/milestones.json`.

use super::lifecycle::{genome_normal_quantile, standard_normal_quantile};
use super::HumanBeing;
use crate::agents::ActionKind;

/// By this age (years) even the slowest does all of it.
const BY_AGE_YEARS: f64 = 10.0;
/// Days in a month, as the WHO counted them.
const DAYS_PER_MONTH: f64 = 30.4375;
const MONTHS_PER_YEAR: f64 = 365.25 / DAYS_PER_MONTH;

/// The furthest a small child has got in moving about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Moving {
    LiesWhereTheyArePut,
    SitsUp,
    StandsHoldingOn,
    Crawls,
    WalksHoldingOn,
    StandsAlone,
    Walks,
}

/// Mean and spread (standard deviation) of the age (months) each is reached.
const MOVING: [(Moving, f64, f64); 6] = [
    (Moving::SitsUp, 6.0, 1.1),
    (Moving::StandsHoldingOn, 7.6, 1.4),
    (Moving::Crawls, 8.5, 1.7),
    (Moving::WalksHoldingOn, 9.2, 1.5),
    (Moving::StandsAlone, 11.0, 1.9),
    (Moving::Walks, 12.1, 1.8),
];

/// The furthest a small child has got in speaking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Speaking {
    CriesAndCoos,
    Babbles,
    CallsTheirParents,
    NamesThings,
    PutsWordsTogether,
    IsUnderstood,
}

/// Age (months), and the share of children whose parents said "very much"
/// when asked if they did it.
const SPEAKING: [(Speaking, f64, f64); 5] = [
    (Speaking::Babbles, 9.0, 0.44),
    (Speaking::CallsTheirParents, 12.0, 0.66),
    (Speaking::NamesThings, 18.0, 0.82),
    (Speaking::PutsWordsTogether, 24.0, 0.93),
    (Speaking::IsUnderstood, 36.0, 0.90),
];
/// By this age (months), this share at least were understood.
const NEARLY_ALL_UNDERSTOOD: (f64, f64) = (48.0, 0.99);

/// How far children differ in the age they learn to speak, as a standard
/// deviation of its logarithm: as wide as the two ages at which parents were
/// asked if others understood their child allow.
fn speaking_spread() -> f64 {
    let (_, age, share) = SPEAKING[SPEAKING.len() - 1];
    let (later, nearly_all) = NEARLY_ALL_UNDERSTOOD;
    (later / age).ln() / (standard_normal_quantile(nearly_all) - standard_normal_quantile(share))
}

impl Moving {
    /// At `age_years`, for a child `late` standard deviations later than the
    /// mean.
    fn at(age_years: f64, late: f64) -> Self {
        if age_years >= BY_AGE_YEARS {
            return Self::Walks;
        }
        let months = age_years * MONTHS_PER_YEAR;
        MOVING
            .iter()
            .rev()
            .find(|(_, mean, sd)| months >= mean + sd * late)
            .map_or(Self::LiesWhereTheyArePut, |(stage, ..)| *stage)
    }

    pub fn of(human: &HumanBeing) -> Self {
        Self::at(
            human.development.age_years,
            genome_normal_quantile(&human.genetics, "learning to move"),
        )
    }

    /// In words, for whoever is looking.
    pub fn in_words(self) -> &'static str {
        match self {
            Self::LiesWhereTheyArePut => "Lies where they are put",
            Self::SitsUp => "Sits up",
            Self::StandsHoldingOn => "Stands holding on",
            Self::Crawls => "Crawls",
            Self::WalksHoldingOn => "Walks holding on",
            Self::StandsAlone => "Stands alone",
            Self::Walks => "Walks",
        }
    }

    /// What a child who has got this far does instead of `kind`, if they
    /// cannot do it: nobody explores before they crawl, or fetches and
    /// carries before they walk. `None` means the action stands.
    pub fn substitute(self, kind: ActionKind) -> Option<ActionKind> {
        let gets_about = self >= Self::Crawls;
        match kind {
            ActionKind::Explore | ActionKind::Move if !gets_about => Some(ActionKind::Idle),
            ActionKind::Gather | ActionKind::Transfer if self < Self::Walks => {
                Some(if gets_about {
                    ActionKind::Explore
                } else {
                    ActionKind::Idle
                })
            }
            _ => None,
        }
    }
}

impl Speaking {
    /// At `age_years`, for a child `late` standard deviations later than the
    /// middle.
    fn at(age_years: f64, late: f64) -> Self {
        if age_years >= BY_AGE_YEARS {
            return Self::IsUnderstood;
        }
        let months = age_years * MONTHS_PER_YEAR;
        let spread = speaking_spread();
        SPEAKING
            .iter()
            .rev()
            .find(|(_, age, share)| {
                months >= age * (spread * (late - standard_normal_quantile(*share))).exp()
            })
            .map_or(Self::CriesAndCoos, |(stage, ..)| *stage)
    }

    pub fn of(human: &HumanBeing) -> Self {
        Self::at(
            human.development.age_years,
            genome_normal_quantile(&human.genetics, "learning to speak"),
        )
    }

    /// In words, for whoever is looking.
    pub fn in_words(self) -> &'static str {
        match self {
            Self::CriesAndCoos => "Cries and coos",
            Self::Babbles => "Babbles",
            Self::CallsTheirParents => "Says mama and dada",
            Self::NamesThings => "Says single words",
            Self::PutsWordsTogether => "Puts words together",
            Self::IsUnderstood => "Speaks so that others understand",
        }
    }

    /// The things a child who has got this far says, wanting `need` most or
    /// nothing much, to somebody they call `parent` if it is one. `None` for
    /// a child who speaks in sentences.
    pub(super) fn says(
        self,
        need: Option<&str>,
        parent: Option<&'static str>,
    ) -> Option<&'static [&'static str]> {
        Some(match (self, need) {
            (Self::CriesAndCoos, Some(_)) => &["(cries)", "(wails)", "(fusses)"],
            (Self::CriesAndCoos, None) => &["(coos)", "(gurgles)", "(looks up)"],
            (Self::Babbles, Some(_)) => &["(cries) Mamama.", "(fusses) Nananana."],
            (Self::Babbles, None) => &["Ba-ba-ba.", "Ga.", "Da-da-da.", "Mamama."],
            (Self::CallsTheirParents, _) => match parent {
                Some("Mama") => &["Mama!", "Mama."],
                Some(_) => &["Dada!", "Dada."],
                None => &["Mama?", "Dada?"],
            },
            (Self::NamesThings, Some("hunger")) => &["Food.", "More!"],
            (Self::NamesThings, Some("thirst")) => &["Drink.", "Water."],
            (Self::NamesThings, Some("hot")) => &["Hot."],
            (Self::NamesThings, Some("cold")) => &["Cold."],
            (Self::NamesThings, Some(_)) => &["Up!", "Bed."],
            (Self::NamesThings, None) => &["Look!", "Up!", "That!"],
            (Self::PutsWordsTogether, Some("hunger")) => &["Want food.", "More food!"],
            (Self::PutsWordsTogether, Some("thirst")) => &["More water.", "Want drink."],
            (Self::PutsWordsTogether, Some("hot")) => &["Me hot.", "Too hot."],
            (Self::PutsWordsTogether, Some("cold")) => &["Me cold.", "Too cold."],
            (Self::PutsWordsTogether, Some(_)) => &["Carry me.", "Me tired."],
            (Self::PutsWordsTogether, None) => &["Go outside.", "Look at that!", "Me do it."],
            (Self::IsUnderstood, _) => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};

    #[test]
    fn the_figures_are_the_packs() {
        let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
        let get = |item: &str, row: &str, column: &str| {
            library
                .item(ReferenceDomain::Humans, item)
                .and_then(|i| i.table())
                .and_then(|t| t.get(row, column))
                .unwrap_or_else(|| panic!("{item} {row} {column}"))
        };
        let moving = [
            "sitting",
            "standing_held",
            "crawling",
            "walking_held",
            "standing",
            "walking",
        ];
        for (row, (_, mean, sd)) in moving.iter().zip(MOVING) {
            assert_eq!(get("motor_milestones", row, "mean_months"), mean, "{row}");
            assert_eq!(get("motor_milestones", row, "sd_months"), sd, "{row}");
        }
        let speaking = [
            "copies_sounds",
            "mama_dada",
            "names_five_things",
            "two_words",
            "understood",
        ];
        for (row, (_, age, share)) in speaking.iter().zip(SPEAKING) {
            assert_eq!(get("speech_milestones", row, "months"), age, "{row}");
            assert_eq!(get("speech_milestones", row, "share"), share, "{row}");
        }
        assert_eq!(
            get("speech_milestones", "understood_later", "months"),
            NEARLY_ALL_UNDERSTOOD.0
        );
        assert_eq!(
            get("speech_milestones", "understood_later", "share"),
            NEARLY_ALL_UNDERSTOOD.1
        );
    }

    /// Children spread evenly through the ranks from earliest to latest.
    fn children() -> impl Iterator<Item = f64> {
        (0..10_000).map(|i| standard_normal_quantile((f64::from(i) + 0.5) / 10_000.0))
    }

    #[test]
    fn as_many_can_at_each_age_as_were_counted() {
        for (stage, age, share) in SPEAKING {
            let can = children()
                .filter(|late| Speaking::at((age + 1e-9) / MONTHS_PER_YEAR, *late) >= stage)
                .count() as f64
                / 10_000.0;
            assert!((can - share).abs() < 0.001, "{stage:?} {can} {share}");
        }
        // The WHO's first and ninety-ninth percentiles for walking alone,
        // which were not used: 8.2 and 17.6 months. Real ages lean late.
        let walk = |months: f64| {
            children()
                .filter(|late| Moving::at(months / MONTHS_PER_YEAR, *late) == Moving::Walks)
                .count() as f64
                / 10_000.0
        };
        assert!((0.005..0.03).contains(&walk(8.2)), "{}", walk(8.2));
        assert!(walk(17.6) > 0.985, "{}", walk(17.6));
    }

    #[test]
    fn nobody_goes_backwards_and_everybody_gets_there() {
        for late in [-3.5, -1.0, 0.0, 1.0, 3.5] {
            let (mut moving, mut speaking) = (Moving::LiesWhereTheyArePut, Speaking::CriesAndCoos);
            assert_eq!(Moving::at(0.0, late), moving);
            assert_eq!(Speaking::at(0.0, late), speaking);
            for month in 1..=120 {
                let years = f64::from(month) / MONTHS_PER_YEAR;
                assert!(Moving::at(years, late) >= moving);
                assert!(Speaking::at(years, late) >= speaking);
                (moving, speaking) = (Moving::at(years, late), Speaking::at(years, late));
            }
            assert_eq!(moving, Moving::Walks);
            assert_eq!(speaking, Speaking::IsUnderstood);
        }
    }

    #[test]
    fn babies_do_only_what_they_can() {
        use ActionKind::{Explore, Gather, Idle, Move, Rest, SeekFood, Transfer};
        for kind in [Explore, Move, Gather, Transfer] {
            assert_eq!(Moving::SitsUp.substitute(kind), Some(Idle));
            assert_eq!(Moving::Walks.substitute(kind), None);
        }
        assert_eq!(Moving::Crawls.substitute(Explore), None);
        assert_eq!(Moving::Crawls.substitute(Gather), Some(Explore));
        // Crying for food and sleeping need no legs.
        for kind in [Rest, SeekFood] {
            assert_eq!(Moving::LiesWhereTheyArePut.substitute(kind), None);
        }
    }
}
