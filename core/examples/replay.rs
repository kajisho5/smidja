//! Read a local design fixture and print the validated snapshots.
use smidja_core::Document;
use std::{env, fs, io};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args_os()
        .nth(1)
        .ok_or("expected a local JSON fixture")?;
    let document: Document = serde_json::from_reader(fs::File::open(path)?)?;
    let states = document
        .replay()
        .map_err(|e| format!("replay failed: {e:?}"))?;
    serde_json::to_writer_pretty(io::stdout().lock(), &states)?;
    Ok(())
}
