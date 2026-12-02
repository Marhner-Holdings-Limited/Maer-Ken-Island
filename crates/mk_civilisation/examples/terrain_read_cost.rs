//! A small warm-read benchmark, isolating terrain overhead from journal growth.
use mk_civilisation::Store;
use mk_island_api::Terrain;
use std::time::Instant;

fn main() {
    const SAMPLES: usize = 75;
    let dir = tempfile::tempdir().expect("benchmark directory");
    let bytes = Terrain {
        rows: 960,
        cols: 1_200,
        cell_size_m: 2_000.0,
        elevation_m: vec![50.0; 960 * 1_200],
        land: vec![true; 960 * 1_200],
    }
    .encode();
    let mut store =
        Store::open_with_terrain(dir.path().join("world.db"), 10_000, 1_000, &bytes, 0, 0).unwrap();
    let token = store.provision("operator", "agent").unwrap();
    assert_eq!(store.agent_view(&token).unwrap().balance, 1_000);
    let mut durations = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let started = Instant::now();
        let view = store.agent_view(&token).unwrap();
        durations.push(started.elapsed());
        assert_eq!(view.balance, 1_000);
    }
    durations.sort_unstable();
    println!(
        "960x1200 MKIE, {SAMPLES} warm reads: median {:.1} us",
        durations[SAMPLES / 2].as_secs_f64() * 1e6
    );
}
