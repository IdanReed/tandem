//! Writes the facet registry of the shell-visible types as JSON:
//!
//!   cargo run --manifest-path shells/ios/tools/schema/Cargo.toml -- <out.json>
//!
//! The registration mirrors crates/ffi/src/bin/codegen.rs, so the schema
//! describes exactly the types in the generated SharedTypes.swift. Output:
//! `[{"name": "<type>", "format": <facet_generate ContainerFormat>}, …]`,
//! sorted by name.

use std::{env, error::Error, fs::File, io::BufWriter, process::ExitCode};

use crux_core::type_generation::facet::{Export as _, TypeRegistry};
use serde::Serialize;

#[derive(Serialize)]
struct Entry<'a, F: Serialize> {
    name: &'a str,
    format: &'a F,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let [out] = args.as_slice() else {
        eprintln!("usage: habits-ios-schema <out.json>");
        return ExitCode::from(2);
    };
    match dump(out) {
        Ok(count) => {
            eprintln!("wrote {count} types to {out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("schema dump failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn dump(out: &str) -> Result<usize, Box<dyn Error>> {
    let mut registry = TypeRegistry::new();
    habits_ffi::Effect::register_types(&mut registry)?
        .register_type::<habits_core::Event>()?
        .register_type::<habits_core::ViewModel>()?;
    let registry = registry.build()?.registry();

    // Swift puts every type in one module, so names must be unique.
    let mut names = std::collections::BTreeSet::new();
    for qualified in registry.keys() {
        if !names.insert(qualified.name.as_str()) {
            return Err(format!("type name {} appears in two namespaces", qualified.name).into());
        }
    }
    let entries: Vec<Entry<'_, _>> = registry
        .iter()
        .map(|(qualified, format)| Entry {
            name: qualified.name.as_str(),
            format,
        })
        .collect();
    serde_json::to_writer_pretty(BufWriter::new(File::create(out)?), &entries)?;
    Ok(entries.len())
}
