//! Comprehensive Emotion Snapshot - the canon's named emotion taxonomy
//! (`ComprehensiveEmotionTaxonomySchema` in
//! `docs/canon/HumanReplicationSchema.js`): 85 entries in 21 categories, from
//! basic emotions to the shadow, existential and bonding ones.
//!
//! This is a second, richer layer beside [`super::emotion`]'s 31 everyday
//! emotions, not a replacement: with those and the 15 dark facets of
//! [`super::dark_triad`] it makes the 131 the canon gives a person.
//!
//! Everyone has all 85 (D78). Each follows something real in the person
//! ([`Within`]): the everyday feelings it is made of, their body, hormones,
//! traits, bonds and grudges. [`TAXONOMY`] says what, entry by entry. Which
//! causes go into which emotion is a choice; how fast each comes and goes is
//! that of the everyday feeling it is most like, and how pleasant, stirring
//! and commanding each is are people's own ratings of its word (Warriner,
//! Kuperman & Brysbaert 2013, *Behav. Res. Methods* 45:1191,
//! `emotion_word_ratings` in the humans pack).

use mk_core::human::HumanProfile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::attention::AttentionSnapshot;
use super::consciousness::ConsciousnessSnapshot;
use super::creativity::CreativitySnapshot;
use super::dark_triad::DarkTriadSnapshot;
use super::emotion::{hours, left_after, EmotionLevels, Feeling};
use super::needs::NeedsSnapshot;
use super::neurochemistry::{HormoneLevels, NeurotransmitterLevels};
use super::reproduction::ReproductiveSystemSnapshot;
use super::social_cognition::SocialCognitionSnapshot;

/// What goes on in somebody that their emotions come from.
pub struct Within<'a> {
    /// Their everyday emotions.
    pub e: &'a EmotionLevels,
    pub needs: &'a NeedsSnapshot,
    pub dark: &'a DarkTriadSnapshot,
    pub social: &'a SocialCognitionSnapshot,
    pub attention: &'a AttentionSnapshot,
    pub creativity: &'a CreativitySnapshot,
    pub minds: &'a ConsciousnessSnapshot,
    pub sex: &'a ReproductiveSystemSnapshot,
    pub transmitters: &'a NeurotransmitterLevels,
    pub hormones: &'a HormoneLevels,
    pub pain: f64,
    /// Whether they are 18 or more.
    pub grown: bool,
    /// How near death they can feel themselves to be (0-1).
    pub dying: f64,
    pub mourning: f64,
    pub social_trust: f64,
    pub assertiveness: f64,
    /// How satisfied they are with the company they have had.
    pub company: f64,
    /// How close the closest person in their life is (0-1).
    pub bond: f64,
    /// The worst they hold against anyone, and against anyone who was a
    /// friend.
    pub grudge: f64,
    pub betrayal: f64,
}

/// Something in the blood or brain that drives an emotion, as the canon's
/// `hormonal_profile` names them (endorphin, which it also names, is not
/// modelled).
#[derive(Clone, Copy)]
enum Substance {
    Dopamine,
    Serotonin,
    Oxytocin,
    Cortisol,
    Adrenaline,
    Testosterone,
}
use Substance::*;

impl Within<'_> {
    fn mean_level(&self, substances: &[Substance]) -> f64 {
        let sum: f64 = substances
            .iter()
            .map(|substance| match substance {
                Dopamine => self.transmitters.dopamine,
                Serotonin => self.transmitters.serotonin,
                Oxytocin => self.hormones.oxytocin,
                Cortisol => self.hormones.cortisol,
                Adrenaline => self.hormones.adrenaline,
                Testosterone => self.hormones.testosterone,
            })
            .sum();
        sum / substances.len() as f64
    }

    /// `level` for the grown, and nothing for children.
    fn if_grown(&self, level: f64) -> f64 {
        if self.grown {
            level
        } else {
            0.0
        }
    }

    /// `level`, stronger the more of `substances` there is: half again at the
    /// most, and half at the least.
    fn fuelled(&self, level: f64, substances: &[Substance]) -> f64 {
        level * (0.5 + self.mean_level(substances))
    }

    /// `level`, stronger the less of `substances` there is.
    fn short_of(&self, level: f64, substances: &[Substance]) -> f64 {
        level * (1.5 - self.mean_level(substances))
    }
}

