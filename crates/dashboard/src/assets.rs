//! Static files, embedded in the binary. Pages link them as
//! `/static/<name>?v=<content hash>`; versioned requests are cached for a
//! year, others revalidate with the ETag.

use std::sync::LazyLock;

use axum::extract::{Path, Query};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

pub struct Asset {
    pub name: &'static str,
    pub content_type: &'static str,
    pub bytes: &'static [u8],
    pub hash: String,
}

macro_rules! asset {
    ($name:literal, $ct:literal) => {
        (
            $name,
            $ct,
            include_bytes!(concat!("../static/", $name)).as_slice(),
        )
    };
}

pub const APP_CSS: &str = "app.css";
pub const APP_JS: &str = "app.js";
pub const UPLOT_JS: &str = "vendor/uPlot-1.6.32.iife.min.js";
pub const UPLOT_CSS: &str = "vendor/uPlot-1.6.32.min.css";
pub const HTMX_JS: &str = "vendor/htmx-2.0.11.min.js";

static ASSETS: LazyLock<Vec<Asset>> = LazyLock::new(|| {
    [
        asset!("app.css", "text/css; charset=utf-8"),
        asset!("app.js", "text/javascript; charset=utf-8"),
        asset!("favicon.svg", "image/svg+xml"),
        asset!(
            "vendor/uPlot-1.6.32.iife.min.js",
            "text/javascript; charset=utf-8"
        ),
        asset!("vendor/uPlot-1.6.32.min.css", "text/css; charset=utf-8"),
        asset!(
            "vendor/htmx-2.0.11.min.js",
            "text/javascript; charset=utf-8"
        ),
        asset!("vendor/uPlot.LICENSE", "text/plain; charset=utf-8"),
        asset!("vendor/htmx.LICENSE", "text/plain; charset=utf-8"),
    ]
    .into_iter()
    .map(|(name, content_type, bytes)| Asset {
        name,
        content_type,
        bytes,
        hash: format!("{:016x}", fnv1a(bytes)),
    })
    .collect()
});

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

pub fn get(name: &str) -> Option<&'static Asset> {
    ASSETS.iter().find(|a| a.name == name)
}

/// The versioned URL of an embedded file.
pub fn url(name: &str) -> String {
    let asset = get(name).unwrap_or_else(|| panic!("unknown asset {name}"));
    format!("/static/{}?v={}", asset.name, &asset.hash[..12])
}

#[derive(Deserialize)]
pub struct VersionQuery {
    v: Option<String>,
}

pub async fn serve(
    Path(path): Path<String>,
    Query(query): Query<VersionQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(asset) = get(&path) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let etag = format!("\"{}\"", asset.hash);
    let cache = if query.v.is_some() {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut out = HeaderMap::new();
    out.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    if let Ok(v) = HeaderValue::from_str(&etag) {
        out.insert(header::ETAG, v);
    }
    let matches = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag));
    if matches {
        return (StatusCode::NOT_MODIFIED, out).into_response();
    }
    out.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(asset.content_type),
    );
    out.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    (out, asset.bytes).into_response()
}
