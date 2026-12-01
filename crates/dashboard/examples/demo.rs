//! Serves the dashboard over fixture data: two users with about a year of
//! realistic history each.
//!
//! ```text
//! cargo run -p habits-dashboard --example demo -- [--port 8080] [--bind 127.0.0.1]
//!     [--today 2026-11-30] [--viewer idan]
//! ```
//!
//! `--today` pins "today" (and so the generated data) for reproducible
//! screenshots; by default it is the current UTC date.

#[path = "../tests/support/mod.rs"]
mod support;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Extension;
use habits_dashboard::{ClockFn, Viewer, router};
use habits_domain::{Clock, DayOfWeek, LocalDate};

struct Args {
    bind: String,
    port: u16,
    today: Option<LocalDate>,
    viewer: Option<String>,
}

fn parse_date(s: &str) -> Result<LocalDate, String> {
    let parts: Vec<i32> = s
        .split('-')
        .map(|p| p.parse::<i32>().map_err(|e| format!("bad date {s:?}: {e}")))
        .collect::<Result<_, _>>()?;
    match parts[..] {
        [y, m, d] if (1..=12).contains(&m) && (1..=31).contains(&d) => {
            Ok(LocalDate::from_ymd(y, m, d))
        }
        _ => Err(format!("bad date {s:?}, expected YYYY-MM-DD")),
    }
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        bind: "127.0.0.1".to_owned(),
        port: 8080,
        today: None,
        viewer: Some("idan".to_owned()),
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--bind" => args.bind = value()?,
            "--port" => args.port = value()?.parse().map_err(|e| format!("--port: {e}"))?,
            "--today" => args.today = Some(parse_date(&value()?)?),
            "--viewer" => {
                let v = value()?;
                args.viewer = (!v.is_empty()).then_some(v);
            }
            "-h" | "--help" => {
                println!(
                    "usage: demo [--bind ADDR] [--port N] [--today YYYY-MM-DD] [--viewer NAME|'']"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(args)
}

fn utc_today() -> LocalDate {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    LocalDate::from_unix_time_ms(ms)
}

#[tokio::main]
async fn main() {
    let args = parse_args().unwrap_or_else(|e| {
        eprintln!("demo: {e}");
        std::process::exit(2);
    });
    let today = args.today.unwrap_or_else(utc_today);
    let data = Arc::new(support::demo_data(today));
    let clock: ClockFn = Arc::new(move || Clock::new(today, DayOfWeek::Sunday));
    let mut app = router(data, clock);
    if let Some(name) = args.viewer {
        app = app.layer(Extension(Viewer(name)));
    }
    let addr: SocketAddr = format!("{}:{}", args.bind, args.port)
        .parse()
        .unwrap_or_else(|e| {
            eprintln!("demo: bad address: {e}");
            std::process::exit(2);
        });
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|e| {
            eprintln!("demo: cannot bind {addr}: {e}");
            std::process::exit(1);
        });
    println!(
        "habits dashboard demo on http://{} (today = {})",
        listener.local_addr().unwrap_or(addr),
        today.to_csv_string()
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .unwrap_or_else(|e| eprintln!("demo: {e}"));
}
