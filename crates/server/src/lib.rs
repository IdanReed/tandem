//! The habits sync server (PLAN.md §2, ADR 0004).
//!
//! Routes:
//! - `GET /healthz`: liveness (database answers), no auth.
//! - `POST /api/v1/sync`: bearer JWT from the OIDC issuer ([`auth`]); body
//!   size limited; changes validated against the server clock.
//! - the read-only dashboard (`habits_dashboard::router`, merged at `/`),
//!   behind forward-auth ([`web::forward_auth`]).
//!
//! Configuration comes from the environment ([`Config`]); `docs/server.md`
//! is the reference.

pub mod api;
pub mod auth;
pub mod config;
pub mod logging;
pub mod web;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use habits_store::ServerStore;

pub use auth::{AuthError, Identity, Verifier};
pub use config::{Config, ConfigError, OidcConfig};

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// The whole HTTP app over `store`.
pub fn app(store: Arc<ServerStore>, verifier: Arc<Verifier>, config: &Config) -> Router {
    let api = Router::new()
        .route("/v1/sync", post(api::sync))
        .fallback(|| async { api::ApiError::not_found() })
        .layer(DefaultBodyLimit::max(config.max_body_bytes))
        .with_state(api::ApiState {
            store: store.clone(),
            verifier,
        });

    // The dashboard sets no fallback (its contract), so it merges at the root;
    // the layer puts each of its routes behind forward-auth.
    let dashboard = habits_dashboard::router(
        Arc::new(web::StoreData(store.clone())),
        web::clock_fn(config.time_zone.clone(), config.first_weekday),
    )
    .layer(axum::middleware::from_fn_with_state(
        config.forward_auth_header.clone(),
        web::forward_auth,
    ));

    Router::new()
        .route("/healthz", get(healthz))
        .with_state(store)
        .nest("/api", api)
        .merge(dashboard)
}

async fn healthz(State(store): State<Arc<ServerStore>>) -> Response {
    match tokio::task::spawn_blocking(move || store.health_check()).await {
        Ok(Ok(())) => (StatusCode::OK, "ok\n").into_response(),
        Ok(Err(e)) => {
            tracing::error!(error = %e, "health check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable\n").into_response()
        }
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "health check failed\n").into_response(),
    }
}

/// A server running in the background until [`Running::shutdown`] or drop.
pub struct Running {
    pub addr: SocketAddr,
    pub store: Arc<ServerStore>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    task: Option<tokio::task::JoinHandle<std::io::Result<()>>>,
}

impl Running {
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Stops accepting connections and waits for in-flight requests.
    pub async fn shutdown(mut self) -> std::io::Result<()> {
        self.stop().await
    }

    /// [`shutdown`](Running::shutdown) without giving up the handle: stops
    /// accepting connections, waits for in-flight requests, then marks the
    /// database as cleanly closed ([`ServerStore::end_serving`]). Without
    /// that (a crash, or a drop), the next start rotates the server id.
    pub async fn stop(&mut self) -> std::io::Result<()> {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        let Some(task) = self.task.take() else {
            return Ok(());
        };
        task.await.map_err(std::io::Error::other)??;
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || store.end_serving())
            .await
            .map_err(std::io::Error::other)?
            .map_err(std::io::Error::other)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

/// Opens the database at `config.db_path`, binds `config.listen` and serves.
pub async fn start(config: Config) -> Result<Running, BoxError> {
    let store = Arc::new(ServerStore::open(&config.db_path)?);
    start_with_store(config, store).await
}

/// Like [`start`], over an already open store.
///
/// Marks the database as served ([`ServerStore::begin_serving`]); if the
/// previous process did not stop cleanly, or the file is a restored copy of
/// a running database, that gives it a new server id, so devices re-send
/// what it may lack (ADR 0004 amendment).
pub async fn start_with_store(
    config: Config,
    store: Arc<ServerStore>,
) -> Result<Running, BoxError> {
    let rotated = {
        let store = store.clone();
        tokio::task::spawn_blocking(move || store.begin_serving()).await??
    };
    let server_id = store.server_id()?;
    if rotated {
        tracing::warn!(
            %server_id,
            "database was not shut down cleanly or is a restored copy: new server id, \
             devices will re-send their data"
        );
    } else {
        tracing::info!(%server_id, "database opened");
    }
    let verifier = Arc::new(Verifier::new(config.oidc.clone()));
    let listener = tokio::net::TcpListener::bind(config.listen).await?;
    let addr = listener.local_addr()?;
    let app = app(store.clone(), verifier, &config);
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = rx.await;
            })
            .await
    });
    Ok(Running {
        addr,
        store,
        shutdown: Some(tx),
        task: Some(task),
    })
}

/// Serves until SIGINT/SIGTERM.
pub async fn run(config: Config) -> Result<(), BoxError> {
    let running = start(config).await?;
    tracing::info!(addr = %running.addr, "habits-server listening");
    shutdown_signal().await;
    tracing::info!("shutting down");
    running.shutdown().await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = term => {}
    }
}

/// `GET /healthz` on the server listening at `listen` (a wildcard address
/// means loopback). For the container healthcheck: the image has no curl.
pub fn healthcheck(listen: SocketAddr) -> Result<(), String> {
    use std::io::{Read, Write};
    let mut target = listen;
    if target.ip().is_unspecified() {
        target.set_ip(match target {
            SocketAddr::V4(_) => std::net::Ipv4Addr::LOCALHOST.into(),
            SocketAddr::V6(_) => std::net::Ipv6Addr::LOCALHOST.into(),
        });
    }
    let timeout = Duration::from_secs(5);
    let mut conn = std::net::TcpStream::connect_timeout(&target, timeout)
        .map_err(|e| format!("connect {target}: {e}"))?;
    conn.set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    conn.set_write_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    conn.write_all(
        format!("GET /healthz HTTP/1.1\r\nHost: {target}\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .map_err(|e| format!("send: {e}"))?;
    let mut buf = Vec::new();
    conn.take(4096)
        .read_to_end(&mut buf)
        .map_err(|e| format!("read: {e}"))?;
    let response = String::from_utf8_lossy(&buf);
    let status = response.lines().next().unwrap_or_default();
    if status.split_whitespace().nth(1) == Some("200") {
        Ok(())
    } else {
        Err(format!("unhealthy: {status:?}"))
    }
}
