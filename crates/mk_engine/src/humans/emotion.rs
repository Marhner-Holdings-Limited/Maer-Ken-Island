//! Emotion Snapshot - dispositional baselines and real-time levels for the
//! canon's 30-emotion granular vector.
//!
//! Surfaces `docs/canon/HumanReplicationSchema.js`'s `GranularEmotionsSchema`
//! (ported in `mk_core::human::schema`, previously unread by the engine) as
//! the human's dispositional baseline for each emotion, and steps a
//! real-time `current` vector. Each of the 31 entries (the 30-entry granular
//! vector plus `contentment`) follows its cause and fades at the rate people
//! report for it ([`Feeling::lasts_h`]). What happens to somebody
//! ([`super::feelings`]) stirs feelings up at once; the rest is moved
//! by `needs`/`social_cognition`/`creativity`/`attention`/`sensory` (pain)/
//! `immune` (sickness), and by what they hold against others — grouped
//! below by the real signal each one tracks: physiological
//! satisfaction/deprivation (joy/sadness/fear/disgust/contentment/anger/
//! despair/disappointment), social trust and cooperation (love/hate/
//! resentment/jealousy/envy/contempt/schadenfreude/hope/gratitude/
//! admiration/pity), social anxiety and conflict (shame/guilt/
//! embarrassment/humiliation), and attention/creativity flow-state
//! (curiosity/boredom/pride/triumph/awe/nostalgia/surprise). It makes no
//! clinical or neuroscience claim about how emotions arise. The canon's `ComprehensiveEmotionTaxonomySchema` hormonal/social layers are
//! bridged separately in [`super::comprehensive_emotion`].
//!
//! `mk_core`'s `GranularEmotionsSchema` has 30 named f32 fields (no map),
//! so this snapshot mirrors that shape 1:1 rather than using a BTreeMap —
//! keeps trait access allocation-free and matches the schema's intent that
//! every human has all 30 emotions present, just at differing intensities.

use mk_core::human::HumanProfile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Name every everyday emotion once: as a [`Feeling`], as the field of
/// [`EmotionLevels`] that holds it, and by how many hours it lasts.
macro_rules! feelings {
    ($($feeling:ident $level:ident $lasts_h:expr;)*) => {
        /// The 31 everyday emotions.
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        #[serde(rename_all = "snake_case")]
        pub enum Feeling {
            $($feeling,)*
        }

        impl Feeling {
            pub const ALL: [Self; 31] = [$(Self::$feeling,)*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$feeling => stringify!($level),)*
                }
            }

            /// Hours until it is gone for good.
            pub fn lasts_h(self) -> f64 {
                match self {
                    $(Self::$feeling => $lasts_h,)*
                }
            }
        }

        impl EmotionLevels {
            pub fn get(&self, feeling: Feeling) -> f64 {
                match feeling {
                    $(Feeling::$feeling => self.$level,)*
                }
            }

            fn get_mut(&mut self, feeling: Feeling) -> &mut f64 {
                match feeling {
                    $(Feeling::$feeling => &mut self.$level,)*
                }
            }
        }
    };
}

/// How long joy and sadness last before they are gone for good (hours).
pub const JOY_LASTS_H: f64 = 35.0;
pub const SADNESS_LASTS_H: f64 = 120.0;

// Verduyn & Lavrijsen (2015), `emotion_episode_duration` in the humans pack:
// the median time until people were back to normal for good. They did not ask
// about every emotion, so a few last as long as the nearest one they did ask
// about (D78): love and nostalgia as being touched, hate as hatred, pity as
// compassion, despair as desperation, embarrassment as shame, envy as
// jealousy, contempt as disgust, resentment as hatred, triumph as pride, awe
// as admiration, curiosity and schadenfreude as enthusiasm.
feelings! {
    Joy joy JOY_LASTS_H;
    Sadness sadness SADNESS_LASTS_H;
    Anger anger 2.0;
    Fear fear 0.7;
    Disgust disgust 0.5;
    Surprise surprise 2.0;
    Love love 2.5;
    Hate hate 60.0;
    Pride pride 2.6;
    Shame shame 0.5;
    Guilt guilt 3.5;
    Jealousy jealousy 15.0;
    Envy envy 15.0;
    Contempt contempt 0.5;
    Awe awe 5.0;
    Nostalgia nostalgia 2.5;
    Hope hope 24.0;
    Despair despair 24.0;
    Curiosity curiosity 6.0;
    Boredom boredom 2.0;
    Relief relief 8.0;
    Disappointment disappointment 24.0;
    Gratitude gratitude 5.0;
    Resentment resentment 60.0;
    Admiration admiration 5.0;
    Pity pity 1.3;
    Schadenfreude schadenfreude 6.0;
    Embarrassment embarrassment 0.5;
    Triumph triumph 2.6;
    Humiliation humiliation 0.8;
    Contentment contentment 24.0;
}

