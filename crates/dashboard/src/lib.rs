//! Read-only web dashboard (PLAN.md §1 "Web UI").
//!
//! **M2 contract.** The server (B2) builds the data source and nests
//! [`router`] at `/`; the dashboard (B3) owns everything behind it. Requests
//! arrive already authenticated by Caddy forward-auth; the server inserts the
//! viewer as a [`Viewer`] request extension.
//!
//! Routes (see `docs/dashboard.md`):
//! - `GET /`: both users' habits, in upstream display order.
//! - `GET /u/{user}/h/{uuid}`: a habit's detail cards (`?score=` / `?bar=`
//!   pick the chart buckets: `day`, `week`, `month`, `quarter`, `year`).
//! - `GET /u/{user}/h/{uuid}/score`, `…/bar`: one card, for htmx swaps.
//! - `GET /static/{path}`: embedded CSS/JS.
//!
//! The router sets no fallback, so the server can `merge` it with its own.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use habits_domain::Clock;
use habits_sync::ReplicaState;
use serde::Deserialize;

mod assets;
mod charts;
mod format;
mod model;
mod pages;
mod svg;
mod theme;

use pages::PageError;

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

/// An in-memory [`DashboardData`]: users with fixed states, in order.
/// Used by tests and the demo; handy for the server's tests too.
#[derive(Clone, Debug, Default)]
pub struct MemoryData {
    users: Vec<(DashboardUser, ReplicaState)>,
}

impl MemoryData {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a user with the given state.
    pub fn with_user(mut self, id: i64, username: &str, state: ReplicaState) -> Self {
        self.users.push((
            DashboardUser {
                id,
                username: username.to_owned(),
            },
            state,
        ));
        self
    }
}

impl DashboardData for MemoryData {
    fn users(&self) -> Result<Vec<DashboardUser>, String> {
        Ok(self.users.iter().map(|(u, _)| u.clone()).collect())
    }

    fn state(&self, user_id: i64) -> Result<ReplicaState, String> {
        self.users
            .iter()
            .find(|(u, _)| u.id == user_id)
            .map(|(_, s)| s.clone())
            .ok_or_else(|| format!("no user {user_id}"))
    }
}

#[derive(Clone)]
struct App {
    data: Arc<dyn DashboardData>,
    clock: ClockFn,
}

#[derive(Deserialize)]
struct BucketQuery {
    score: Option<String>,
    bar: Option<String>,
}

/// All dashboard routes. Implemented by track B3.
pub fn router(data: Arc<dyn DashboardData>, clock: ClockFn) -> axum::Router {
    Router::new()
        .route("/", get(overview))
        .route("/u/{user}/h/{uuid}", get(habit))
        .route("/u/{user}/h/{uuid}/score", get(score_card))
        .route("/u/{user}/h/{uuid}/bar", get(bar_card))
        .route("/static/{*path}", get(assets::serve))
        .with_state(App { data, clock })
}

fn viewer_name(viewer: Option<Extension<Viewer>>) -> Option<String> {
    viewer.map(|Extension(Viewer(name))| name)
}

/// Runs page work off the async executor (the data source may block).
async fn page<F>(viewer: Option<String>, work: F) -> Response
where
    F: FnOnce(Option<String>) -> Result<Response, PageError> + Send + 'static,
{
    let v = viewer.clone();
    let result = tokio::task::spawn_blocking(move || work(v))
        .await
        .unwrap_or_else(|e| Err(PageError::internal(format!("worker: {e}"))));
    match result {
        Ok(response) => response,
        Err(err) => {
            let body = pages::error_page(&err, viewer);
            (err.status, html_headers(), body).into_response()
        }
    }
}

fn html_headers() -> [(header::HeaderName, HeaderValue); 1] {
    [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))]
}

fn html(body: String) -> Response {
    (StatusCode::OK, html_headers(), Html(body)).into_response()
}

async fn overview(State(app): State<App>, viewer: Option<Extension<Viewer>>) -> Response {
    page(viewer_name(viewer), move |viewer| {
        pages::overview(&*app.data, (app.clock)(), viewer).map(html)
    })
    .await
}

async fn habit(
    State(app): State<App>,
    Path((user, uuid)): Path<(String, String)>,
    Query(q): Query<BucketQuery>,
    viewer: Option<Extension<Viewer>>,
) -> Response {
    page(viewer_name(viewer), move |viewer| {
        let ctx = pages::habit_context(
            &*app.data,
            (app.clock)(),
            &user,
            &uuid,
            q.score.as_deref(),
            q.bar.as_deref(),
        )?;
        ctx.page(viewer).map(html)
    })
    .await
}

async fn score_card(
    State(app): State<App>,
    Path((user, uuid)): Path<(String, String)>,
    Query(q): Query<BucketQuery>,
    viewer: Option<Extension<Viewer>>,
) -> Response {
    page(viewer_name(viewer), move |_| {
        let ctx = pages::habit_context(
            &*app.data,
            (app.clock)(),
            &user,
            &uuid,
            q.score.as_deref(),
            q.bar.as_deref(),
        )?;
        fragment(&ctx, askama::Template::render(&ctx.score_card()))
    })
    .await
}

async fn bar_card(
    State(app): State<App>,
    Path((user, uuid)): Path<(String, String)>,
    Query(q): Query<BucketQuery>,
    viewer: Option<Extension<Viewer>>,
) -> Response {
    page(viewer_name(viewer), move |_| {
        let ctx = pages::habit_context(
            &*app.data,
            (app.clock)(),
            &user,
            &uuid,
            q.score.as_deref(),
            q.bar.as_deref(),
        )?;
        fragment(&ctx, askama::Template::render(&ctx.bar_card()))
    })
    .await
}

/// A card fragment; `HX-Replace-Url` keeps the address bar on the full page
/// with the chosen buckets, so a reload shows the same thing.
fn fragment(
    ctx: &pages::HabitContext,
    body: askama::Result<String>,
) -> Result<Response, PageError> {
    let body = body.map_err(|e| PageError::internal(format!("template: {e}")))?;
    let mut response = html(body);
    if let Ok(url) = HeaderValue::from_str(&ctx.page_url()) {
        response.headers_mut().insert("HX-Replace-Url", url);
    }
    Ok(response)
}
