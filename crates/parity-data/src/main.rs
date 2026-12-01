//! `parity-data [DIR]`: writes the T5 parity dataset (`parity.db` and
//! `dataset.json`) into DIR, by default `fixtures/parity`.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let dir = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("fixtures/parity"), PathBuf::from);
    match habits_parity_data::write_fixtures(&dir) {
        Ok(()) => {
            println!(
                "wrote {} and {}",
                dir.join(habits_parity_data::DB_FILE).display(),
                dir.join(habits_parity_data::MANIFEST_FILE).display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("parity-data: {e}");
            ExitCode::FAILURE
        }
    }
}
