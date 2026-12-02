//! Trusted local operator CLI. Not a network-facing agent gateway.
use mk_civilisation::{Command, Store};
use rusqlite::{Connection, OpenFlags};
use serde_json::json;
use std::{
    env,
    io::{self, Read},
    path::Path,
    time::Duration,
};

fn backup(source: &Path, output: &Path, treasury: u64, starter: u64) -> Result<(), String> {
    let db = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    db.busy_timeout(Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    let genesis: (i64, String, String) = db
        .query_row(
            "SELECT version,treasury,starter FROM genesis WHERE id=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|e| e.to_string())?;
    if genesis != (1, treasury.to_string(), starter.to_string()) {
        return Err("world genesis parameters do not match".into());
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let staged = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    let path = staged
        .path()
        .to_str()
        .ok_or("backup staging path must be UTF-8")?;
    db.execute("VACUUM INTO ?1", [path])
        .map_err(|e| e.to_string())?;
    staged.as_file().sync_all().map_err(|e| e.to_string())?;
    staged
        .persist_noclobber(output)
        .map_err(|e| e.error.to_string())?;
    #[cfg(unix)]
    std::fs::File::open(parent)
        .and_then(|directory| directory.sync_all())
        .map_err(|e| format!("backup published but directory sync failed: {e}"))?;
    println!("backup saved");
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 5 && args.len() != 6 {
        return Err("usage: maer-world DB TREASURY STARTER status | checkpoint | backup OUTPUT | apply COMMAND_ID; apply reads JSON from stdin".into());
    }
    let treasury = args[2].parse().map_err(|_| "invalid treasury")?;
    let starter = args[3].parse().map_err(|_| "invalid starter")?;
    if args[4] == "backup" {
        let output = args.get(5).ok_or("backup requires an output path")?;
        return backup(Path::new(&args[1]), Path::new(output), treasury, starter);
    }
    let mut store = Store::open(&args[1], treasury, starter).map_err(|e| format!("{e:?}"))?;
    match (args[4].as_str(), args.get(5)) {
        ("status", None) => {
            println!(
                "{}",
                json!({"citizens":store.world().citizens(),"open_jobs":store.world().open_jobs(),"treasury":store.world().treasury(),"conserved":store.world().conserved(),"snapshot_seq":store.snapshot_seq().map_err(|e| format!("{e:?}"))?})
            );
        }
        ("checkpoint", None) => {
            let seq = store.checkpoint().map_err(|e| format!("{e:?}"))?;
            println!("{}", json!({"checkpoint_seq": seq}));
        }
        ("apply", Some(id)) => {
            let mut input = String::new();
            io::stdin()
                .take(65537)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 65536 {
                return Err("command too large".into());
            }
            let command: Command = serde_json::from_str(&input).map_err(|e| e.to_string())?;
            store.execute(id, command).map_err(|e| format!("{e:?}"))?;
            println!("{}", json!({"accepted":true,"command_id":id}));
        }
        _ => return Err("invalid operation".into()),
    }
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
