//! Configuration from the environment (see `docs/server.md`).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use axum::http::HeaderName;
use habits_domain::DayOfWeek;
use jiff::tz::TimeZone;

pub const DEFAULT_DB: &str = "/data/habits.db";
pub const DEFAULT_LISTEN: &str = "0.0.0.0:8080";
pub const DEFAULT_FORWARD_AUTH_HEADER: &str = "X-Authentik-Username";
pub const DEFAULT_MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

/// OIDC bearer-token validation.
#[derive(Clone, Debug)]
pub struct OidcConfig {
    /// Exact `iss` value, e.g. `https://auth.idanreed.com/application/o/habits/`.
    pub issuer: String,
    /// Client id that must appear in `aud`.
    pub audience: String,
    /// JWKS location; discovered from `<issuer>/.well-known/openid-configuration` when unset.
    pub jwks_url: Option<String>,
    /// Clock skew tolerated on `exp`/`nbf`.
    pub leeway: Duration,
    /// Minimum time between JWKS refetches triggered by an unknown `kid`.
    pub refresh_cooldown: Duration,
    /// Cached keys are refetched (lazily) after this long.
    pub jwks_ttl: Duration,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub db_path: PathBuf,
    pub listen: SocketAddr,
    pub oidc: OidcConfig,
    /// Zone whose calendar date is the dashboard's "today".
    pub time_zone: TimeZone,
    pub first_weekday: DayOfWeek,
    /// Header set by Caddy forward-auth with the signed-in username.
    pub forward_auth_header: HeaderName,
    /// Largest accepted `/api` request body.
    pub max_body_bytes: usize,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{var}: {message}")]
pub struct ConfigError {
    pub var: &'static str,
    pub message: String,
}

fn bad(var: &'static str, message: impl Into<String>) -> ConfigError {
    ConfigError {
        var,
        message: message.into(),
    }
}

impl Config {
    pub fn from_env() -> Result<Config, ConfigError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// Reads every setting through `get` (testable without touching the
    /// process environment). Empty values count as unset.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Config, ConfigError> {
        let var = |k: &str| {
            get(k)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let required = |k: &'static str| var(k).ok_or_else(|| bad(k, "required"));
        let secs = |k: &'static str, default: u64| -> Result<Duration, ConfigError> {
            match var(k) {
                None => Ok(Duration::from_secs(default)),
                Some(v) => v
                    .parse()
                    .map(Duration::from_secs)
                    .map_err(|_| bad(k, format!("not a number of seconds: {v:?}"))),
            }
        };

        let listen = var("HABITS_LISTEN").unwrap_or_else(|| DEFAULT_LISTEN.to_owned());
        let listen = listen
            .parse()
            .map_err(|_| bad("HABITS_LISTEN", format!("not a socket address: {listen:?}")))?;

        let tz_name = var("HABITS_TZ")
            .or_else(|| var("TZ"))
            .unwrap_or_else(|| "UTC".to_owned());
        let time_zone = TimeZone::get(&tz_name)
            .map_err(|e| bad("HABITS_TZ", format!("unknown time zone {tz_name:?}: {e}")))?;

        let first_weekday = match var("HABITS_FIRST_WEEKDAY") {
            None => DayOfWeek::Sunday,
            Some(v) => parse_weekday(&v).ok_or_else(|| {
                bad(
                    "HABITS_FIRST_WEEKDAY",
                    format!("expected a weekday name or 1-7 (1 = Sunday), got {v:?}"),
                )
            })?,
        };

        let header = var("HABITS_FORWARD_AUTH_HEADER")
            .unwrap_or_else(|| DEFAULT_FORWARD_AUTH_HEADER.to_owned());
        let forward_auth_header = HeaderName::try_from(header.as_str()).map_err(|_| {
            bad(
                "HABITS_FORWARD_AUTH_HEADER",
                format!("not a header name: {header:?}"),
            )
        })?;

        let max_body_bytes =
            match var("HABITS_MAX_BODY_BYTES") {
                None => DEFAULT_MAX_BODY_BYTES,
                Some(v) => v.parse().ok().filter(|n| *n > 0).ok_or_else(|| {
                    bad("HABITS_MAX_BODY_BYTES", format!("not a byte count: {v:?}"))
                })?,
            };

        Ok(Config {
            db_path: var("HABITS_DB")
                .unwrap_or_else(|| DEFAULT_DB.to_owned())
                .into(),
            listen,
            oidc: OidcConfig {
                issuer: required("HABITS_OIDC_ISSUER")?,
                audience: required("HABITS_OIDC_AUDIENCE")?,
                jwks_url: var("HABITS_OIDC_JWKS_URL"),
                leeway: secs("HABITS_JWT_LEEWAY_SECS", 60)?,
                refresh_cooldown: secs("HABITS_JWKS_REFRESH_COOLDOWN_SECS", 30)?,
                jwks_ttl: secs("HABITS_JWKS_TTL_SECS", 3600)?,
            },
            time_zone,
            first_weekday,
            forward_auth_header,
            max_body_bytes,
        })
    }
}

