//! Character shows in what people do: the conscientious go to work more, and
//! the less stable take a setback harder (D47, D54).

use mk_core::rng::RngRegistry;
use mk_engine::humans::autonomy::WORK_SCORE_PER_CONSCIENTIOUSNESS_SD;
use mk_engine::humans::character::{
    takes_to_heart, CONSCIENTIOUSNESS, EMOTIONAL_STABILITY, REACTIVITY_PER_NEUROTICISM_SD,
};
use mk_engine::humans::{ActionKind, AgentWorldObservation, HumanBeing};
use mk_engine::validation::{default_reference_dir, ReferenceDomain, ReferenceLibrary};

#[test]
fn the_figures_are_the_reference_packs() {
    let library = ReferenceLibrary::load(&default_reference_dir()).unwrap();
    let item = library
        .item(ReferenceDomain::Humans, "daily_stress_and_neuroticism")
        .unwrap();
    let table = item.table().unwrap();
    let get = |row: &str| table.get(row, "value").unwrap();
    assert_eq!(
        REACTIVITY_PER_NEUROTICISM_SD,
        get("stress by neuroticism") * get("neuroticism sd") / get("stress")
    );
    assert_eq!(takes_to_heart(EMOTIONAL_STABILITY.usual), 1.0);
}

#[test]
fn the_conscientious_go_to_work_more_often() {
    let worked = |conscientiousness: f64| {
        let rng = RngRegistry::new([5; 32]);
        let observation = AgentWorldObservation {
            wage_need: 0.5,
            ..Default::default()
        };
        (0..4_000)
            .filter(|&tick| {
                let mut person =
                    HumanBeing::new("worker".to_string(), mk_core::human::BiologicalSex::Female);
                person.profile.temperament_matrix.conscientiousness = conscientiousness as f32;
                person.decide(&observation, tick, &rng);
                person.economy_action.kind == ActionKind::Work
            })
            .count()
    };
    let spread = CONSCIENTIOUSNESS.sd;
    let (low, usual, high) = (
        worked(CONSCIENTIOUSNESS.usual - spread),
        worked(CONSCIENTIOUSNESS.usual),
        worked(CONSCIENTIOUSNESS.usual + spread),
    );
    assert!(low < usual && usual < high, "{low} {usual} {high}");
    // It leans on the choice, it does not make it.
    assert!(low > 0 && high < 4_000, "{low} {usual} {high}");
    const { assert!(WORK_SCORE_PER_CONSCIENTIOUSNESS_SD > 0.0) };
}
