//! Gem-D's chart and temperament come from the birth the owner gave: 3 March
//! 1998, 2:10 to 2:15 pm, Pukekohe (2026-12-28).

use chrono::{DateTime, Utc};
use mk_core::human::astrology::{
    AstrologyEngine, AstrologyTraitMapper, BirthChart, GeoCoordinates, ZodiacSign,
};
use mk_core::human::Zodiac;
use mk_engine::humans::HumanBeing;

const SIGNS: [ZodiacSign; 12] = [
    ZodiacSign::Aries,
    ZodiacSign::Taurus,
    ZodiacSign::Gemini,
    ZodiacSign::Cancer,
    ZodiacSign::Leo,
    ZodiacSign::Virgo,
    ZodiacSign::Libra,
    ZodiacSign::Scorpio,
    ZodiacSign::Sagittarius,
    ZodiacSign::Capricorn,
    ZodiacSign::Aquarius,
    ZodiacSign::Pisces,
];

/// What a chart scores for extroversion, emotional intensity, stability,
/// empathy, assertiveness, adaptability, conscientiousness and openness.
fn scores(sun: ZodiacSign, moon: ZodiacSign, rising: ZodiacSign) -> [f64; 8] {
    let elements = AstrologyEngine::calculate_elemental_balance(sun, moon, rising);
    let modalities = AstrologyEngine::calculate_modality_balance(sun, moon, rising);
    let t = AstrologyTraitMapper::map_elemental_to_temperament(&elements);
    let b = AstrologyTraitMapper::map_modality_to_behavior(&modalities);
    [
        t.extroversion,
        t.emotional_intensity,
        t.emotional_stability,
        t.empathy,
        b.initiative,
        b.adaptability,
        t.conscientiousness,
        t.openness_to_experience,
    ]
    .map(f64::from)
}

/// How the same traits are spread (mean, sd) among the 91 townspeople of
/// seven small islands, measured 2026-12-28.
const PEOPLE: [(f64, f64); 8] = [
    (0.403, 0.122),
    (0.424, 0.096),
    (0.431, 0.112),
    (0.429, 0.090),
    (0.456, 0.126),
    (0.473, 0.129),
    (0.442, 0.113),
    (0.433, 0.110),
];

fn chart(at: &str) -> BirthChart {
    let at: DateTime<Utc> = DateTime::parse_from_rfc3339(at).unwrap().to_utc();
    let pukekohe = GeoCoordinates {
        latitude: -37.146,
        longitude: 174.91,
    };
    AstrologyEngine::compute_birth_chart(at, pukekohe).unwrap()
}

#[test]
fn the_chart_is_the_same_from_ten_past_to_quarter_past_two() {
    // Swiss Ephemeris: sun 12 Pisces, moon 12 Taurus, 7 to 8 Gemini rising.
    for at in ["1998-03-03T14:10:00+13:00", "1998-03-03T14:15:00+13:00"] {
        let chart = chart(at);
        assert_eq!(chart.sun, ZodiacSign::Pisces);
        assert_eq!(chart.moon, ZodiacSign::Taurus);
        assert_eq!(chart.ascendant, ZodiacSign::Gemini);
    }
    let gem_d = HumanBeing::gem_d_founder();
    let signs = &gem_d.profile.genome.astrology;
    assert_eq!(signs.sun_sign, Zodiac::Pisces);
    assert_eq!(signs.moon_sign, Zodiac::Taurus);
    assert_eq!(signs.rising_sign, Zodiac::Gemini);
}

#[test]
fn gem_d_is_who_the_chart_says() {
    let chart = chart("1998-03-03T14:10:00+13:00");
    let theirs = scores(chart.sun, chart.moon, chart.ascendant);
    let mut all = Vec::new();
    for sun in SIGNS {
        for moon in SIGNS {
            all.extend(SIGNS.map(|rising| scores(sun, moon, rising)));
        }
    }
    let t = HumanBeing::gem_d_founder().profile.temperament_matrix;
    let has = [
        t.introversion_extroversion,
        t.emotional_intensity,
        t.emotional_stability,
        t.empathy,
        t.assertiveness,
        t.adaptability,
        t.conscientiousness,
        t.openness_to_experience,
    ];
    let n = all.len() as f64;
    for (i, (usual, sd)) in PEOPLE.into_iter().enumerate() {
        let mean = all.iter().map(|s| s[i]).sum::<f64>() / n;
        let spread = (all.iter().map(|s| (s[i] - mean).powi(2)).sum::<f64>() / n).sqrt();
        let ought = usual + sd * (theirs[i] - mean) / spread;
        assert!((f64::from(has[i]) - ought).abs() < 0.0075, "{i}: {ought}");
    }
}
