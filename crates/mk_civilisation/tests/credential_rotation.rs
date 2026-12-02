use mk_civilisation::{AgentAction, Store, StoreError};
use std::process::Command;

#[test]
fn operator_rotation_changes_authentication_without_reissuing_citizenship() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("world.sqlite");
    let mut reader = Store::open(&db, 10_000, 1_000).unwrap();
    let old = reader.provision("operator", "alice").unwrap();
    let unrelated = reader.provision("other-operator", "bob").unwrap();
    let transfer = AgentAction::Transfer {
        to: "bob".into(),
        amount: 25,
    };
    reader
        .agent_execute(&old, "transfer", transfer.clone())
        .unwrap();
    let operator = |operation, agent| {
        Command::new(env!("CARGO_BIN_EXE_maer-gateway"))
            .arg(&db)
            .args(["10000", "1000", operation, agent])
            .output()
            .unwrap()
    };

    let rotation = operator("rotate", "alice");
    assert!(
        rotation.status.success(),
        "{}",
        String::from_utf8_lossy(&rotation.stderr)
    );
    let stdout = String::from_utf8(rotation.stdout).unwrap();
    let new = stdout.trim();
    assert_ne!(old, new);
    assert_eq!(new.len(), 64);
    assert!(matches!(
        reader.agent_view(&old),
        Err(StoreError::Unauthorized)
    ));
    assert!(matches!(
        reader.agent_execute(&old, "old-action", transfer.clone()),
        Err(StoreError::Unauthorized)
    ));
    reader.agent_execute(new, "transfer", transfer).unwrap();
    assert_eq!(reader.agent_view(new).unwrap().balance, 975);
    assert_eq!(reader.agent_view(&unrelated).unwrap().balance, 1025);
    let mut reopened = Store::open(&db, 10_000, 1_000).unwrap();
    assert_eq!(reopened.agent_view(new).unwrap().agent, "alice");
    assert_eq!(reopened.world().treasury(), 8_000);
    assert_eq!(reopened.world().journal().len(), 3);

    assert!(operator("revoke", "alice").status.success());
    assert!(matches!(
        reader.agent_view(new),
        Err(StoreError::Unauthorized)
    ));
    for agent in ["alice", "unknown"] {
        let refused = operator("rotate", agent);
        assert!(!refused.status.success());
        assert!(refused.stdout.is_empty());
    }
}
