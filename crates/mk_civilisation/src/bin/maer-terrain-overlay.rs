//! Local, read-only overlay exporter. Does not mutate the regional island.
use mk_civilisation::{Store, TerrainOverlay};
use std::{env, fs, io::Read};
fn run() -> Result<(), String> {
    let a: Vec<_> = env::args().collect();
    if a.len() != 7 {
        return Err(
            "usage: maer-terrain-overlay DB TREASURY STARTER TERRAIN_FILE ORIGIN_ROW ORIGIN_COL"
                .into(),
        );
    }
    let treasury = a[2].parse().map_err(|_| "invalid treasury")?;
    let starter = a[3].parse().map_err(|_| "invalid starter")?;
    let row = a[5].parse().map_err(|_| "invalid row")?;
    let col = a[6].parse().map_err(|_| "invalid col")?;
    let mut bytes = Vec::new();
    fs::File::open(&a[4])
        .map_err(|e| e.to_string())?
        .take(64 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 64 * 1024 * 1024 {
        return Err("terrain exceeds 64 MiB export limit".into());
    }
    if !std::path::Path::new(&a[1]).is_file() {
        return Err("existing world database required".into());
    }
    let store = Store::open(&a[1], treasury, starter).map_err(|e| format!("{e:?}"))?;
    let overlay = TerrainOverlay::from_bytes(&bytes, row, col, store.world())
        .map_err(|e| format!("{e:?}"))?;
    println!(
        "{}",
        serde_json::to_string(&overlay).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