/// How far `level` is past `threshold`, as a share of the way to 1.
fn over(level: f64, threshold: f64) -> f64 {
    ((level - threshold) / (1.0 - threshold)).max(0.0)
}

/// One entry of the canon's taxonomy.
pub struct NamedEmotion {
    pub category: &'static str,
    pub name: &'static str,
    /// The everyday feeling it comes and goes as fast as; one without follows
    /// the body at once.
    pub like: Option<Feeling>,
    /// How pleasant, stirring and commanding its word is, from 1 to 9.
    pub rated: [f64; 3],
    from: fn(&Within) -> f64,
}

impl NamedEmotion {
    /// How pleasant it is, from -1 to 1.
    pub fn valence(&self) -> f64 {
        (self.rated[0] - 5.0) / 4.0
    }

    /// Its name as words: `call_of_the_void` as "Call of the void".
    pub fn title(&self) -> String {
        let words = self.name.replace('_', " ");
        words[..1].to_uppercase() + &words[1..]
    }
}

type Row = (
    &'static str,
    &'static str,
    Option<Feeling>,
    [f64; 3],
    fn(&Within) -> f64,
);

const fn named(row: Row) -> NamedEmotion {
    NamedEmotion {
        category: row.0,
        name: row.1,
        like: row.2,
        rated: row.3,
        from: row.4,
    }
}

