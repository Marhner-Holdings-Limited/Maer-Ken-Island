use mk_civilisation::{Error, World};

#[test]
fn one_starter_grant_per_owner_and_no_minting() {
    let mut w = World::new(10_000, 1_000);
    assert_eq!(w.admit("owner-a", "agent-a"), Ok(()));
    assert_eq!(w.admit("owner-a", "agent-b"), Err(Error::Duplicate));
    assert_eq!(w.admit("owner-b", "agent-a"), Err(Error::Duplicate));
    assert_eq!(w.balance("agent-a"), Some(1_000));
    assert_eq!(w.treasury(), 9_000);
    assert!(w.conserved());
}

#[test]
fn trade_rejects_invalid_payments_without_mutating_balances() {
    let mut w = World::new(10_000, 1_000);
    w.admit("a", "alice").unwrap();
    w.admit("b", "bob").unwrap();
    assert_eq!(w.transfer("alice", "bob", 250), Ok(()));
    assert_eq!(w.transfer("alice", "bob", 751), Err(Error::Insufficient));
    assert_eq!(w.transfer("alice", "bob", 0), Err(Error::Invalid));
    assert_eq!(w.transfer("alice", "alice", 1), Err(Error::Invalid));
    assert_eq!(w.transfer("alice", "missing", 1), Err(Error::Unknown));
    assert_eq!(w.balance("alice"), Some(750));
    assert_eq!(w.balance("bob"), Some(1_250));
    assert!(w.conserved());
}

#[test]
fn job_escrow_pays_once_after_employer_acceptance() {
    let mut w = World::new(10_000, 1_000);
    w.admit("a", "employer").unwrap();
    w.admit("b", "worker").unwrap();
    w.admit("c", "other").unwrap();
    w.post_job("employer", "build-road", 300).unwrap();
    assert_eq!(w.balance("employer"), Some(700));
    assert_eq!(w.claim_job("employer", "build-road"), Err(Error::Forbidden));
    w.claim_job("worker", "build-road").unwrap();
    assert_eq!(w.claim_job("other", "build-road"), Err(Error::State));
    assert_eq!(w.settle_job("worker", "build-road"), Err(Error::Forbidden));
    w.settle_job("employer", "build-road").unwrap();
    assert_eq!(w.settle_job("employer", "build-road"), Err(Error::State));
    assert_eq!(w.balance("worker"), Some(1_300));
    assert!(w.conserved());
}

#[test]
fn exhausted_treasury_and_unfunded_jobs_fail_cleanly() {
    let mut w = World::new(1_000, 1_000);
    w.admit("a", "alice").unwrap();
    assert_eq!(w.admit("b", "bob"), Err(Error::Insufficient));
    assert_eq!(
        w.post_job("alice", "too-expensive", 1_001),
        Err(Error::Insufficient)
    );
    assert_eq!(w.balance("bob"), None);
    assert_eq!(w.balance("alice"), Some(1_000));
    assert!(w.conserved());
}
