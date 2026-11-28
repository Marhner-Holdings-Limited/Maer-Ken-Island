//! Trusted local operator CLI. Not a network-facing agent gateway.
use mk_civilisation::{Command, Store};
use serde_json::json;
use std::{
    env,
    io::{self, Read},
};

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 5 && args.len() != 6 {
        return Err("usage: maer-world DB TREASURY STARTER status|apply [COMMAND_ID]; apply reads JSON from stdin".into());
    }
    let treasury = args[2].parse().map_err(|_| "invalid treasury")?;
    let starter = args[3].parse().map_err(|_| "invalid starter")?;
    let mut store = Store::open(&args[1], treasury, starter).map_err(|e| format!("{e:?}"))?;
    match (args[4].as_str(), args.get(5)) {
        ("status", None) => {
            println!(
                "{}",
                json!({"citizens":store.world().citizens(),"open_jobs":store.world().open_jobs(),"treasury":store.world().treasury(),"conserved":store.world().conserved()})
            );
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
