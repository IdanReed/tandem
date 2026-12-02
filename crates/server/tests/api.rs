//! In-process server + in-process dev-oidc + reqwest.

use std::time::Duration;

use habits_dev_oidc::{Alg, SigningKey, TokenSpec};
use habits_domain::{Entry, LocalDate};
use habits_server::Config;
use habits_sync::{API_VERSION, Change, HabitField, Hlc, SyncRequest, SyncResponse};
use reqwest::StatusCode;
use serde_json::{Value, json};

struct Env {
    oidc: habits_dev_oidc::Running,
    server: habits_server::Running,
    http: reqwest::Client,
    _dir: tempfile::TempDir,
}

async fn env() -> Env {
    env_with(Alg::RS256, |_| {}).await
}

async fn env_with(alg: Alg, tweak: impl FnOnce(&mut Config)) -> Env {
    let oidc = habits_dev_oidc::spawn(alg).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("server.db");
    let issuer = oidc.url().to_owned();
    let audience = oidc.issuer.audience().to_owned();
    let mut config = Config::from_lookup(|k| match k {
        "HABITS_OIDC_ISSUER" => Some(issuer.clone()),
        "HABITS_OIDC_AUDIENCE" => Some(audience.clone()),
        "HABITS_LISTEN" => Some("127.0.0.1:0".into()),
        "HABITS_DB" => Some(db.to_string_lossy().into_owned()),
        "HABITS_JWKS_REFRESH_COOLDOWN_SECS" => Some("0".into()),
        _ => None,
    })
    .unwrap();
    tweak(&mut config);
    let server = habits_server::start(config).await.unwrap();
    Env {
        oidc,
        server,
        http: reqwest::Client::new(),
        _dir: dir,
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn now_secs() -> i64 {
    now_ms() / 1000
}

fn hlc() -> Hlc {
    Hlc {
        wall_ms: now_ms(),
        counter: 0,
        node: 7,
    }
}

fn rename(habit: &str, name: &str) -> Change {
    Change::Habit {
        habit: habit.into(),
        field: HabitField::Name(name.into()),
        hlc: hlc(),
    }
}

fn request(cursor: u64, changes: Vec<Change>) -> Value {
    serde_json::to_value(SyncRequest {
        api_version: API_VERSION,
        node: 7,
        cursor,
        changes,
        server_id: String::new(),
    })
    .unwrap()
}

impl Env {
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.server.base_url())
    }

    fn token(&self, sub: &str) -> String {
        self.oidc.issuer.token(sub)
    }

    async fn post(&self, auth: Option<&str>, body: impl Into<reqwest::Body>) -> reqwest::Response {
        let mut req = self
            .http
            .post(self.url("/api/v1/sync"))
            .header("content-type", "application/json")
            .body(body);
        if let Some(auth) = auth {
            req = req.header("authorization", auth);
        }
        req.send().await.unwrap()
    }

    async fn sync(&self, token: &str, body: &Value) -> reqwest::Response {
        self.post(Some(&format!("Bearer {token}")), body.to_string())
            .await
    }

    async fn sync_ok(&self, token: &str, body: &Value) -> SyncResponse {
        let resp = self.sync(token, body).await;
        let status = resp.status();
        let text = resp.text().await.unwrap();
        assert_eq!(status, StatusCode::OK, "{text}");
        serde_json::from_str(&text).unwrap()
    }

    /// Asserts a 401 whose message mentions `why`.
    async fn assert_rejected(&self, token: &str, why: &str) {
        let resp = self.sync(token, &request(0, vec![])).await;
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        assert!(resp.headers().contains_key("www-authenticate"));
        let body: Value = resp.json().await.unwrap();
        assert_eq!(body["error"], "unauthorized");
        let msg = body["message"].as_str().unwrap();
        assert!(msg.contains(why), "expected {why:?} in {msg:?}");
    }
}

