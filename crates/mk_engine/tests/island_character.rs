//! Character shows: the less stable take a setback harder (D54). That the less
//! conscientious miss more shifts is tested with attendance.

use mk_engine::humans::character::{
    takes_to_heart, EMOTIONAL_STABILITY, REACTIVITY_PER_NEUROTICISM_SD,
};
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