/// Every named emotion there is.
pub static TAXONOMY: [NamedEmotion; 85] = [
    named((
        "basic_emotions",
        "joy",
        Some(Feeling::Joy),
        [8.21, 5.55, 7.0],
        |w| w.e.joy,
    )),
    named((
        "basic_emotions",
        "sadness",
        Some(Feeling::Sadness),
        [2.4, 2.81, 3.84],
        |w| w.e.sadness,
    )),
    named((
        "basic_emotions",
        "anger",
        Some(Feeling::Anger),
        [2.5, 5.93, 5.14],
        |w| w.e.anger,
    )),
    named((
        "basic_emotions",
        "fear",
        Some(Feeling::Fear),
        [2.93, 6.14, 3.32],
        |w| w.e.fear,
    )),
    named((
        "basic_emotions",
        "disgust",
        Some(Feeling::Disgust),
        [3.32, 5.0, 4.84],
        |w| w.e.disgust,
    )),
    named((
        "basic_emotions",
        "surprise",
        Some(Feeling::Surprise),
        [7.44, 6.57, 5.17],
        |w| w.e.surprise,
    )),
    named((
        "light_emotions",
        "joy_primary",
        Some(Feeling::Joy),
        [8.21, 5.55, 7.0],
        |w| w.fuelled(w.e.joy, &[Dopamine, Serotonin]),
    )),
    named((
        "light_emotions",
        "connection_love",
        Some(Feeling::Love),
        [6.0, 4.45, 7.21],
        |w| {
            w.fuelled(
                w.e.love.max(w.bond * w.company),
                &[Oxytocin, Dopamine, Serotonin],
            )
        },
    )),
    named((
        "light_emotions",
        "contentment_peace",
        Some(Feeling::Contentment),
        [7.75, 4.65, 7.17],
        |w| w.fuelled(w.e.contentment * (1.0 - w.e.fear), &[Serotonin]),
    )),
    named((
        "light_emotions",
        "amusement_play",
        Some(Feeling::Joy),
        [7.0, 4.82, 6.59],
        |w| w.fuelled((w.e.joy + w.company) / 2.0, &[Dopamine]),
    )),
    named((
        "shadow_aggression",
        "malice_intent",
        Some(Feeling::Anger),
        [2.81, 4.81, 4.56],
        |w| w.fuelled(w.dark.active_malice, &[Dopamine, Testosterone, Cortisol]),
    )),
    named((
        "shadow_aggression",
        "vengeance_revenge",
        Some(Feeling::Resentment),
        [2.75, 6.14, 5.72],
        |w| {
            w.fuelled(
                w.dark.vengeance_drive,
                &[Adrenaline, Testosterone, Dopamine],
            )
        },
    )),
    named((
        "shadow_aggression",
        "sadism_pleasure",
        Some(Feeling::Schadenfreude),
        [2.62, 5.25, 3.43],
        |w| {
            w.fuelled(
                w.e.schadenfreude * w.dark.psychopathy_callousness,
                &[Dopamine, Testosterone],
            )
        },
    )),
    named((
        "shadow_aggression",
        "hatred_permanent",
        Some(Feeling::Hate),
        [2.38, 5.22, 4.0],
        |w| w.fuelled(w.grudge, &[Cortisol, Adrenaline, Testosterone]),
    )),
    named((
        "shadow_resource_guarding",
        "envy_desire",
        Some(Feeling::Envy),
        [3.05, 4.35, 3.16],
        |w| w.fuelled(w.e.envy, &[Cortisol, Dopamine]),
    )),
    named((
        "shadow_resource_guarding",
        "jealousy_fear",
        Some(Feeling::Jealousy),
        [2.58, 5.45, 3.89],
        |w| {
            w.fuelled(
                (w.e.jealousy + w.e.fear) / 2.0,
                &[Cortisol, Oxytocin, Adrenaline],
            )
        },
    )),
    named((
        "shadow_resource_guarding",
        "greed_infinite",
        Some(Feeling::Envy),
        [2.48, 4.45, 4.0],
        |w| {
            w.fuelled(
                w.dark.narcissism_entitlement * w.dark.machiavellianism_opportunism,
                &[Dopamine, Serotonin],
            )
        },
    )),
    named((
        "shadow_resource_guarding",
        "possessiveness_control",
        Some(Feeling::Jealousy),
        [3.26, 4.86, 5.26],
        |w| {
            w.fuelled(
                w.bond * (w.e.jealousy + w.minds.fear_of_loss) / 2.0,
                &[Testosterone, Oxytocin],
            )
        },
    )),
    named((
        "shadow_system_collapse",
        "nihilism_void",
        Some(Feeling::Despair),
        [4.65, 3.95, 4.19],
        |w| w.short_of(w.e.despair * (1.0 - w.e.hope), &[Serotonin, Dopamine]),
    )),
    named((
        "shadow_system_collapse",
        "despair_hopeless",
        Some(Feeling::Despair),
        [2.2, 4.52, 2.84],
        |w| w.short_of(w.e.despair, &[Serotonin]),
    )),
    named((
        "shadow_system_collapse",
        "apathy_flat",
        Some(Feeling::Boredom),
        [3.68, 3.8, 5.15],
        |w| {
            w.short_of(
                (w.e.boredom + w.needs.fatigue) / 2.0,
                &[Dopamine, Serotonin],
            )
        },
    )),
    named((
        "shadow_system_collapse",
        "self_loathing",
        Some(Feeling::Shame),
        [2.42, 4.5, 3.95],
        |w| {
            w.short_of(
                w.e.shame.max(w.e.guilt) * (1.0 - w.minds.self_compassion),
                &[Serotonin],
            )
        },
    )),
    named((
        "complex_emotions",
        "love",
        Some(Feeling::Love),
        [8.0, 5.36, 5.92],
        |w| w.e.love,
    )),
    named((
        "complex_emotions",
        "fear_complex",
        Some(Feeling::Fear),
        [2.93, 6.14, 3.32],
        |w| (w.e.fear + w.social.social_anxiety) / 2.0,
    )),
    named((
        "complex_emotions",
        "anger_complex",
        Some(Feeling::Anger),
        [2.5, 5.93, 5.14],
        |w| (w.e.anger + w.e.resentment) / 2.0,
    )),
    named((
        "complex_emotions",
        "disgust_complex",
        Some(Feeling::Disgust),
        [3.32, 5.0, 4.84],
        |w| (w.e.disgust + w.e.contempt) / 2.0,
    )),
    named((
        "complex_emotions",
        "surprise_complex",
        Some(Feeling::Surprise),
        [7.44, 6.57, 5.17],
        |w| (w.e.surprise + w.e.curiosity) / 2.0,
    )),
    named((
        "complex_emotions",
        "sadness_complex",
        Some(Feeling::Sadness),
        [2.4, 2.81, 3.84],
        |w| (w.e.sadness + w.e.nostalgia) / 2.0,
    )),
    named((
        "social_emotions",
        "shame",
        Some(Feeling::Shame),
        [2.62, 5.4, 5.21],
        |w| w.e.shame,
    )),
    named((
        "social_emotions",
        "guilt",
        Some(Feeling::Guilt),
        [2.29, 4.48, 4.35],
        |w| w.e.guilt,
    )),
    named((
        "social_emotions",
        "pride",
        Some(Feeling::Pride),
        [6.5, 5.54, 5.83],
        |w| w.e.pride,
    )),
    named((
        "social_emotions",
        "embarrassment",
        Some(Feeling::Embarrassment),
        [2.72, 5.45, 2.92],
        |w| w.e.embarrassment,
    )),
    named((
        "cognitive_emotions",
        "curiosity",
        Some(Feeling::Curiosity),
        [6.37, 5.9, 6.21],
        |w| w.e.curiosity,
    )),
    named((
        "cognitive_emotions",
        "confusion",
        Some(Feeling::Surprise),
        [3.32, 4.64, 3.08],
        |w| w.attention.cognitive_load * (1.0 - w.attention.focus_level),
    )),
    named((
        "cognitive_emotions",
        "anticipation",
        Some(Feeling::Hope),
        [5.26, 5.39, 5.53],
        |w| (w.e.hope + w.e.curiosity) / 2.0,
    )),
    named((
        "cognitive_emotions",
        "awe",
        Some(Feeling::Awe),
        [6.85, 3.83, 5.85],
        |w| w.e.awe,
    )),
    named((
        "self_conscious_emotions",
        "humility",
        Some(Feeling::Gratitude),
        [5.65, 3.95, 5.6],
        |w| (1.0 - w.dark.narcissism_self_importance) * (w.e.gratitude + w.e.admiration) / 2.0,
    )),
    named((
        "self_conscious_emotions",
        "arrogance",
        Some(Feeling::Pride),
        [2.55, 4.65, 5.0],
        |w| w.dark.narcissism_self_importance * (w.e.pride + w.e.contempt) / 2.0,
    )),
    named((
        "self_conscious_emotions",
        "confidence",
        Some(Feeling::Pride),
        [6.71, 4.04, 6.5],
        |w| w.minds.self_value * (1.0 - w.e.fear) * w.minds.worth_stability,
    )),
    named((
        "self_conscious_emotions",
        "insecurity",
        Some(Feeling::Embarrassment),
        [2.24, 4.81, 3.56],
        |w| {
            w.dark.narcissism_validation_seeking
                * w.social.social_anxiety.max(w.e.humiliation).max(w.e.shame)
        },
    )),
    named((
        "moral_emotions",
        "compassion",
        Some(Feeling::Pity),
        [7.9, 4.5, 6.36],
        |w| w.e.pity.max(w.social.empathy_level * w.bond * w.e.sadness),
    )),
    named((
        "moral_emotions",
        "contempt",
        Some(Feeling::Contempt),
        [3.22, 4.61, 4.45],
        |w| w.e.contempt,
    )),
    named((
        "moral_emotions",
        "gratitude",
        Some(Feeling::Gratitude),
        [6.67, 5.09, 6.71],
        |w| w.e.gratitude,
    )),
    named((
        "moral_emotions",
        "resentment",
        Some(Feeling::Resentment),
        [3.0, 5.19, 4.05],
        |w| w.e.resentment,
    )),
    named((
        "aesthetic_emotions",
        "beauty",
        Some(Feeling::Awe),
        [7.58, 4.89, 5.6],
        |w| w.creativity.aesthetic_sensitivity * (w.e.awe + w.e.joy) / 2.0,
    )),
    named((
        "aesthetic_emotions",
        "sublime",
        Some(Feeling::Awe),
        [5.95, 3.82, 5.21],
        |w| w.e.awe * (1.0 + w.e.fear) / 2.0,
    )),
    named((
        "aesthetic_emotions",
        "kitsch",
        Some(Feeling::Nostalgia),
        [3.68, 4.05, 4.58],
        |w| (w.e.nostalgia * w.e.joy).sqrt() * (1.0 - w.creativity.originality),
    )),
    named((
        "existential_emotions",
        "angst",
        Some(Feeling::Fear),
        [3.5, 5.76, 3.62],
        |w| w.minds.meaning_making * (w.e.fear + w.e.despair) / 2.0,
    )),
    named((
        "existential_emotions",
        "dread",
        Some(Feeling::Fear),
        [3.0, 4.5, 3.62],
        |w| w.dying.max(w.e.fear * (1.0 - w.e.hope)),
    )),
    named((
        "existential_emotions",
        "hope_existential",
        Some(Feeling::Hope),
        [7.48, 5.29, 6.78],
        |w| w.e.hope * w.minds.meaning_making,
    )),
    named((
        "existential_emotions",
        "despair_existential",
        Some(Feeling::Despair),
        [3.61, 4.64, 4.05],
        |w| w.e.despair.max(w.mourning) * w.minds.meaning_making,
    )),
    named((
        "power_dynamics",
        "dominance",
        Some(Feeling::Triumph),
        [5.19, 5.5, 4.59],
        |w| w.assertiveness * (w.e.pride + w.e.triumph + w.hormones.testosterone) / 3.0,
    )),
    named((
        "power_dynamics",
        "submission",
        Some(Feeling::Humiliation),
        [4.6, 4.29, 4.97],
        |w| (1.0 - w.assertiveness) * (w.e.fear + w.e.humiliation) / 2.0,
    )),
    named((
        "power_dynamics",
        "rebellion",
        Some(Feeling::Anger),
        [4.79, 5.09, 4.83],
        |w| w.assertiveness * (w.e.anger + w.e.resentment) / 2.0,
    )),
    named((
        "power_dynamics",
        "conformity",
        Some(Feeling::Embarrassment),
        [4.78, 3.9, 3.67],
        |w| w.social.cooperation_tendency * (1.0 - w.assertiveness),
    )),
    named(
        ("sexual_pleasure", "libido", None, [6.86, 5.68, 4.95], |w| {
            w.if_grown(w.sex.libido * (1.0 - w.sex.satisfaction))
        }),
    ),
    named(("sexual_pleasure", "lust", None, [6.26, 6.44, 4.64], |w| {
        w.if_grown(w.sex.arousal * (1.0 - w.sex.satisfaction))
    })),
    named((
        "sexual_pleasure",
        "passion",
        Some(Feeling::Love),
        [7.53, 6.08, 6.23],
        |w| w.if_grown(w.sex.arousal * w.e.love.max(w.bond)),
    )),
    named((
        "sexual_pleasure",
        "intimacy",
        Some(Feeling::Love),
        [7.0, 6.0, 6.59],
        |w| w.if_grown(w.sex.satisfaction * w.sex.bonding_average),
    )),
    named((
        "system_glitches",
        "call_of_the_void",
        Some(Feeling::Fear),
        [4.48, 3.71, 3.79],
        |w| w.dark.psychopathy_impulsivity * w.e.fear * w.e.curiosity,
    )),
    named(
        ("system_glitches", "deja_vu", None, [6.19, 2.5, 7.21], |w| {
            over(w.needs.fatigue, 0.7) * w.e.nostalgia
        }),
    ),
    named((
        "system_glitches",
        "jamais_vu",
        None,
        [4.14, 5.18, 4.0],
        |w| over(w.needs.fatigue, 0.7) * w.attention.cognitive_load,
    )),
    named((
        "dark_triad_manifestations",
        "grandiosity",
        Some(Feeling::Pride),
        [5.24, 4.84, 5.1],
        |w| w.dark.narcissism_grandiosity * (1.0 + w.e.pride) / 2.0,
    )),
    named((
        "dark_triad_manifestations",
        "manipulation",
        Some(Feeling::Contempt),
        [2.84, 4.86, 5.39],
        |w| w.dark.machiavellianism_manipulation_skill * (1.0 + w.company) / 2.0,
    )),
    named((
        "dark_triad_manifestations",
        "empathy_deficit",
        Some(Feeling::Contempt),
        [2.9, 3.85, 4.26],
        |w| {
            w.dark
                .narcissism_empathy_deficit
                .max(1.0 - w.social.empathy_level)
                * (1.0 - w.e.pity)
        },
    )),
    named((
        "physiological_emotions",
        "hunger",
        None,
        [3.2, 4.8, 3.18],
        |w| w.needs.hunger,
    )),
    named((
        "physiological_emotions",
        "thirst",
        None,
        [4.14, 4.12, 6.0],
        |w| w.needs.thirst,
    )),
    named((
        "physiological_emotions",
        "fatigue",
        None,
        [3.64, 3.26, 4.05],
        |w| w.needs.fatigue,
    )),
    named((
        "physiological_emotions",
        "pain",
        None,
        [2.0, 6.27, 3.47],
        |w| w.pain,
    )),
    named((
        "social_bonding",
        "trust",
        Some(Feeling::Gratitude),
        [7.24, 4.3, 6.95],
        |w| w.social_trust * (1.0 - w.grudge),
    )),
    named((
        "social_bonding",
        "betrayal",
        Some(Feeling::Resentment),
        [2.24, 5.71, 3.12],
        |w| w.betrayal,
    )),
    named((
        "social_bonding",
        "loyalty",
        Some(Feeling::Love),
        [7.18, 4.52, 7.0],
        |w| w.bond * (1.0 - w.betrayal),
    )),
    named((
        "social_bonding",
        "solitude",
        None,
        [4.76, 3.18, 6.53],
        |w| 1.0 - w.company,
    )),
    named((
        "achievement_emotions",
        "triumph",
        Some(Feeling::Triumph),
        [7.34, 5.6, 7.5],
        |w| w.e.triumph,
    )),
    named((
        "achievement_emotions",
        "defeat",
        Some(Feeling::Disappointment),
        [3.74, 4.14, 3.87],
        |w| (w.e.disappointment + w.e.humiliation) / 2.0,
    )),
    named((
        "achievement_emotions",
        "frustration",
        Some(Feeling::Anger),
        [2.45, 5.94, 3.27],
        |w| (w.e.anger + w.e.disappointment + w.sex.frustration) / 3.0,
    )),
    named((
        "achievement_emotions",
        "satisfaction",
        Some(Feeling::Contentment),
        [7.18, 3.18, 6.44],
        |w| w.e.contentment.max(w.e.relief),
    )),
    named((
        "cognitive_state_emotions",
        "clarity",
        None,
        [7.26, 3.64, 6.59],
        |w| w.attention.focus_level * (1.0 - w.needs.fatigue),
    )),
    named((
        "cognitive_state_emotions",
        "bewilderment",
        Some(Feeling::Surprise),
        [4.32, 4.57, 4.42],
        |w| w.attention.cognitive_load * w.needs.fatigue.max(w.e.surprise),
    )),
    named((
        "cognitive_state_emotions",
        "insight",
        Some(Feeling::Curiosity),
        [6.76, 3.96, 6.3],
        |w| w.creativity.effective_insight_generation,
    )),
    named((
        "cognitive_state_emotions",
        "delusion",
        Some(Feeling::Pride),
        [3.3, 4.6, 3.91],
        |w| w.dark.narcissism_grandiosity * (1.0 - w.minds.self_monitoring),
    )),
    named((
        "temporal_emotions",
        "nostalgia",
        Some(Feeling::Nostalgia),
        [6.65, 4.38, 5.36],
        |w| w.e.nostalgia,
    )),
    named((
        "temporal_emotions",
        "regret",
        Some(Feeling::Guilt),
        [3.41, 4.9, 5.63],
        |w| (w.e.guilt + w.e.disappointment) / 2.0,
    )),
    named((
        "temporal_emotions",
        "optimism",
        Some(Feeling::Hope),
        [7.21, 4.95, 6.9],
        |w| w.e.hope * (1.0 - w.e.despair),
    )),
    named((
        "temporal_emotions",
        "pessimism",
        Some(Feeling::Despair),
        [3.9, 4.48, 4.0],
        |w| (w.e.despair + w.e.disappointment) / 2.0 * (1.0 - w.e.hope),
    )),
];