#[tokio::test]
async fn healthz_needs_no_auth_and_the_healthcheck_command_agrees() {
    let env = env().await;
    let resp = env.http.get(env.url("/healthz")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.text().await.unwrap(), "ok\n");
    let addr = env.server.addr;
    tokio::task::spawn_blocking(move || habits_server::healthcheck(addr))
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn healthcheck_fails_when_nothing_listens() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    assert!(
        tokio::task::spawn_blocking(move || habits_server::healthcheck(addr))
            .await
            .unwrap()
            .is_err()
    );
}

#[tokio::test]
async fn valid_token_syncs_and_registers_the_user() {
    let env = env().await;
    let token = env.oidc.issuer.mint(
        &TokenSpec::new("sub-alice")
            .username("alice")
            .email("alice@example.com"),
    );
    let change = rename("aa", "Meditate");
    let resp = env.sync_ok(&token, &request(0, vec![change.clone()])).await;
    assert_eq!(resp.cursor, 1);
    assert_eq!(resp.changes, vec![change]);

    let again = env.sync_ok(&token, &request(resp.cursor, vec![])).await;
    assert_eq!(again.cursor, 1);
    assert!(again.changes.is_empty());

    let users = env.server.store.users().unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].sub, "sub-alice");
    assert_eq!(users[0].username, "alice");
    assert_eq!(users[0].email, "alice@example.com");

    // A renamed account is refreshed on the next sync, not duplicated.
    let token = env
        .oidc
        .issuer
        .mint(&TokenSpec::new("sub-alice").username("alice2"));
    env.sync_ok(&token, &request(1, vec![])).await;
    let users = env.server.store.users().unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].username, "alice2");
}

