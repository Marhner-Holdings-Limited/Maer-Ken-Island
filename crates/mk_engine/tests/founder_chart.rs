//! Gem-D's chart comes from the birth the owner gave: 3 March
//! 1998, 2:10 to 2:15 pm, Pukekohe (2026-12-28).

use chrono::{DateTime, Utc};
use mk_core::human::astrology::{AstrologyEngine, BirthChart, GeoCoordinates, ZodiacSign};
use mk_core::human::Zodiac;
use mk_engine::humans::HumanBeing;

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