/// How strongly somebody feels each entry of [`TAXONOMY`] (0-1), by name.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComprehensiveEmotionSnapshot {
    /// Empty in states saved before anybody was given them; the first step
    /// fills it in.
    #[serde(default)]
    pub felt: BTreeMap<String, f64>,
}

impl ComprehensiveEmotionSnapshot {
    /// All 85, at the intensity the profile gives them, if it gives any.
    pub fn from_profile(profile: &HumanProfile) -> Self {
        let mut felt: BTreeMap<String, f64> = TAXONOMY
            .iter()
            .map(|emotion| (emotion.name.to_string(), 0.0))
            .collect();
        if let Some(schema) = profile.canonical_schema() {
            let t = &schema.comprehensive_emotion_taxonomy;
            let basic = t.basic_emotions.iter().map(|(n, v)| (n, v.intensity));
            let hormonal = [
                &t.light_emotions,
                &t.shadow_aggression,
                &t.shadow_resource_guarding,
                &t.shadow_system_collapse,
            ];
            let hormonal = hormonal
                .into_iter()
                .flat_map(|entries| entries.iter().map(|(n, v)| (n, v.intensity)));
            let social = [
                &t.complex_emotions,
                &t.social_emotions,
                &t.cognitive_emotions,
                &t.self_conscious_emotions,
                &t.moral_emotions,
                &t.aesthetic_emotions,
                &t.existential_emotions,
                &t.power_dynamics,
                &t.sexual_pleasure,
                &t.system_glitches,
                &t.dark_triad_manifestations,
                &t.physiological_emotions,
                &t.social_bonding,
                &t.achievement_emotions,
                &t.cognitive_state_emotions,
                &t.temporal_emotions,
            ];
            let social = social
                .into_iter()
                .flat_map(|entries| entries.iter().map(|(n, v)| (n, v.base.intensity)));
            for (name, intensity) in basic.chain(hormonal).chain(social) {
                if let Some(level) = felt.get_mut(name) {
                    *level = f64::from(intensity).clamp(0.0, 1.0);
                }
            }
        }
        Self { felt }
    }