#[tokio::test]
async fn missing_or_malformed_credentials_are_401() {
    let env = env().await;
    for auth in [
        None,
        Some("Basic YTpi"),
        Some("Bearer"),
        Some("Bearer not.a.jwt"),
    ] {
        let resp = env.post(auth, request(0, vec![]).to_string()).await;
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{auth:?}");
        assert!(resp.headers().contains_key("www-authenticate"));
    }
    // The forward-auth header grants nothing on the API.
    let resp = env
        .http
        .post(env.url("/api/v1/sync"))
        .header("X-Authentik-Username", "alice")
        .body(request(0, vec![]).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    assert!(env.server.store.users().unwrap().is_empty());
}

#[tokio::test]
async fn claims_are_checked() {
    let env = env().await;
    let issuer = &env.oidc.issuer;
    env.assert_rejected(
        &issuer.mint(&TokenSpec::new("a").audience("other-app")),
        "audience",
    )
    .await;
    env.assert_rejected(
        &issuer.mint(&TokenSpec::new("a").issuer("https://evil.example/application/o/tandem/")),
        "issuer",
    )
    .await;
    env.assert_rejected(
        &issuer.mint(
            &TokenSpec::new("a")
                .issued_at(now_secs() - 3600)
                .ttl_secs(300),
        ),
        "expired",
    )
    .await;
    env.assert_rejected(
        &issuer.mint(&TokenSpec::new("a").set("nbf", json!(now_secs() + 3600))),
        "not yet valid",
    )
    .await;
    env.assert_rejected(&issuer.mint(&TokenSpec::new("a").remove("sub")), "sub")
        .await;
    env.assert_rejected(&issuer.mint(&TokenSpec::new("a").remove("exp")), "exp")
        .await;
    env.assert_rejected(&issuer.mint(&TokenSpec::new("")), "sub")
        .await;
    // Within the leeway an expired token still passes (clock skew).
    let token = issuer.mint(
        &TokenSpec::new("a")
            .issued_at(now_secs() - 310)
            .ttl_secs(300),
    );
    env.sync_ok(&token, &request(0, vec![])).await;
    // `aud` as an array containing the client id is fine.
    let token = issuer.mint(&TokenSpec::new("a").set("aud", json!(["x", "tandem"])));
    env.sync_ok(&token, &request(0, vec![])).await;
}

/// Authentik signs the ID token with the same key, `iss` and `aud` as the
/// access token; only the access token has `azp`, `uid` and `scope`.
#[tokio::test]
async fn id_tokens_are_not_bearer_tokens() {
    let env = env().await;
    let issuer = &env.oidc.issuer;
    let spec = TokenSpec::new("a").username("alice");
    let id_token = issuer.current_key().sign(&issuer.id_token_claims(&spec));
    env.assert_rejected(&id_token, "not an access token").await;
    env.assert_rejected(&issuer.mint(&spec.clone().remove("azp")), "no azp")
        .await;
    env.assert_rejected(&issuer.mint(&spec.clone().remove("scope")), "no scope")
        .await;
    env.assert_rejected(
        &issuer.mint(&spec.clone().set("scope", Value::Null)),
        "no scope",
    )
    .await;
    // Issued to another client that also lists this one in `aud`.
    env.assert_rejected(
        &issuer.mint(&spec.clone().set("azp", json!("other-app"))),
        "another client",
    )
    .await;
    assert!(env.server.store.users().unwrap().is_empty());

    // `uid` is not required, and an empty scope is still a scope.
    env.sync_ok(
        &issuer.mint(&spec.clone().remove("uid")),
        &request(0, vec![]),
    )
    .await;
    env.sync_ok(&issuer.mint(&spec.clone().scope("")), &request(0, vec![]))
        .await;
}

#[tokio::test]
async fn forged_signatures_are_401() {
    let env = env().await;
    let issuer = &env.oidc.issuer;
    let published = issuer.current_key();
    let claims = issuer.claims(&TokenSpec::new("mallory"));

    // A different key claiming the published kid.
    let forger = SigningKey::generate(Alg::RS256)
        .unwrap()
        .with_kid(published.kid());
    env.assert_rejected(&forger.sign(&claims), "signature")
        .await;

    // A valid token with its payload swapped.
    let good = issuer.token("alice");
    let other = issuer.token("mallory");
    let parts: Vec<&str> = good.split('.').collect();
    let evil: Vec<&str> = other.split('.').collect();
    let tampered = format!("{}.{}.{}", parts[0], evil[1], parts[2]);
    env.assert_rejected(&tampered, "signature").await;

    // alg=none.
    let none = habits_dev_oidc::unsigned_token(
        &json!({ "alg": "none", "typ": "JWT", "kid": published.kid() }),
        &claims,
    );
    env.assert_rejected(&none, "").await;

    // HS256 keyed with the public JWK (algorithm confusion).
    let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256);
    header.kid = Some(published.kid().to_owned());
    let secret = published.jwk().to_string();
    let hs = jsonwebtoken::encode(
        &header,
        &claims,
        &jsonwebtoken::EncodingKey::from_secret(secret.as_bytes()).unwrap(),
    )
    .unwrap();
    env.assert_rejected(&hs, "not accepted").await;

    // An ES256 token claiming the RSA key's kid.
    let es = SigningKey::generate(Alg::ES256)
        .unwrap()
        .with_kid(published.kid());
    env.assert_rejected(&es.sign(&claims), "unknown signing key")
        .await;

    assert!(env.server.store.users().unwrap().is_empty());
}

#[tokio::test]
async fn unknown_kid_triggers_a_jwks_refresh() {
    let env = env().await;
    let issuer = &env.oidc.issuer;
    env.sync_ok(&issuer.token("alice"), &request(0, vec![]))
        .await;
    assert_eq!(issuer.jwks_fetches(), 1);
    assert_eq!(
        issuer.discovery_fetches(),
        1,
        "jwks_uri came from discovery"
    );

    // Cached: no refetch for the same key.
    env.sync_ok(&issuer.token("alice"), &request(0, vec![]))
        .await;
    assert_eq!(issuer.jwks_fetches(), 1);

    // Authentik rotates its signing key: new kid, refetch, accepted.
    issuer.rotate(SigningKey::generate(Alg::RS256).unwrap());
    env.sync_ok(&issuer.token("alice"), &request(0, vec![]))
        .await;
    assert_eq!(issuer.jwks_fetches(), 2);
    assert_eq!(issuer.discovery_fetches(), 1, "jwks_uri is remembered");

    // A kid that is not published even after refetching is rejected.
    let stranger = SigningKey::generate(Alg::RS256).unwrap();
    env.assert_rejected(
        &issuer.sign_unpublished(&stranger, &TokenSpec::new("alice")),
        "unknown signing key",
    )
    .await;
    assert_eq!(issuer.jwks_fetches(), 3);
}

