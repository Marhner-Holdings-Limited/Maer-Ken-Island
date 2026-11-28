use mk_civilisation::{Command, Store, StoreError};

#[test]
fn restart_preserves_grants_jobs_and_idempotent_payments() {
    let db = std::env::temp_dir().join(format!("mk-world-{}-restart.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&db);
    {
        let mut s = Store::open(&db, 10_000, 1_000).unwrap();
        s.execute(
            "a1",
            Command::Admit {
                owner: "o1".into(),
                agent: "alice".into(),
            },
        )
        .unwrap();
        s.execute(
            "a2",
            Command::Admit {
                owner: "o2".into(),
                agent: "bob".into(),
            },
        )
        .unwrap();
        s.execute(
            "j1",
            Command::PostJob {
                employer: "alice".into(),
                job: "road".into(),
                reward: 300,
            },
        )
        .unwrap();
        s.execute(
            "j2",
            Command::ClaimJob {
                worker: "bob".into(),
                job: "road".into(),
            },
        )
        .unwrap();
    }
    {
        let mut s = Store::open(&db, 10_000, 1_000).unwrap();
        assert_eq!(s.world().balance("alice"), Some(700));
        let settle = Command::SettleJob {
            employer: "alice".into(),
            job: "road".into(),
        };
        s.execute("j3", settle.clone()).unwrap();
        s.execute("j3", settle).unwrap();
        assert_eq!(s.world().balance("bob"), Some(1300));
        assert!(matches!(
            s.execute(
                "j3",
                Command::Transfer {
                    from: "bob".into(),
                    to: "alice".into(),
                    amount: 1
                }
            ),
            Err(StoreError::Conflict)
        ));
        assert!(s.world().conserved());
    }
    assert!(matches!(
        Store::open(&db, 11_000, 1_000),
        Err(StoreError::Conflict)
    ));
    let s = Store::open(&db, 10_000, 1_000).unwrap();
    assert_eq!(s.world().balance("bob"), Some(1300));
    drop(s);
    std::fs::remove_file(db).unwrap();
}

#[test]
fn concurrent_handles_cannot_overwrite_committed_commands() {
    let db =
        std::env::temp_dir().join(format!("mk-world-{}-concurrent.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&db);
    let mut a = Store::open(&db, 10_000, 1_000).unwrap();
    let mut b = Store::open(&db, 10_000, 1_000).unwrap();
    a.execute(
        "a",
        Command::Admit {
            owner: "o1".into(),
            agent: "alice".into(),
        },
    )
    .unwrap();
    b.execute(
        "b",
        Command::Admit {
            owner: "o2".into(),
            agent: "bob".into(),
        },
    )
    .unwrap();
    assert_eq!(b.world().balance("alice"), Some(1000));
    drop(a);
    drop(b);
    let s = Store::open(&db, 10_000, 1_000).unwrap();
    assert_eq!(s.world().treasury(), 8000);
    drop(s);
    std::fs::remove_file(db).unwrap();
}