/// Share of what is left of a feeling that lasts `lasts_h` after `hours`.
pub(super) fn left_after(hours: f64, lasts_h: f64) -> f64 {
    (GONE.ln() * hours.max(0.0) / lasts_h).exp()
}

/// Hours in a step of `dt_years`.
pub(super) fn hours(dt_years: f64) -> f64 {
    dt_years.max(0.0) * 365.25 * 24.0
}

impl EmotionLevels {
    /// All 31 everyday emotions as `(name, value)` pairs, in declaration
    /// order.
    pub fn all_pairs(&self) -> [(&'static str, f64); 31] {
        Feeling::ALL.map(|feeling| (feeling.name(), self.get(feeling)))
    }

    /// The single highest-magnitude emotion right now (by absolute value,
    /// so a strongly negative emotion like despair or humiliation can be
    /// "dominant" too), for [`super::thought`]/[`super::dialogue`]'s
    /// template selection. Ties resolve to the last tied entry in
    /// declaration order (`Iterator::max_by`'s documented tie-break), so
    /// the result is deterministic.
    pub fn dominant(&self) -> (&'static str, f64) {
        self.all_pairs()
            .into_iter()
            .max_by(|(_, a), (_, b)| {
                a.abs()
                    .partial_cmp(&b.abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .expect("all_pairs is a non-empty fixed-size array")
    }

    /// The `n` highest-magnitude emotions right now (by absolute value),
    /// most intense first, for dashboard projections that want more than
    /// just [`Self::dominant`]'s single top entry. Ties break by
    /// declaration order (stable sort). `n` is clamped to the number of
    /// tracked emotions (31).
    pub fn top_n(&self, n: usize) -> Vec<(&'static str, f64)> {
        let mut pairs = self.all_pairs().to_vec();
        pairs.sort_by(|(_, a), (_, b)| {
            b.abs()
                .partial_cmp(&a.abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        pairs.truncate(n);
        pairs
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmotionLevels {
    pub joy: f64,
    pub sadness: f64,
    pub anger: f64,
    pub fear: f64,
    pub disgust: f64,
    pub surprise: f64,
    pub love: f64,
    pub hate: f64,
    pub pride: f64,
    pub shame: f64,
    pub guilt: f64,
    pub jealousy: f64,
    pub envy: f64,
    pub contempt: f64,
    pub awe: f64,
    pub nostalgia: f64,
    pub hope: f64,
    pub despair: f64,
    pub curiosity: f64,
    pub boredom: f64,
    pub relief: f64,
    pub disappointment: f64,
    pub gratitude: f64,
    pub resentment: f64,
    pub admiration: f64,
    pub pity: f64,
    pub schadenfreude: f64,
    pub embarrassment: f64,
    pub triumph: f64,
    pub humiliation: f64,
    pub contentment: f64,
}

impl EmotionLevels {
    fn zero() -> Self {
        Self {
            joy: 0.0,
            sadness: 0.0,
            anger: 0.0,
            fear: 0.0,
            disgust: 0.0,
            surprise: 0.0,
            love: 0.0,
            hate: 0.0,
            pride: 0.0,
            shame: 0.0,
            guilt: 0.0,
            jealousy: 0.0,
            envy: 0.0,
            contempt: 0.0,
            awe: 0.0,
            nostalgia: 0.0,
            hope: 0.0,
            despair: 0.0,
            curiosity: 0.0,
            boredom: 0.0,
            relief: 0.0,
            disappointment: 0.0,
            gratitude: 0.0,
            resentment: 0.0,
            admiration: 0.0,
            pity: 0.0,
            schadenfreude: 0.0,
            embarrassment: 0.0,
            triumph: 0.0,
            humiliation: 0.0,
            contentment: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmotionSnapshot {
    /// Dispositional baseline every emotion decays toward (from canon
    /// schema, static per human).
    pub baseline: EmotionLevels,
    /// Real-time levels, stepped each tick.
    pub current: EmotionLevels,
    /// The part of `current.fear` that is fear for their life, which lasts as
    /// long as the danger does.
    #[serde(default)]
    pub fright: f64,
    /// The parts of `current.joy` and `current.sadness` that something that
    /// happened stirred up ([`Self::feel`]). They come at once and fade over
    /// hours or days.
    #[serde(default)]
    pub stirred_joy: f64,
    #[serde(default)]
    pub stirred_sadness: f64,
    /// The same for every other feeling something has stirred up.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stirred: BTreeMap<Feeling, f64>,
    /// The sorrow at a death that stays with them for years.
    #[serde(default, skip_serializing_if = "is_none_at_all")]
    pub mourning: f64,
    /// What they hold against others, worked out afresh each step before it
    /// is used, so never saved.
    #[serde(skip)]
    pub provocation: Provocation,
}

/// What somebody feels towards the people about at this moment (0-1).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Provocation {
    /// The worst they hold against anyone.
    pub held: f64,
    /// The worst they hold against anyone near enough to see.
    pub in_sight: f64,
    /// How close the closest person near enough to see is.
    pub loved_one: f64,
}

fn is_none_at_all(level: &f64) -> bool {
    *level == 0.0
}

/// Share of a feeling left when it counts as gone. A choice, not a
/// measurement: the source asked people when they were back to normal.
const GONE: f64 = 0.05;

/// A stirred feeling this faint is no longer kept track of.
const TOO_FAINT: f64 = 1e-4;

/// How fast the sorrow of a death wears off (per year).
const MOURNING_EASES_PER_YEAR: f64 = 0.5;

impl EmotionSnapshot {
    /// How much of `feeling` something has stirred up.
    pub fn stirred(&self, feeling: Feeling) -> f64 {
        match feeling {
            Feeling::Joy => self.stirred_joy,
            Feeling::Sadness => self.stirred_sadness,
            other => self.stirred.get(&other).copied().unwrap_or(0.0),
        }
    }

    /// Set how much of `feeling` is stirred up, over what they feel anyway.
    fn set_stirred(&mut self, feeling: Feeling, settled: f64, level: f64) {
        let fright = self.fright_in(feeling);
        let level = level.clamp(0.0, (1.0 - settled - fright).max(0.0));
        match feeling {
            Feeling::Joy => self.stirred_joy = level,
            Feeling::Sadness => self.stirred_sadness = level,
            other if level < TOO_FAINT => {
                self.stirred.remove(&other);
            }
            other => {
                self.stirred.insert(other, level);
            }
        }
        *self.current.get_mut(feeling) = (settled + fright + self.stirred(feeling)).clamp(0.0, 1.0);
    }

    fn fright_in(&self, feeling: Feeling) -> f64 {
        if feeling == Feeling::Fear {
            self.fright
        } else {
            0.0
        }
    }

    /// What they feel of `feeling` apart from what has just happened to them.
    fn settled(&self, feeling: Feeling) -> f64 {
        (self.current.get(feeling) - self.stirred(feeling) - self.fright_in(feeling)).max(0.0)
    }

    /// Something happened that matters to them this much (0-1): they feel it
    /// at once, on top of what they already feel.
    pub fn feel(&mut self, feeling: Feeling, matters: f64) {
        let settled = self.settled(feeling);
        let stirred = self.stirred(feeling);
        let matters = matters.clamp(0.0, 1.0);
        self.set_stirred(feeling, settled, stirred + (1.0 - stirred) * matters);
    }

    /// What events stirred up fades with time, each feeling at its own rate.
    pub fn let_feelings_fade(&mut self, dt_years: f64) {
        let hours = hours(dt_years);
        for feeling in Feeling::ALL {
            let stirred = self.stirred(feeling);
            if stirred > 0.0 {
                let settled = self.settled(feeling);
                let left = stirred * left_after(hours, feeling.lasts_h());
                self.set_stirred(feeling, settled, left);
            }
        }
        self.mourning *= (-MOURNING_EASES_PER_YEAR * dt_years.max(0.0)).exp();
        if self.mourning < TOO_FAINT {
            self.mourning = 0.0;
        }
    }

    /// How far their mood is from their usual one, in points of a scale from
    /// 0 (very unhappy) to 100 (very happy) with the usual mood at 50. Zero
    /// where nothing has stirred them.
    pub fn mood_points(&self) -> f64 {
        50.0 * (self.stirred_joy - self.stirred_sadness)
    }

    /// Somebody this close to them (0-1) has died: the sorrow that stays with
    /// them once the first days are over, and wears off over years.
    pub fn apply_grief_shock(&mut self, intensity: f64) {
        self.mourning += (1.0 - self.mourning) * intensity.clamp(0.0, 1.0);
    }

    /// Overall emotional activation right now (0-1): mean absolute deviation
    /// of `current` from `baseline` across all 31 emotions. Used by systems
    /// that need a single "how activated is this human emotionally" scalar
    /// (e.g. [`super::advanced_memory`]'s emotional-memory-enhancement
    /// coupling) without picking any one emotion as privileged.
    pub fn overall_intensity(&self) -> f64 {
        let deviations: f64 = Feeling::ALL
            .iter()
            .map(|&f| (self.current.get(f) - self.baseline.get(f)).abs())
            .sum();
        (deviations / Feeling::ALL.len() as f64).clamp(0.0, 1.0)
    }

    pub fn from_profile(profile: &HumanProfile) -> Self {
        let Some(schema) = profile.canonical_schema() else {
            return Self::defaults();
        };
        let g = &schema.granular_emotions;

        let baseline = EmotionLevels {
            joy: g.joy as f64,
            sadness: g.sadness as f64,
            anger: g.anger as f64,
            fear: g.fear as f64,
            disgust: g.disgust as f64,
            surprise: g.surprise as f64,
            love: g.love as f64,
            hate: g.hate as f64,
            pride: g.pride as f64,
            shame: g.shame as f64,
            guilt: g.guilt as f64,
            jealousy: g.jealousy as f64,
            envy: g.envy as f64,
            contempt: g.contempt as f64,
            awe: g.awe as f64,
            nostalgia: g.nostalgia as f64,
            hope: g.hope as f64,
            despair: g.despair as f64,
            curiosity: g.curiosity as f64,
            boredom: g.boredom as f64,
            relief: g.relief as f64,
            disappointment: g.disappointment as f64,
            gratitude: g.gratitude as f64,
            resentment: g.resentment as f64,
            admiration: g.admiration as f64,
            pity: g.pity as f64,
            schadenfreude: g.schadenfreude as f64,
            embarrassment: g.embarrassment as f64,
            triumph: g.triumph as f64,
            humiliation: g.humiliation as f64,
            contentment: g.contentment as f64,
        };

        Self {
            current: baseline.clone(),
            baseline,
            fright: 0.0,
            stirred_joy: 0.0,
            stirred_sadness: 0.0,
            stirred: BTreeMap::new(),
            mourning: 0.0,
            provocation: Provocation::default(),
        }
    }

    /// Perturb the physiologically/socially-grounded emotions from real
    /// engine state, then decay every emotion back toward its baseline.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &self,
        needs: &super::needs::NeedsSnapshot,
        social_cognition: &super::social_cognition::SocialCognitionSnapshot,
        creativity: &super::creativity::CreativitySnapshot,
        attention: &super::attention::AttentionSnapshot,
        sensory: &super::sensory::SensorySnapshot,
        immune: &super::immune::ImmuneSnapshot,
        dt_years: f64,
    ) -> Self {
        // Needs satisfaction drives joy/contentment up and sadness/despair
        // down; deprivation does the reverse. Physical pain and active
        // sickness compound deprivation — a hurting, sick body feels worse
        // regardless of whether hunger/thirst/rest are otherwise met.
        let strain = needs.strain();
        let pain = sensory.overall_pain_level.clamp(0.0, 1.0);
        let sickness = (immune.system_stress + (immune.active_pathogen_count.min(5) as f64) * 0.1)
            .clamp(0.0, 1.0);
        let satisfaction =
            ((1.0 - strain) * (1.0 - pain * 0.5) * (1.0 - sickness * 0.3)).clamp(0.0, 1.0);
        let deprivation = (strain + pain * 0.4 + sickness * 0.3).clamp(0.0, 1.0);

        let joy_target = (self.baseline.joy + satisfaction * 0.3).clamp(0.0, 1.0);
        let sadness_target =
            (self.baseline.sadness + deprivation * 0.3 + self.mourning).clamp(0.0, 1.0);
        let fear_target = (self.baseline.fear + deprivation * 0.2 + pain * 0.2).clamp(0.0, 1.0);
        let disgust_target = (self.baseline.disgust + sickness * 0.3).clamp(0.0, 1.0);
        let contentment_target = (self.baseline.contentment + satisfaction * 0.3).clamp(0.0, 1.0);

        // Having somebody they love about warms them a little, and so does
        // social trust; low trust feeds jealousy. Time spent with them is
        // what stirs love up (`feelings::HOUR_WITH_A_LOVED_ONE`).
        let love_target = (self.baseline.love
            + social_cognition.trust_assessment * 0.2
            + self.provocation.loved_one * 0.1)
            .clamp(0.0, 1.0);

        // Novelty-seeking/insight generation feeds curiosity; attention
        // fatigue and lack of flow feed boredom.
        let curiosity_target = (self.baseline.curiosity
            + creativity.effective_insight_generation * 0.2)
            .clamp(0.0, 1.0);
        let boredom_target = (self.baseline.boredom
            + (1.0 - attention.flow) * attention.attention_fatigue * 0.2)
            .clamp(0.0, 1.0);

        // Frustration-linked: unmet needs and physical suffering read as
        // anger/despair/disappointment, same deprivation signal that
        // already drives sadness/fear above.
        let anger_target = (self.baseline.anger
            + deprivation * 0.25
            + pain * 0.15
            + self.provocation.in_sight * 0.5)
            .clamp(0.0, 1.0);
        let despair_target =
            (self.baseline.despair + deprivation * 0.25 + sickness * 0.15 + self.mourning * 0.5)
                .clamp(0.0, 1.0);
        let disappointment_target = (self.baseline.disappointment
            + deprivation * 0.15
            + (1.0 - social_cognition.trust_assessment) * 0.1)
            .clamp(0.0, 1.0);

        // Social-trust-linked: distrust/low cooperation read as
        // hate/resentment/jealousy/envy/contempt/schadenfreude; trust and
        // cooperation read as the corresponding warm emotions. `hate` and
        // `resentment` are load-bearing for `dark_triad.rs`'s
        // `active_malice`/`vengeance_drive`.
        let hate_target = (self.baseline.hate
            + (1.0 - social_cognition.trust_assessment) * 0.2
            + (1.0 - social_cognition.cooperation_tendency) * 0.1
            + self.provocation.held * 0.5)
            .clamp(0.0, 1.0);
        let resentment_target = (self.baseline.resentment
            + self.provocation.held * 0.5
            + deprivation * 0.15
            + (1.0 - social_cognition.trust_assessment) * 0.15)
            .clamp(0.0, 1.0);
        let jealousy_target = (self.baseline.jealousy
            + deprivation * 0.15
            + (1.0 - social_cognition.trust_assessment) * 0.1)
            .clamp(0.0, 1.0);
        let envy_target = (self.baseline.envy + deprivation * 0.2).clamp(0.0, 1.0);
        let contempt_target = (self.baseline.contempt
            + (1.0 - social_cognition.cooperation_tendency) * 0.15
            + (1.0 - social_cognition.empathy_level) * 0.15)
            .clamp(0.0, 1.0);
        let schadenfreude_target = (self.baseline.schadenfreude
            + (1.0 - social_cognition.empathy_level) * 0.15
            + (1.0 - social_cognition.cooperation_tendency) * 0.1)
            .clamp(0.0, 1.0);
        let hope_target =
            (self.baseline.hope + satisfaction * 0.2 + social_cognition.trust_assessment * 0.1)
                .clamp(0.0, 1.0);
        let relief_target = (self.baseline.relief + satisfaction * 0.15).clamp(0.0, 1.0);
        let gratitude_target = (self.baseline.gratitude
            + social_cognition.trust_assessment * 0.15
            + social_cognition.cooperation_tendency * 0.1)
            .clamp(0.0, 1.0);
        let admiration_target = (self.baseline.admiration
            + social_cognition.empathy_level * 0.15
            + social_cognition.emotion_recognition * 0.1)
            .clamp(0.0, 1.0);
        let pity_target = (self.baseline.pity
            + social_cognition.empathy_level * 0.2 * (pain + sickness).min(1.0))
        .clamp(0.0, 1.0);

        // Social-anxiety/conflict-linked self-conscious emotions.
        let shame_target =
            (self.baseline.shame + social_cognition.social_anxiety * 0.2).clamp(0.0, 1.0);
        let guilt_target = (self.baseline.guilt
            + (1.0 - social_cognition.conflict_resolution) * 0.15)
            .clamp(0.0, 1.0);
        let embarrassment_target =
            (self.baseline.embarrassment + social_cognition.social_anxiety * 0.3).clamp(0.0, 1.0);
        let humiliation_target =
            (self.baseline.humiliation + social_cognition.social_anxiety * 0.2 + pain * 0.1)
                .clamp(0.0, 1.0);

        // Attention/creativity flow-state-linked: mastery and engaged
        // focus read as pride/triumph/awe; low cognitive load reads as
        // reflective nostalgia, high load as surprise.
        let pride_target = (self.baseline.pride
            + creativity.effective_divergent_thinking * 0.1
            + attention.focus_level * 0.1)
            .clamp(0.0, 1.0);
        let triumph_target = (self.baseline.triumph
            + attention.flow * 0.15
            + creativity.effective_insight_generation * 0.1)
            .clamp(0.0, 1.0);
        let awe_target =
            (self.baseline.awe + creativity.aesthetic_sensitivity * 0.2 + attention.flow * 0.1)
                .clamp(0.0, 1.0);
        let nostalgia_target =
            (self.baseline.nostalgia + (1.0 - attention.cognitive_load) * 0.1).clamp(0.0, 1.0);
        let surprise_target =
            (self.baseline.surprise + attention.cognitive_load * 0.15).clamp(0.0, 1.0);

        let targets = EmotionLevels {
            joy: joy_target,
            sadness: sadness_target,
            fear: fear_target,
            contentment: contentment_target,
            love: love_target,
            curiosity: curiosity_target,
            boredom: boredom_target,
            anger: anger_target,
            disgust: disgust_target,
            surprise: surprise_target,
            hate: hate_target,
            pride: pride_target,
            shame: shame_target,
            guilt: guilt_target,
            jealousy: jealousy_target,
            envy: envy_target,
            contempt: contempt_target,
            awe: awe_target,
            nostalgia: nostalgia_target,
            hope: hope_target,
            despair: despair_target,
            relief: relief_target,
            disappointment: disappointment_target,
            gratitude: gratitude_target,
            resentment: resentment_target,
            admiration: admiration_target,
            pity: pity_target,
            schadenfreude: schadenfreude_target,
            embarrassment: embarrassment_target,
            triumph: triumph_target,
            humiliation: humiliation_target,
        };

        // What they feel follows its cause as fast as feelings come and go.
        let hours = hours(dt_years);
        let mut next = self.clone();
        for feeling in Feeling::ALL {
            let moved = 1.0 - left_after(hours, feeling.lasts_h());
            let settled = lerp(self.settled(feeling), targets.get(feeling), moved);
            next.set_stirred(feeling, settled, self.stirred(feeling));
        }
        next
    }

    /// Be as frightened as death is near (`dying::nearness`), at once; once
    /// the danger has passed the fright wears off over about a day.
    pub fn fear_for_their_life(&mut self, nearness: f64, dt_years: f64) {
        let calm = (self.current.fear - self.fright).max(0.0);
        let days = dt_years.max(0.0) * 365.25;
        self.fright = nearness
            .max(self.fright * (-days).exp())
            .clamp(0.0, (1.0 - calm).max(0.0));
        self.current.fear = calm + self.fright;
    }

    fn defaults() -> Self {
        Self {
            baseline: EmotionLevels::zero(),
            fright: 0.0,
            stirred_joy: 0.0,
            stirred_sadness: 0.0,
            stirred: BTreeMap::new(),
            mourning: 0.0,
            provocation: Provocation::default(),
            current: EmotionLevels::zero(),
        }
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    (a + (b - a) * t.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::humans::attention::AttentionSnapshot;
    use crate::humans::creativity::CreativitySnapshot;
    use crate::humans::immune::ImmuneSnapshot;
    use crate::humans::needs::NeedsSnapshot;
    use crate::humans::sensory::SensorySnapshot;
    use crate::humans::social_cognition::SocialCognitionSnapshot;
    use mk_core::human::{HumanId, HumanSchema};

    fn profile() -> HumanProfile {
        let schema = HumanSchema::canonical_minimal("emotion_test");
        HumanProfile::from_canonical_schema(HumanId::new(1), schema)
    }

    #[test]
    fn from_profile_starts_at_baseline() {
        let snapshot = EmotionSnapshot::from_profile(&profile());
        assert_eq!(snapshot.current.joy, snapshot.baseline.joy);
    }

    #[test]
    fn need_deprivation_raises_sadness_and_lowers_joy() {
        let snapshot = EmotionSnapshot::from_profile(&profile());
        let social = SocialCognitionSnapshot::from_profile(&profile());
        let creativity = CreativitySnapshot::from_profile(&profile());
        let attention = AttentionSnapshot::from_profile(&profile());
        let sensory = SensorySnapshot::from_profile(&profile());
        let immune = ImmuneSnapshot::from_profile(&profile());

        let mut deprived_needs = NeedsSnapshot::from_profile(&profile());
        deprived_needs.fatigue = 1.0;
        let satisfied_needs = NeedsSnapshot::from_profile(&profile());

        let mut deprived = snapshot.clone();
        let mut satisfied = snapshot.clone();
        for _ in 0..10 {
            deprived = deprived.step(
                &deprived_needs,
                &social,
                &creativity,
                &attention,
                &sensory,
                &immune,
                1.0,
            );
            satisfied = satisfied.step(
                &satisfied_needs,
                &social,
                &creativity,
                &attention,
                &sensory,
                &immune,
                1.0,
            );
        }

        assert!(deprived.current.sadness >= satisfied.current.sadness);
        assert!(deprived.current.joy <= satisfied.current.joy);
    }

    #[test]
    fn pain_and_sickness_raise_fear_and_disgust() {
        let snapshot = EmotionSnapshot::from_profile(&profile());
        let social = SocialCognitionSnapshot::from_profile(&profile());
        let creativity = CreativitySnapshot::from_profile(&profile());
        let attention = AttentionSnapshot::from_profile(&profile());
        let needs = NeedsSnapshot::from_profile(&profile());

        let mut hurting_sensory = SensorySnapshot::from_profile(&profile());
        hurting_sensory.overall_pain_level = 1.0;
        let healthy_sensory = SensorySnapshot::from_profile(&profile());

        let mut sick_immune = ImmuneSnapshot::from_profile(&profile());
        sick_immune.system_stress = 1.0;
        sick_immune.active_pathogen_count = 5;
        let healthy_immune = ImmuneSnapshot::from_profile(&profile());

        let mut suffering = snapshot.clone();
        let mut healthy = snapshot.clone();
        for _ in 0..10 {
            suffering = suffering.step(
                &needs,
                &social,
                &creativity,
                &attention,
                &hurting_sensory,
                &sick_immune,
                1.0,
            );
            healthy = healthy.step(
                &needs,
                &social,
                &creativity,
                &attention,
                &healthy_sensory,
                &healthy_immune,
                1.0,
            );
        }

        assert!(suffering.current.fear >= healthy.current.fear);
        assert!(suffering.current.disgust >= healthy.current.disgust);
    }

    #[test]
    fn driven_emotions_settle_at_their_real_target_under_neutral_inputs() {
        let mut snapshot = EmotionSnapshot::from_profile(&profile());
        snapshot.current.anger = 1.0;
        let needs = NeedsSnapshot::from_profile(&profile());
        let social = SocialCognitionSnapshot::from_profile(&profile());
        let creativity = CreativitySnapshot::from_profile(&profile());
        let attention = AttentionSnapshot::from_profile(&profile());
        let sensory = SensorySnapshot::from_profile(&profile());
        let immune = ImmuneSnapshot::from_profile(&profile());

        let mut stepped = snapshot.clone();
        for _ in 0..20 {
            stepped = stepped.step(
                &needs,
                &social,
                &creativity,
                &attention,
                &sensory,
                &immune,
                1.0,
            );
        }

        // `anger` is now driven by deprivation/pain (see `step()`), not a
        // pure baseline decay — under default (near-neutral) profile inputs
        // its target sits close to baseline, so 20 ticks should still
        // settle it near baseline within a small tolerance.
        assert!((stepped.current.anger - stepped.baseline.anger).abs() < 0.05);
    }

    #[test]
    fn hostile_social_inputs_raise_hate_and_resentment_above_baseline() {
        let snapshot = EmotionSnapshot::from_profile(&profile());
        let needs = NeedsSnapshot::from_profile(&profile());
        let mut social = SocialCognitionSnapshot::from_profile(&profile());
        social.trust_assessment = 0.0;
        social.cooperation_tendency = 0.0;
        let creativity = CreativitySnapshot::from_profile(&profile());
        let attention = AttentionSnapshot::from_profile(&profile());
        let sensory = SensorySnapshot::from_profile(&profile());
        let immune = ImmuneSnapshot::from_profile(&profile());

        let mut stepped = snapshot.clone();
        for _ in 0..20 {
            stepped = stepped.step(
                &needs,
                &social,
                &creativity,
                &attention,
                &sensory,
                &immune,
                1.0,
            );
        }

        // `dark_triad.rs`'s active_malice/vengeance_drive read hate and
        // resentment as live signals; zero trust/cooperation must move them
        // off baseline for that gating to ever fire.
        assert!(stepped.current.hate > stepped.baseline.hate + 0.05);
        assert!(stepped.current.resentment > stepped.baseline.resentment + 0.05);
    }

    #[test]
    fn feelings_come_at_once_and_last_as_long_as_the_source_says() {
        const HOUR: f64 = 1.0 / (365.25 * 24.0);
        let mut emotion = EmotionSnapshot::from_profile(&profile());
        let (joy, sadness) = (emotion.current.joy, emotion.current.sadness);
        assert_eq!(emotion.mood_points(), 0.0);
        emotion.feel(Feeling::Sadness, 0.4);
        assert!((emotion.current.sadness - (sadness + 0.4)).abs() < 1e-9);
        assert!(emotion.mood_points() < -19.0);
        emotion.feel(Feeling::Joy, 0.4);
        assert_eq!(emotion.mood_points(), 0.0);
        for _ in 0..JOY_LASTS_H as usize {
            emotion.let_feelings_fade(HOUR);
        }
        assert!((emotion.stirred_joy - 0.4 * GONE).abs() < 1e-6);
        assert!((emotion.current.joy - joy - 0.4 * GONE).abs() < 1e-6);
        // Sadness outlasts joy.
        assert!(emotion.stirred_sadness > 0.15);
        assert!(emotion.mood_points() < 0.0);
        emotion.let_feelings_fade((SADNESS_LASTS_H - JOY_LASTS_H) * HOUR);
        assert!((emotion.stirred_sadness - 0.4 * GONE).abs() < 1e-6);
        // However much happens, nothing goes past the top of the scale.
        for _ in 0..50 {
            emotion.feel(Feeling::Sadness, 0.9);
        }
        assert!(emotion.current.sadness <= 1.0);
    }

    #[test]
    fn fear_of_dying_comes_at_once_and_wears_off_in_days() {
        const MINUTE: f64 = 1.0 / (365.25 * 1_440.0);
        let mut emotion = EmotionSnapshot::from_profile(&profile());
        let calm = emotion.current.fear;
        emotion.fear_for_their_life(0.0, MINUTE);
        assert_eq!(emotion.current.fear, calm);
        emotion.fear_for_their_life(0.6, MINUTE);
        assert!((emotion.current.fear - (calm + 0.6)).abs() < 1e-9);
        emotion.fear_for_their_life(0.0, MINUTE);
        assert!(emotion.current.fear > calm + 0.59, "still shaken");
        emotion.fear_for_their_life(0.0, 7.0 / 365.25);
        assert!((emotion.current.fear - calm).abs() < 0.01, "over it");
    }
}