#[tokio::test]
async fn refetches_are_rate_limited() {
    let env = env_with(Alg::RS256, |c| {
        c.oidc.refresh_cooldown = Duration::from_secs(3600);
    })
    .await;
    let issuer = &env.oidc.issuer;
    env.sync_ok(&issuer.token("alice"), &request(0, vec![]))
        .await;
    let next = SigningKey::generate(Alg::RS256).unwrap();
    for _ in 0..5 {
        env.assert_rejected(
            &issuer.sign_unpublished(&next, &TokenSpec::new("alice")),
            "unknown signing key",
        )
        .await;
    }
    assert_eq!(
        issuer.jwks_fetches(),
        1,
        "random kids must not hammer the IdP"
    );
}

#[tokio::test]
async fn configured_jwks_url_skips_discovery() {
    let mut jwks = None;
    let env = env_with(Alg::ES256, |c| {
        jwks = Some(format!("{}jwks/", c.oidc.issuer));
        c.oidc.jwks_url = jwks.clone();
    })
    .await;
    let issuer = &env.oidc.issuer;
    env.sync_ok(&issuer.token("alice"), &request(0, vec![]))
        .await;
    assert_eq!(issuer.discovery_fetches(), 0);
    assert_eq!(issuer.jwks_fetches(), 1);
}

#[tokio::test]
async fn es256_issuer_is_accepted() {
    let env = env_with(Alg::ES256, |_| {}).await;
    let resp = env
        .sync_ok(
            &env.oidc.issuer.token("alice"),
            &request(0, vec![rename("aa", "x")]),
        )
        .await;
    assert_eq!(resp.cursor, 1);
}

#[tokio::test]
async fn unreachable_idp_is_503_until_keys_are_known() {
    // Nothing listens at the issuer: no keys can be fetched.
    let env = env_with(Alg::RS256, |c| {
        c.oidc.issuer = "http://127.0.0.1:9/application/o/tandem/".into();
    })
    .await;
    let token = env
        .oidc
        .issuer
        .mint(&TokenSpec::new("alice").issuer("http://127.0.0.1:9/application/o/tandem/"));
    let resp = env.sync(&token, &request(0, vec![])).await;
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["error"], "auth_unavailable");
}

#[tokio::test]
async fn cached_keys_survive_an_idp_outage() {
    let env = env_with(Alg::RS256, |c| {
        c.oidc.jwks_ttl = Duration::ZERO; // every request wants a refetch
    })
    .await;
    let issuer = env.oidc.issuer.clone();
    env.sync_ok(&issuer.token("alice"), &request(0, vec![]))
        .await;
    let Env {
        oidc, server, http, ..
    } = env;
    drop(oidc); // the IdP goes away
    tokio::time::sleep(Duration::from_millis(50)).await;
    let resp = http
        .post(format!("{}/api/v1/sync", server.base_url()))
        .bearer_auth(issuer.token("alice"))
        .body(request(0, vec![]).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "{}",
        resp.text().await.unwrap()
    );
}

#[tokio::test]
async fn oversized_body_is_413() {
    let env = env_with(Alg::RS256, |c| c.max_body_bytes = 2048).await;
    let token = env.token("alice");
    let big = request(0, vec![rename("aa", &"x".repeat(4096))]);
    let resp = env.sync(&token, &big).await;
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let small = request(0, vec![rename("aa", "x")]);
    env.sync_ok(&token, &small).await;
}