    /// How strongly they feel `name`, one of [`TAXONOMY`].
    pub fn level(&self, name: &str) -> f64 {
        self.felt.get(name).copied().unwrap_or(0.0)
    }

    /// Each emotion follows what it comes from.
    pub fn step(&mut self, within: &Within, dt_years: f64) {
        let hours = hours(dt_years);
        for emotion in &TAXONOMY {
            let target = (emotion.from)(within).clamp(0.0, 1.0);
            match self.felt.get_mut(emotion.name) {
                Some(level) => {
                    let left = emotion
                        .like
                        .map_or(0.0, |feeling| left_after(hours, feeling.lasts_h()));
                    *level = target + (*level - target) * left;
                }
                None => {
                    self.felt.insert(emotion.name.to_string(), target);
                }
            }
        }
    }

    /// The `n` they feel most strongly, strongest first.
    pub fn strongest(&self, n: usize) -> Vec<(&'static NamedEmotion, f64)> {
        let mut all: Vec<_> = TAXONOMY
            .iter()
            .map(|emotion| (emotion, self.level(emotion.name)))
            .collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        all.truncate(n);
        all
    }

    /// How pleasant it all is taken together, from -1 to 1: each emotion's
    /// pleasantness, weighed by how strongly they feel it.
    pub fn pleasantness(&self) -> f64 {
        let (felt, weight) = TAXONOMY.iter().fold((0.0, 0.0), |(felt, weight), emotion| {
            let level = self.level(emotion.name);
            (felt + emotion.valence() * level, weight + level)
        });
        if weight > 0.0 {
            felt / weight
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::humans::{feelings, HumanBeing};
    use mk_core::human::BiologicalSex;

    const HOUR: f64 = 1.0 / (365.25 * 24.0);

    fn someone() -> HumanBeing {
        HumanBeing::new("someone".to_string(), BiologicalSex::Female)
    }

    /// `hours` of `human`'s emotions following what goes on in them.
    fn pass(human: &mut HumanBeing, hours: usize) {
        for _ in 0..hours {
            human.feel_deeply(HOUR);
        }
    }

    #[test]
    fn with_the_everyday_and_the_dark_ones_there_are_131() {
        let human = someone();
        let names: std::collections::BTreeSet<_> = TAXONOMY.iter().map(|e| e.name).collect();
        assert_eq!(names.len(), 85, "each named once");
        let categories: std::collections::BTreeSet<_> =
            TAXONOMY.iter().map(|e| e.category).collect();
        assert_eq!(categories.len(), 21);
        assert_eq!(human.comprehensive_emotion.felt.len(), 85);
        assert_eq!(
            Feeling::ALL.len() + TAXONOMY.len() + human.dark_triad.facets().len(),
            131
        );
    }

    #[test]
    fn every_one_of_them_can_move() {
        // Each entry's level over a spread of people in different straits is
        // not one number: none is a constant with a name.
        let mut seen: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
        for n in 0..40u32 {
            let mut human = HumanBeing::new(format!("person-{n}"), BiologicalSex::Male);
            let share = |k: u32| f64::from((n * 7 + k * 13) % 40) / 39.0;
            for (k, feeling) in (0u32..).zip(Feeling::ALL) {
                human.emotion.feel(feeling, share(k));
            }
            (human.needs.hunger, human.needs.thirst) = (share(1), share(2));
            (human.needs.fatigue, human.needs.company) = (share(3), share(4));
            human.sensory.overall_pain_level = share(5);
            (human.reproduction.arousal, human.reproduction.libido) = (share(6), share(7));
            human.reproduction.satisfaction = share(8);
            human
                .time_together
                .insert("friend".into(), share(9) * 300.0);
            human.wronged_by("friend", share(10));
            human.attention.focus_level = share(11);
            human.attention.cognitive_load = share(12);
            human.creativity.effective_insight_generation = share(13);
            human.dark_triad = human.dark_triad.step(&human.emotion);
            human.notice_who_is_about(|_| true, |_| true);
            pass(&mut human, 500);
            for emotion in &TAXONOMY {
                let level = human.comprehensive_emotion.level(emotion.name);
                assert!((0.0..=1.0).contains(&level), "{}: {level}", emotion.name);
                let (low, high) = seen.entry(emotion.name).or_insert((level, level));
                (*low, *high) = (low.min(level), high.max(level));
            }
        }
        for (name, (low, high)) in seen {
            assert!(high - low > 0.02, "{name} stays at {low}..{high}");
        }
    }

    #[test]
    fn being_wronged_by_a_friend_is_a_betrayal_and_by_a_stranger_is_not() {
        let after = |hours_together: f64| {
            let mut human = someone();
            human.time_together.insert("them".into(), hours_together);
            human.wronged_by("them", 0.8);
            human.notice_who_is_about(|_| true, |_| true);
            pass(&mut human, 200);
            (
                human.comprehensive_emotion.level("betrayal"),
                human.comprehensive_emotion.level("hatred_permanent"),
            )
        };
        let (friend, stranger) = (after(500.0), after(0.0));
        assert!(friend.0 > 0.4, "{friend:?}");
        assert_eq!(stranger.0, 0.0);
        assert!(stranger.1 > 0.2, "hated all the same: {stranger:?}");
    }

    #[test]
    fn children_have_no_sexual_feelings() {
        let mut human = someone();
        human.reproduction.libido = 0.9;
        human.reproduction.arousal = 0.9;
        human.reproduction.satisfaction = 0.5;
        human.emotion.feel(Feeling::Love, 0.9);
        let sexual = |human: &HumanBeing| -> f64 {
            TAXONOMY
                .iter()
                .filter(|e| e.category == "sexual_pleasure")
                .map(|e| human.comprehensive_emotion.level(e.name))
                .sum()
        };
        human.development.age_years = 17.9;
        pass(&mut human, 1);
        assert_eq!(sexual(&human), 0.0);
        human.development.age_years = 18.0;
        pass(&mut human, 1);
        assert!(sexual(&human) > 0.5);
    }

    #[test]
    fn a_good_thing_is_pleasant_and_a_blow_is_not() {
        let after = |stirs| {
            let mut human = someone();
            human.moved_by(stirs, 1.0);
            pass(&mut human, 1);
            human.comprehensive_emotion.pleasantness()
        };
        assert!(after(feelings::A_CHILD_IS_BORN) > after(feelings::ATTACKED) + 0.05);
    }

    #[test]
    fn hunger_shows_at_once_and_people_saved_without_these_get_them() {
        let mut human = someone();
        human.needs.hunger = 0.9;
        pass(&mut human, 1);
        assert_eq!(human.comprehensive_emotion.level("hunger"), 0.9);
        human.comprehensive_emotion =
            serde_json::from_value(serde_json::json!({ "categories": { "basic_emotions": {} } }))
                .unwrap();
        assert!(human.comprehensive_emotion.felt.is_empty());
        pass(&mut human, 1);
        assert_eq!(human.comprehensive_emotion.felt.len(), 85);
    }
}
