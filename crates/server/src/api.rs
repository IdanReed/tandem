//! `POST /api/v1/sync` (ADR 0004 "Protocol" and "Validation").

use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use habits_store::ServerStore;
use habits_sync::{API_VERSION, SyncRequest, SyncResponse};
use serde::Deserialize;
use serde_json::json;

use crate::auth::{AuthError, Identity, Verifier, bearer};

#[derive(Clone)]
pub struct ApiState {
    pub store: Arc<ServerStore>,
    pub verifier: Arc<Verifier>,
}

/// A JSON error: `{"error": <code>, "message": <text>}`.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        ApiError {
            status,
            code,
            message: message.into(),
        }
    }

    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "no such endpoint")
    }
}

impl From<AuthError> for ApiError {
    fn from(e: AuthError) -> Self {
        match e {
            AuthError::Unavailable(_) => Self::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "auth_unavailable",
                e.to_string(),
            ),
            AuthError::Missing | AuthError::Invalid(_) => {
                Self::new(StatusCode::UNAUTHORIZED, "unauthorized", e.to_string())
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut resp = (
            self.status,
            Json(json!({ "error": self.code, "message": self.message })),
        )
            .into_response();
        if self.status == StatusCode::UNAUTHORIZED {
            resp.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                HeaderValue::from_static(r#"Bearer realm="tandem", error="invalid_token""#),
            );
        }
        resp
    }
}

/// The caller, authenticated from the bearer token *before* the body is read.
pub struct Authenticated(pub Identity);

impl FromRequestParts<ApiState> for Authenticated {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &ApiState) -> Result<Self, ApiError> {
        let value = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        let token = bearer(value)?;
        let identity = state.verifier.verify(token).await.inspect_err(|e| {
            tracing::info!(error = %e, "rejected bearer token");
        })?;
        Ok(Authenticated(identity))
    }
}

#[derive(Deserialize)]
struct VersionProbe {
    api_version: Option<u32>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after 1970")
        .as_millis() as i64
}

/// Validates and applies one sync request for the authenticated user.
pub async fn sync(
    State(state): State<ApiState>,
    Authenticated(who): Authenticated,
    body: Bytes,
) -> Result<Json<SyncResponse>, ApiError> {
    let bad = |code, msg: String| ApiError::new(StatusCode::BAD_REQUEST, code, msg);
    // Check the version before the shape: a future version may not parse as v1.
    let probe: VersionProbe = serde_json::from_slice(&body)
        .map_err(|e| bad("invalid_body", format!("not a JSON object: {e}")))?;
    match probe.api_version {
        Some(API_VERSION) => {}
        Some(v) => {
            return Err(bad(
                "unsupported_api_version",
                format!("api_version {v} is not supported; this server speaks {API_VERSION}"),
            ));
        }
        None => return Err(bad("invalid_body", "missing api_version".into())),
    }
    let req: SyncRequest = serde_json::from_slice(&body)
        .map_err(|e| bad("invalid_body", format!("not a sync request: {e}")))?;
    let now = now_ms();
    for (i, change) in req.changes.iter().enumerate() {
        change
            .validate(now)
            .map_err(|e| bad("invalid_change", format!("change {i}: {e}")))?;
    }

    let pushed = req.changes.len();
    let store = state.store.clone();
    let sub = who.sub.clone();
    let resp = tokio::task::spawn_blocking(move || {
        let user = store.upsert_user(&who.sub, &who.username, &who.email)?;
        store.sync(user.id, &req)
    })
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "sync task failed");
        ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", "sync failed")
    })?
    .map_err(|e| {
        tracing::error!(error = %e, %sub, "sync failed");
        ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", "sync failed")
    })?;
    tracing::info!(%sub, pushed, pulled = resp.changes.len(), cursor = resp.cursor, "sync");
    Ok(Json(resp))
}