#[tokio::test]
async fn api_version_and_body_shape_are_checked() {
    let env = env().await;
    let token = env.token("alice");
    let bad = |body: Value| {
        let env = &env;
        let token = token.clone();
        async move {
            let resp = env.sync(&token, &body).await;
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{body}");
            resp.json::<Value>().await.unwrap()["error"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let mut v2 = request(0, vec![]);
    v2["api_version"] = json!(2);
    v2["changes"] = json!("a future shape");
    assert_eq!(bad(v2).await, "unsupported_api_version");
    assert_eq!(
        bad(json!({ "node": 1, "cursor": 0, "changes": [] })).await,
        "invalid_body"
    );
    assert_eq!(bad(json!([1, 2])).await, "invalid_body");
    let mut broken = request(0, vec![]);
    broken["changes"] = json!([{ "kind": "nope" }]);
    assert_eq!(bad(broken).await, "invalid_body");
    let resp = env
        .post(Some(&format!("Bearer {token}")), "{not json")
        .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert!(
        env.server.store.users().unwrap().is_empty(),
        "nothing applied"
    );
}

#[tokio::test]
async fn invalid_changes_reject_the_whole_request() {
    let env = env().await;
    let token = env.token("alice");
    let entry = |day: i32, hlc: Hlc| Change::EntryValue {
        habit: "aa".into(),
        day: LocalDate(day),
        value: Entry::YES_MANUAL,
        hlc,
    };
    let today = LocalDate::from_ymd(2026, 12, 1).0;
    let cases: Vec<(&str, Change)> = vec![
        (
            "far-past day",
            entry(LocalDate::from_ymd(1850, 1, 1).0, hlc()),
        ),
        (
            "far-future day",
            entry(LocalDate::from_ymd(2300, 1, 1).0, hlc()),
        ),
        (
            "HLC two days ahead",
            entry(
                today,
                Hlc {
                    wall_ms: now_ms() + 2 * 24 * 3600 * 1000,
                    ..hlc()
                },
            ),
        ),
        (
            "bad order key",
            Change::Habit {
                habit: "aa".into(),
                field: HabitField::OrderKey("V0".into()),
                hlc: hlc(),
            },
        ),
        (
            "oversized name",
            rename("aa", &"x".repeat(habits_sync::MAX_TEXT_LEN + 1)),
        ),
        (
            "oversized notes",
            Change::EntryNotes {
                habit: "aa".into(),
                day: LocalDate(today),
                notes: "n".repeat(habits_sync::MAX_TEXT_LEN + 1),
                hlc: hlc(),
            },
        ),
        ("bad uuid", rename("../etc/passwd", "x")),
        ("zero node", entry(today, Hlc { node: 0, ..hlc() })),
    ];
    for (what, invalid) in cases {
        let body = request(0, vec![rename("aa", "valid"), invalid]);
        let resp = env.sync(&token, &body).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{what}");
        let err: Value = resp.json().await.unwrap();
        assert_eq!(err["error"], "invalid_change", "{what}");
        assert!(
            err["message"].as_str().unwrap().starts_with("change 1:"),
            "{what}: {err}"
        );
    }
    // Nothing was applied, not even the valid change before the bad one.
    let resp = env.sync_ok(&token, &request(0, vec![])).await;
    assert_eq!(resp.cursor, 0);
    assert!(resp.changes.is_empty());
}

#[tokio::test]
async fn users_never_see_each_others_data() {
    let env = env().await;
    let alice = env.token("alice");
    let bob = env.token("bob");
    let a = rename("same-uuid", "alice's");
    env.sync_ok(&alice, &request(0, vec![a.clone()])).await;
    let b = env.sync_ok(&bob, &request(0, vec![])).await;
    assert!(b.changes.is_empty(), "bob saw {:?}", b.changes);
    assert_eq!(b.cursor, 0);
    let b_change = rename("same-uuid", "bob's");
    let b = env.sync_ok(&bob, &request(0, vec![b_change.clone()])).await;
    assert_eq!(b.changes, vec![b_change]);
    let a_resp = env.sync_ok(&alice, &request(0, vec![])).await;
    assert_eq!(a_resp.changes, vec![a]);
}

#[tokio::test]
async fn dashboard_requires_forward_auth() {
    let env = env().await;
    for path in [
        "/",
        "/u/1/h/0123abcd",
        "/u/1/h/0123abcd/score",
        "/static/app.css",
    ] {
        let resp = env.http.get(env.url(path)).send().await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{path}");
        let resp = env
            .http
            .get(env.url(path))
            .header("X-Authentik-Username", "  ")
            .send()
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "{path} blank viewer"
        );
        let resp = env
            .http
            .get(env.url(path))
            .header("X-Authentik-Username", "alice")
            .send()
            .await
            .unwrap();
        assert_ne!(resp.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
    // A bearer token is not a dashboard login.
    let resp = env
        .http
        .get(env.url("/"))
        .bearer_auth(env.token("alice"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn synced_habits_show_on_the_dashboard() {
    let env = env().await;
    let token = env
        .oidc
        .issuer
        .mint(&TokenSpec::new("sub-a").username("alice"));
    env.sync_ok(
        &token,
        &request(0, vec![rename("0123abcd", "Meditate daily")]),
    )
    .await;
    let bob = env
        .oidc
        .issuer
        .mint(&TokenSpec::new("sub-b").username("bob"));
    env.sync_ok(&bob, &request(0, vec![rename("0123abcd", "Bob's run")]))
        .await;
    let resp = env
        .http
        .get(env.url("/"))
        .header("X-Authentik-Username", "alice")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let html = resp.text().await.unwrap();
    for text in ["alice", "Meditate daily", "bob", "Bob&#39;s run"] {
        assert!(
            html.contains(text) || html.contains(&text.replace("&#39;", "'")),
            "{text} missing from the overview"
        );
    }
    // Users are addressed by (unique) username in dashboard URLs.
    let resp = env
        .http
        .get(env.url("/u/alice/h/0123abcd"))
        .header("X-Authentik-Username", "bob")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.text().await.unwrap().contains("Meditate daily"));
    let css = env
        .http
        .get(env.url("/static/app.css"))
        .header("X-Authentik-Username", "bob")
        .send()
        .await
        .unwrap();
    assert_eq!(css.status(), StatusCode::OK);
}

#[tokio::test]
async fn forward_auth_header_name_is_configurable() {
    let env = env_with(Alg::ES256, |c| {
        c.forward_auth_header = axum::http::HeaderName::from_static("x-remote-user");
    })
    .await;
    let get = |header: &'static str| env.http.get(env.url("/")).header(header, "alice").send();
    assert_eq!(
        get("X-Authentik-Username").await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_ne!(
        get("X-Remote-User").await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

/// Outside `/api` and `/healthz`, forward-auth comes first, even for paths
/// that don't exist: anonymous requests learn nothing about which do.
#[tokio::test]
async fn unknown_paths_need_a_viewer_before_they_404() {
    let env = env().await;
    for path in [
        "/nope",
        "/u/alice",
        "/u/alice/h",
        "/static/nope.css",
        "/healthz/x",
        "/robots.txt",
    ] {
        let anonymous = env.http.get(env.url(path)).send().await.unwrap();
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED, "{path}");
        let viewer = env
            .http
            .get(env.url(path))
            .header("X-Authentik-Username", "alice")
            .send()
            .await
            .unwrap();
        assert_eq!(viewer.status(), StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn unknown_api_route_is_a_json_404() {
    let env = env().await;
    let resp = env.http.get(env.url("/api/v2/sync")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["error"], "not_found");
}
