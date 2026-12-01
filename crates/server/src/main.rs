//! `habits-server`: run the server, or probe a running one.
//!
//! ```text
//! habits-server                 # serve (configuration from HABITS_* env)
//! habits-server healthcheck     # exit 0 iff GET /healthz on HABITS_LISTEN is 200
//! habits-server healthcheck 127.0.0.1:8080
//! habits-server rotate-server-id  # after restoring HABITS_DB from a copy
//! ```

use std::io::IsTerminal;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;

use habits_server::Config;
use habits_server::config::{DEFAULT_DB, DEFAULT_LISTEN};
use habits_server::logging::LogConfig;
use habits_store::ServerStore;

const USAGE: &str =
    "usage: habits-server [serve | healthcheck [ADDR] | rotate-server-id | --version | --help]

Configuration is read from the environment (HABITS_DB, HABITS_LISTEN,
HABITS_OIDC_ISSUER, HABITS_OIDC_AUDIENCE, ...); see docs/server.md. Logs go
to stderr (RUST_LOG, HABITS_LOG_FORMAT=text|json, HABITS_LOG_COLOR=auto|always|never).

rotate-server-id gives the database at HABITS_DB a new identity, so every
device re-sends its whole state on its next sync. Run it (with the server
stopped) after restoring the database from a copy; see docs/deploy.md.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("serve") => serve(),
        Some("healthcheck") => healthcheck(args.get(1)),
        Some("rotate-server-id") => rotate_server_id(),
        Some("-V" | "--version") => {
            println!("habits-server {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("-h" | "--help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("habits-server: unknown command {other:?}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn serve() -> ExitCode {
    match LogConfig::from_env(std::io::stderr().is_terminal()) {
        Ok(log) => log.init(),
        Err(e) => {
            eprintln!("habits-server: configuration error: {e}");
            return ExitCode::from(2);
        }
    }
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("habits-server: configuration error: {e}");
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("habits-server: {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(habits_server::run(config)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "habits-server failed");
            ExitCode::FAILURE
        }
    }
}

fn rotate_server_id() -> ExitCode {
    let path = std::env::var("HABITS_DB")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map_or_else(|| PathBuf::from(DEFAULT_DB), |v| PathBuf::from(v.trim()));
    // Opening a missing path would create an empty database: refuse instead.
    if !path.is_file() {
        eprintln!(
            "habits-server rotate-server-id: no database at {}",
            path.display()
        );
        return ExitCode::from(2);
    }
    let result = ServerStore::open(&path).and_then(|store| {
        let old = store.server_id()?;
        Ok((old, store.rotate_server_id()?))
    });
    match result {
        Ok((old, new)) => {
            println!("{}: server id {old} -> {new}", path.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("habits-server rotate-server-id: {}: {e}", path.display());
            ExitCode::FAILURE
        }
    }
}

fn healthcheck(addr: Option<&String>) -> ExitCode {
    let listen = addr
        .cloned()
        .or_else(|| std::env::var("HABITS_LISTEN").ok())
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_LISTEN.to_owned());
    let listen: SocketAddr = match listen.trim().parse() {
        Ok(a) => a,
        Err(_) => {
            eprintln!("habits-server healthcheck: not a socket address: {listen:?}");
            return ExitCode::from(2);
        }
    };
    match habits_server::healthcheck(listen) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("habits-server healthcheck: {e}");
            ExitCode::FAILURE
        }
    }
}
