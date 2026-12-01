//! Devices signed in the way the apps do (Authorization Code + PKCE against
//! dev-oidc), syncing through the real server's JWT validation: an access
//! token expires, the server says 401, the device refreshes and resumes.

use std::time::Duration;

use habits_domain::{Entry, LocalDate};
use habits_testkit::oidc::{OidcError, TokenSet};
use habits_testkit::{SyncError, TestEnv};

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// Sleeps until the server (zero leeway) sees `tokens.access_token` as expired.
async fn until_expired(tokens: &TokenSet) {
    let exp = habits_dev_oidc::unverified_claims(&tokens.access_token).unwrap()["exp"]
        .as_i64()
        .unwrap();
    // Expired once the whole second after `exp` has begun.
    let wait = (exp + 1) * 1000 - now_ms() + 50;
    tokio::time::sleep(Duration::from_millis(wait.max(0) as u64)).await;
}

#[tokio::test]
async fn expired_access_token_is_refreshed_and_sync_resumes() {
    let env = TestEnv::start_with(|c| c.oidc.leeway = Duration::ZERO).await;
    let issuer = &env.oidc.issuer;
    let client = env.native_client().await;

    // Sign in on the phone; the code-flow token is good for the server.
    let login = client.login("alice").await.unwrap();
    assert_eq!(login.expires_in, 300);
    let mut phone = env.device("alice", "phone");
    phone.set_token(login.access_token.clone());
    let run = phone.create_habit("Run");
    phone.sync().await.unwrap();
    let users = env.server.store.users().unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(
        (
            users[0].sub.as_str(),
            users[0].username.as_str(),
            users[0].email.as_str()
        ),
        ("alice", "alice", "alice@example.com"),
        "identity from the code-flow token's claims"
    );

    // The next access token lives one second.
    issuer.set_access_token_ttl(1);
    let short = client.refresh(&login).await.unwrap();
    assert_eq!(short.expires_in, 1);
    assert_ne!(short.refresh_token, login.refresh_token, "rotated");
    phone.set_token(short.access_token.clone());
    until_expired(&short).await;

    // An offline edit, then a sync with the expired token: 401, nothing lost.
    let day = LocalDate::from_ymd(2026, 11, 30);
    phone.toggle(&run, day, Entry::YES_MANUAL);
    match phone.sync().await {
        Err(SyncError::Http { status, body }) => {
            assert_eq!(status, reqwest::StatusCode::UNAUTHORIZED);
            assert!(body.contains("token expired"), "{body}");
        }
        other => panic!("expected a 401, got {other:?}"),
    }
    assert_eq!(phone.outbox_len(), 1, "the edit waits in the outbox");

    // Refresh (rotating again), and the same sync goes through.
    issuer.set_access_token_ttl(300);
    let fresh = client.refresh(&short).await.unwrap();
    assert_ne!(fresh.refresh_token, short.refresh_token);
    phone.set_token(fresh.access_token.clone());
    let report = phone.sync().await.unwrap();
    assert_eq!(report.pushed, 1);
    env.assert_converged("alice", &[&phone]);

    // Rotated-out refresh tokens are dead; the reuse was noticed.
    match client.refresh(&short).await {
        Err(OidcError::Token { error, .. }) => assert_eq!(error, "invalid_grant"),
        other => panic!("expected invalid_grant, got {other:?}"),
    }
    assert_eq!(issuer.refresh_reuse_detected(), 1);

    // A second device signs in on its own and pulls everything.
    let mut tablet = env.device("alice", "tablet");
    tablet.set_token(client.login("alice").await.unwrap().access_token);
    tablet.sync().await.unwrap();
    env.assert_converged("alice", &[&phone, &tablet]);
    assert_eq!(
        tablet.state().entries(&run).get_known()[0].value,
        Entry::YES_MANUAL
    );
}

/// The token response carries an ID token next to the access token, signed
/// by the same key for the same audience. Only the access token syncs.
#[tokio::test]
async fn the_id_token_is_not_a_bearer_token() {
    let env = TestEnv::start().await;
    let client = env.native_client().await;
    let login = client.login("alice").await.unwrap();
    let mut phone = env.device("alice", "phone");
    phone.create_habit("Run");
    for id_token in [
        login.id_token.clone(),
        client.refresh(&login).await.unwrap().id_token,
    ] {
        phone.set_token(id_token);
        match phone.sync().await {
            Err(SyncError::Http { status, body }) => {
                assert_eq!(status, reqwest::StatusCode::UNAUTHORIZED);
                assert!(body.contains("not an access token"), "{body}");
            }
            other => panic!("expected a 401, got {other:?}"),
        }
    }
    assert!(env.server.store.users().unwrap().is_empty());
    phone.set_token(login.access_token.clone());
    phone.sync().await.unwrap();
    env.assert_converged("alice", &[&phone]);
}

#[tokio::test]
async fn refresh_without_rotation_keeps_the_refresh_token() {
    let env = TestEnv::start().await;
    // Authentik's admin-form default: rotate only within an hour of expiry.
    env.oidc
        .issuer
        .configure(|s| s.refresh_token_threshold_secs = 3600);
    let client = env.native_client().await;
    let login = client.login("bob").await.unwrap();
    let mut phone = env.device("bob", "phone");

    let mut tokens = login.clone();
    for _ in 0..3 {
        tokens = client.refresh(&tokens).await.unwrap();
        assert_eq!(
            tokens.refresh_token, login.refresh_token,
            "kept, not rotated"
        );
        assert_ne!(tokens.access_token, login.access_token);
        phone.set_token(tokens.access_token.clone());
        phone.create_habit("Swim");
        phone.sync().await.unwrap();
    }
    env.assert_converged("bob", &[&phone]);
    assert_eq!(env.oidc.issuer.refresh_reuse_detected(), 0);
}
