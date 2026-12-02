#[test]
fn exports_real_regional_sites_on_the_canonical_grid() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = tempfile::tempdir().unwrap();
    let mut scenario =
        mk_island::IslandScenario::load(&root.join("fixtures/island/default_scenario.json"))
            .unwrap();
    scenario.profile = mk_island::IslandProfile::test_small();
    scenario.seed = [0; 32];
    scenario.seed[0] = 16;
    scenario.estate_patch.tree_cap = 50;
    scenario.spin_up_years = 0;
    let source = tmp.path().join("scenario.json");
    std::fs::write(&source, serde_json::to_vec(&scenario).unwrap()).unwrap();
    let output = tmp.path().join("survey.json");
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_island"))
        .current_dir(&root)
        .arg("survey-resources")
        .arg("--scenario")
        .arg(&source)
        .arg("--to")
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let survey: serde_json::Value =
        serde_json::from_slice(&std::fs::read(output).unwrap()).unwrap();
    assert_eq!(survey["version"], 1);
    assert_eq!(survey["tick"], 0);
    let canon =
        mk_core::canon::CanonLocked::load(&root.join("fixtures/island/canon.json")).unwrap();
    let mut life =
        mk_engine::regional::life::IslandLife::bootstrap(scenario, std::sync::Arc::new(canon))
            .unwrap();
    let bytes =
        island::serve::projection::elevation_bin(&island::serve::projection::Terrain::of(&life));
    assert_eq!(
        survey["terrain_digest"],
        blake3::hash(&bytes).to_hex().as_str()
    );
    let sites = life.resources.as_ref().unwrap().sites();
    assert!(!sites.is_empty());
    let expected: serde_json::Value =
        serde_json::from_slice(&serde_json::to_vec(sites).unwrap()).unwrap();
    assert_eq!(survey["sites"], expected);

    let site = &sites[0];
    let (id, removal) = (site.id, site.remaining_t / 2.0);
    assert!(removal > 0.0);
    let resources = life.resources.as_mut().unwrap();
    assert_eq!(resources.remove(id, removal).unwrap(), removal);
    let remaining = resources.site(id).unwrap().remaining_t;
    let snapshot = tmp.path().join("island.mks");
    mk_engine::io::save_island_snapshot(&mut life, &snapshot).unwrap();
    let output = tmp.path().join("saved-survey.json");
    let run = || {
        std::process::Command::new(env!("CARGO_BIN_EXE_island"))
            .current_dir(&root)
            .arg("survey-resources")
            .arg("--snapshot")
            .arg(&snapshot)
            .arg("--to")
            .arg(&output)
            .output()
            .unwrap()
    };
    let result = run();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let exported = std::fs::read(&output).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&exported).unwrap();
    assert_eq!(saved["terrain_digest"], survey["terrain_digest"]);
    let observed = saved["sites"][id as usize]["remaining_t"].as_f64().unwrap();
    assert!((observed - remaining).abs() <= remaining * f64::EPSILON);
    assert!(!run().status.success());
    assert_eq!(std::fs::read(output).unwrap(), exported);
}
