//! Read-only web dashboard (PLAN.md §1 "Web UI").
//!
//! **M2 contract.** The server (B2) builds the data source and nests
//! [`router`] at `/`; the dashboard (B3) owns everything behind it. Requests
//! arrive already authenticated by Caddy forward-auth; the server inserts the
//! viewer as a [`Viewer`] request extension.

use std::sync::Arc;

use habits_domain::Clock;
use habits_sync::ReplicaState;

/// A dashboard-visible account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DashboardUser {
    pub id: i64,
    pub username: String,
}

/// What the dashboard reads. Implemented by the server over `ServerStore`,
/// and by fixtures in tests.
pub trait DashboardData: Send + Sync + 'static {
    fn users(&self) -> Result<Vec<DashboardUser>, String>;
    fn state(&self, user_id: i64) -> Result<ReplicaState, String>;
}

/// The signed-in viewer (forward-auth `X-Authentik-Username`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Viewer(pub String);

/// "Today" and first weekday as the server sees them (server-configured
/// time zone).
pub type ClockFn = Arc<dyn Fn() -> Clock + Send + Sync>;

/// All dashboard routes. Implemented by track B3.
pub fn router(data: Arc<dyn DashboardData>, clock: ClockFn) -> axum::Router {
    let _ = (data, clock);
    axum::Router::new()
}
