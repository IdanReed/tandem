//! The dashboard side: forward-auth, the `DashboardData` source and the clock.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderName, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use habits_dashboard::{ClockFn, DashboardData, DashboardUser, Viewer};
use habits_domain::{Clock, DayOfWeek, LocalDate};
use habits_store::ServerStore;
use habits_sync::ReplicaState;
use jiff::Timestamp;
use jiff::tz::TimeZone;

/// The dashboard's data, read straight from the server store. Calls block
/// briefly on the store's mutex; at two users that is fine inside handlers.
pub struct StoreData(pub Arc<ServerStore>);

impl DashboardData for StoreData {
    fn users(&self) -> Result<Vec<DashboardUser>, String> {
        let users = self.0.users().map_err(|e| e.to_string())?;
        Ok(users
            .into_iter()
            .map(|u| DashboardUser {
                id: u.id,
                username: u.username,
            })
            .collect())
    }

    fn state(&self, user_id: i64) -> Result<ReplicaState, String> {
        self.0.load_state(user_id).map_err(|e| e.to_string())
    }
}

/// "Today" in `tz` at instant `now`.
pub fn clock_at(now: Timestamp, tz: &TimeZone, first_weekday: DayOfWeek) -> Clock {
    let date = now.to_zoned_datetime(tz.clone()).date();
    Clock::new(
        LocalDate::from_ymd(
            i32::from(date.year()),
            i32::from(date.month()),
            i32::from(date.day()),
        ),
        first_weekday,
    )
}

/// The dashboard's clock: the server's configured zone and first weekday.
pub fn clock_fn(tz: TimeZone, first_weekday: DayOfWeek) -> ClockFn {
    Arc::new(move || clock_at(Timestamp::now(), &tz, first_weekday))
}

/// Requires the forward-auth username header (set by Caddy after Authentik
/// accepted the session) and passes it on as a [`Viewer`]. The server must
/// only be reachable through Caddy, which overwrites the header.
pub async fn forward_auth(
    State(header): State<HeaderName>,
    mut req: Request,
    next: Next,
) -> Response {
    let viewer = req
        .headers()
        .get(&header)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    match viewer {
        Some(name) => {
            req.extensions_mut().insert(Viewer(name));
            next.run(req).await
        }
        None => (StatusCode::UNAUTHORIZED, "not signed in\n").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn today_follows_the_configured_zone() {
        // 2026-03-01 10:30 UTC is still 28 February west of UTC-10:30 and
        // already 2 March east of UTC+13:30.
        let now: Timestamp = "2026-03-01T10:30:00Z".parse().unwrap();
        let day =
            |zone: &str| clock_at(now, &TimeZone::get(zone).unwrap(), DayOfWeek::Monday).today;
        assert_eq!(day("UTC"), LocalDate::from_ymd(2026, 3, 1));
        assert_eq!(day("Pacific/Pago_Pago"), LocalDate::from_ymd(2026, 2, 28));
        assert_eq!(day("Pacific/Kiritimati"), LocalDate::from_ymd(2026, 3, 2));
        let c = clock_at(now, &TimeZone::UTC, DayOfWeek::Saturday);
        assert_eq!(c.first_weekday, DayOfWeek::Saturday);
    }

    #[tokio::test]
    async fn forward_auth_hands_the_viewer_to_the_dashboard() {
        use axum::routing::get;
        use axum::{Extension, Router};
        let app = Router::new()
            .route(
                "/",
                get(|Extension(Viewer(name)): Extension<Viewer>| async move { name }),
            )
            .layer(axum::middleware::from_fn_with_state(
                HeaderName::from_static("x-user"),
                forward_auth,
            ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let http = reqwest::Client::new();
        let resp = http
            .get(&url)
            .header("x-user", " alice ")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.text().await.unwrap(), "alice");
        let resp = http.get(&url).send().await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn dst_transition_day() {
        // Jerusalem springs forward on Friday 2026-03-27 at 02:00.
        let tz = TimeZone::get("Asia/Jerusalem").unwrap();
        let before: Timestamp = "2026-03-26T21:59:59Z".parse().unwrap(); // 23:59:59 IST
        let after: Timestamp = "2026-03-26T22:00:00Z".parse().unwrap(); // 00:00 IST
        assert_eq!(
            clock_at(before, &tz, DayOfWeek::Sunday).today,
            LocalDate::from_ymd(2026, 3, 26)
        );
        assert_eq!(
            clock_at(after, &tz, DayOfWeek::Sunday).today,
            LocalDate::from_ymd(2026, 3, 27)
        );
    }
}
