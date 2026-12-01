//! `habits-server`: run the server, or probe a running one.
//!
//! ```text
//! habits-server                 # serve (configuration from HABITS_* env)
//! habits-server healthcheck     # exit 0 iff GET /healthz on HABITS_LISTEN is 200
//! habits-server healthcheck 127.0.0.1:8080
//! ```

use std::net::SocketAddr;
use std::process::ExitCode;

use habits_server::Config;
use habits_server::config::DEFAULT_LISTEN;

const USAGE: &str = "usage: habits-server [serve | healthcheck [ADDR] | --version | --help]

Configuration is read from the environment (HABITS_DB, HABITS_LISTEN,
HABITS_OIDC_ISSUER, HABITS_OIDC_AUDIENCE, ...); see docs/server.md.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("serve") => serve(),
        Some("healthcheck") => healthcheck(args.get(1)),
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
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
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