/// `sunday`/`sun`/… (any case) or upstream's calendar integer (1 = Sunday … 7 = Saturday).
pub fn parse_weekday(v: &str) -> Option<DayOfWeek> {
    if let Ok(n) = v.parse::<i32>() {
        return DayOfWeek::from_calendar_int(n);
    }
    const NAMES: [&str; 7] = [
        "sunday",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
    ];
    let v = v.to_ascii_lowercase();
    if v.len() < 3 {
        return None;
    }
    NAMES
        .iter()
        .position(|name| name.starts_with(&v))
        .map(|i| DayOfWeek::ALL[i])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |k| map.get(k).cloned()
    }

    const MIN: &[(&str, &str)] = &[
        (
            "HABITS_OIDC_ISSUER",
            "https://auth.example/application/o/habits/",
        ),
        ("HABITS_OIDC_AUDIENCE", "habits"),
    ];

    #[test]
    fn defaults() {
        let c = Config::from_lookup(lookup(MIN)).unwrap();
        assert_eq!(c.db_path, PathBuf::from(DEFAULT_DB));
        assert_eq!(c.listen, DEFAULT_LISTEN.parse().unwrap());
        assert_eq!(c.oidc.jwks_url, None);
        assert_eq!(c.oidc.leeway, Duration::from_secs(60));
        assert_eq!(c.time_zone, TimeZone::UTC);
        assert_eq!(c.first_weekday, DayOfWeek::Sunday);
        assert_eq!(c.forward_auth_header, "x-authentik-username");
        assert_eq!(c.max_body_bytes, DEFAULT_MAX_BODY_BYTES);
    }

    #[test]
    fn everything_set() {
        let mut pairs = MIN.to_vec();
        pairs.extend([
            ("HABITS_DB", "/tmp/h.db"),
            ("HABITS_LISTEN", "127.0.0.1:10310"),
            (
                "HABITS_OIDC_JWKS_URL",
                "https://auth.example/application/o/habits/jwks/",
            ),
            ("HABITS_TZ", "Asia/Jerusalem"),
            ("HABITS_FIRST_WEEKDAY", "Mon"),
            ("HABITS_FORWARD_AUTH_HEADER", "X-Forwarded-User"),
            ("HABITS_MAX_BODY_BYTES", "1024"),
            ("HABITS_JWT_LEEWAY_SECS", "5"),
            ("HABITS_JWKS_REFRESH_COOLDOWN_SECS", "0"),
            ("HABITS_JWKS_TTL_SECS", "60"),
        ]);
        let c = Config::from_lookup(lookup(&pairs)).unwrap();
        assert_eq!(c.db_path, PathBuf::from("/tmp/h.db"));
        assert_eq!(c.listen.port(), 10310);
        assert_eq!(c.time_zone.iana_name(), Some("Asia/Jerusalem"));
        assert_eq!(c.first_weekday, DayOfWeek::Monday);
        assert_eq!(c.forward_auth_header, "x-forwarded-user");
        assert_eq!(c.max_body_bytes, 1024);
        assert_eq!(c.oidc.leeway, Duration::from_secs(5));
        assert_eq!(c.oidc.refresh_cooldown, Duration::ZERO);
        assert_eq!(c.oidc.jwks_ttl, Duration::from_secs(60));
    }

    #[test]
    fn tz_falls_back_to_tz_variable() {
        let mut pairs = MIN.to_vec();
        pairs.push(("TZ", "America/New_York"));
        let c = Config::from_lookup(lookup(&pairs)).unwrap();
        assert_eq!(c.time_zone.iana_name(), Some("America/New_York"));
    }

    #[test]
    fn errors_name_the_variable() {
        let err = |pairs: &[(&str, &str)]| Config::from_lookup(lookup(pairs)).unwrap_err().var;
        assert_eq!(err(&[]), "HABITS_OIDC_ISSUER");
        assert_eq!(err(&MIN[..1]), "HABITS_OIDC_AUDIENCE");
        for (var, value) in [
            ("HABITS_LISTEN", "nope"),
            ("HABITS_TZ", "Mars/Olympus_Mons"),
            ("HABITS_FIRST_WEEKDAY", "8"),
            ("HABITS_FORWARD_AUTH_HEADER", "bad header"),
            ("HABITS_MAX_BODY_BYTES", "0"),
            ("HABITS_JWT_LEEWAY_SECS", "-1"),
        ] {
            let mut pairs = MIN.to_vec();
            pairs.push((var, value));
            assert_eq!(err(&pairs), var);
        }
    }

    #[test]
    fn weekday_forms() {
        assert_eq!(parse_weekday("1"), Some(DayOfWeek::Sunday));
        assert_eq!(parse_weekday("7"), Some(DayOfWeek::Saturday));
        assert_eq!(parse_weekday("SATURDAY"), Some(DayOfWeek::Saturday));
        assert_eq!(parse_weekday("thu"), Some(DayOfWeek::Thursday));
        assert_eq!(parse_weekday("t"), None);
        assert_eq!(parse_weekday("0"), None);
    }
}
