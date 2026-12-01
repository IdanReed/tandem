//! Generates the shell-visible foreign types (Event, ViewModel, Effect,
//! Request(s)) with Crux's facet typegen.
//!
//!   cargo run -p habits-ffi --features codegen --bin codegen -- kotlin <out-dir>
//!   cargo run -p habits-ffi --features codegen --bin codegen -- swift  <out-dir>
//!
//! It registers `habits_ffi::Effect` (what crosses the FFI), not
//! `habits_core::Effect`, so Rust-handled effects such as `Store` get no
//! foreign type at all.

use std::{env, error::Error, path::PathBuf, process::ExitCode};

use crux_core::type_generation::facet::{Config, Export as _, TypeRegistry};

/// Kotlin package / Swift module of the generated types.
const KOTLIN_PACKAGE: &str = "com.idanreed.habits.shared";
const SWIFT_MODULE: &str = "SharedTypes";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let [language, out_dir] = args.as_slice() else {
        eprintln!("usage: codegen <kotlin|swift> <out-dir>");
        return ExitCode::from(2);
    };
    match generate(language, PathBuf::from(out_dir)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("codegen failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn generate(language: &str, out_dir: PathBuf) -> Result<(), Box<dyn Error>> {
    let mut registry = TypeRegistry::new();
    habits_ffi::Effect::register_types(&mut registry)?
        .register_type::<habits_core::Event>()?
        .register_type::<habits_core::ViewModel>()?;
    let typegen = registry.build()?;

    match language {
        "kotlin" => typegen.kotlin(&Config::builder(KOTLIN_PACKAGE, out_dir).build())?,
        "swift" => typegen.swift(&Config::builder(SWIFT_MODULE, out_dir).build())?,
        other => return Err(format!("unsupported language {other:?}").into()),
    }
    Ok(())
}
