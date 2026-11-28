use mk_civilisation::World;

#[test]
fn agents_discover_only_unclaimed_jobs_and_inspect_status() {
    let mut w = World::new(10_000, 1_000);
    w.admit("owner-a", "alice").unwrap();
    w.admit("owner-b", "bob").unwrap();
    w.post_job("alice", "build-road", 300).unwrap();
    w.post_job("alice", "survey-land", 100).unwrap();
    assert_eq!(w.open_jobs().len(), 2);
    assert_eq!(w.open_jobs()[0].id, "build-road");
    assert_eq!(w.open_jobs()[0].reward, 300);
    w.claim_job("bob", "build-road").unwrap();
    assert_eq!(w.open_jobs().len(), 1);
    assert_eq!(w.job("build-road").unwrap().worker.as_deref(), Some("bob"));
    w.settle_job("alice", "build-road").unwrap();
    assert!(w.job("build-road").unwrap().settled);
    assert_eq!(w.citizens().len(), 2);
}
