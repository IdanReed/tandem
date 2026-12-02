# dev-oidc

A local stand-in for Authentik (`crates/dev-oidc`, crate `habits-dev-oidc`, binary `dev-oidc`). It publishes Authentik's discovery document and JWKS, signs tokens with Authentik's claims, and runs the login a native app performs: **Authorization Code + PKCE**, then **refresh tokens with rotation**. Only the issuer base URL differs between dev and production: `http://127.0.0.1:10311/application/o/habits/` here, `https://auth.idanreed.com/application/o/habits/` there.

It's used by:
- server tests (`crates/server/tests/api.rs`);
- testkit scenarios (`crates/testkit`);
- the `server-smoke` check and `nix run .#server-dev` (`nix/server.nix`);
- the apps' end-to-end tests (M3/M4).

## Running it

```sh
nix run .#dev-oidc -- serve --port 10311                       # alice is signed in
nix run .#dev-oidc -- serve --port 10311 --user alice:alice@home.lan --user bob --picker
nix run .#dev-oidc -- mint --key /tmp/k.json --sub alice        # a bare access token (needs serve --key /tmp/k.json)
```

`serve` prints the issuer, endpoints, users and lifetimes, and logs every authorization and token request to stderr (`--quiet` turns that off).

| Flag | Default | Meaning |
|---|---|---|
| `--port P` / `--listen ADDR` | `127.0.0.1:10311` | Bind address. `--port` binds loopback. Use `--listen 0.0.0.0:P` for a phone on the LAN. |
| `--issuer URL` | `http://<listen>/application/o/<slug>/` | The advertised issuer: the `iss` claim and the base of every discovery URL. See [Issuer URL](#issuer-url-and-emulator-networking). |
| `--slug` | `habits` | Authentik application slug. |
| `--client-id` | `habits` | Public client id, which ends up in `aud` and `azp`. |
| `--redirect-uri URI` (repeatable) | `com.idanreed.habits:/oauth2redirect` | Exact-match allow-list for `redirect_uri` and `post_logout_redirect_uri`. Giving it replaces the default. |
| `--user USERNAME[:EMAIL[:SUB]]` (repeatable) | `alice` | Users. Email defaults to `USERNAME@example.com` and `sub` to `USERNAME`. The first user is **signed in**. |
| `--picker` | off | Nobody is signed in. A request without `login_hint` gets an HTML user picker. |
| `--access-token-ttl S` | `300` | Lifetime of access and ID tokens, also sent as `expires_in`. Authentik's form pre-fills `minutes=5`. |
| `--refresh-token-ttl S` | `2592000` | Refresh token lifetime (`days=30`). |
| `--refresh-token-threshold S` | `0` | Rotate the refresh token only when it expires within `S`. `0` rotates every time. |
| `--code-ttl S` | `60` | Authorization code lifetime (`minutes=1`). |
| `--key FILE`, `--alg RS256\|ES256` | in-memory RS256 | Signing key. With `--key`, the key is generated if missing and shared with `mint`. |

**In-process (Rust).** `habits_dev_oidc::spawn(Alg::RS256)` serves a fresh issuer on a free port. It has the default settings above, except that nobody is signed in (a `login_hint` signs anyone in). Use `issuer.configure(|s| …)`, `set_access_token_ttl`, `log_in(Some(User::new("alice")))`, `refresh_reuse_detected()` and `active_refresh_tokens()` to steer and observe it.

`habits_testkit::oidc::NativeClient` is the reference client: `login(hint)` and `refresh(&tokens)`, built from `TestEnv::native_client()`.

## Endpoints

These use Authentik's layout. With issuer `I = http://H/application/o/habits/`, the shared endpoints live under its parent `B = http://H/application/o/`.

| Endpoint | Path | Notes |
|---|---|---|
| Discovery | `GET I.well-known/openid-configuration` | Lists every endpoint. `code_challenge_methods_supported: ["S256"]`. |
| JWKS | `GET Ijwks/` | Public keys (`kid`, `alg`, `use: sig`). |
| Authorize | `GET`/`POST Bauthorize/` | See below. |
| Token | `POST Btoken/` | Form-encoded. `client_id` goes in the body (public client) or in HTTP Basic. |
| Revoke | `POST Brevoke/` | RFC 7009. `token=<refresh token>&client_id=…` forgets the token. Always `200`. |
| End session | `GET`/`POST Iend-session/` | No-op. Redirects to an allow-listed `post_logout_redirect_uri` (with `state`). Refresh tokens stay valid, as in Authentik. |
| Userinfo, introspection | `Buserinfo/`, `Bintrospect/` | Advertised (Authentik has them) but **not served**. The ID token carries the same claims. |

### Authorize

Required parameters:
- `client_id`
- `redirect_uri` (allow-listed, exact match; custom schemes allowed)
- `response_type=code`
- `state`
- `code_challenge` + `code_challenge_method=S256`

Optional parameters:
- `scope` (default: all supported scopes; unknown ones are dropped)
- `nonce`
- `login_hint`
- `prompt`

**Who signs in**, with no page and an immediate `302 redirect_uri?code=…&state=…`:
1. `login_hint=<username or sub>` picks that configured user. Any other hint signs in an ad-hoc user (`sub` = username = hint, `<hint>@example.com`).
2. Otherwise the signed-in user (`--user`, `Settings::logged_in`), unless `prompt=login` or `prompt=select_account` is set.
3. Otherwise `prompt=none` gets `error=login_required`, and anything else gets the **user picker** page. It links back with a `login_hint`.

**Errors.** A bad `client_id` or `redirect_uri` gets a `400` HTML page and is never redirected. Every other error goes back to the app as `redirect_uri?error=…&error_description=…&state=…`:
- `unsupported_response_type`
- `invalid_request` (missing `state`, missing or `plain` PKCE, malformed challenge)
- `login_required`

Codes are 32 hex characters, single use and valid for `--code-ttl`.

### Token

**`grant_type=authorization_code`** needs `code`, `redirect_uri` and `code_verifier`:
- the verifier must have 43–128 unreserved characters, and `BASE64URL(SHA256(verifier))` must equal the challenge;
- the `redirect_uri` must be the one used at authorize.

A failed exchange does not consume the code. A successful one does, and reusing the code then fails.

**`grant_type=refresh_token`** needs `refresh_token`, and takes an optional `scope`. That scope must be within the grant and include `offline_access`; the response keeps the grant's scopes.
- The old refresh token is revoked and a new one returned, unless the token is further than `--refresh-token-threshold` from expiry. In that case the response has **no `refresh_token`** and the old one stays valid.
- Presenting a revoked (rotated-out) refresh token is `invalid_grant` and counts as a detected reuse. The newer token stays valid.

Success (`200`, `Cache-Control: no-store`):

```json
{"access_token": "<JWT>", "token_type": "Bearer", "scope": "openid email profile offline_access",
 "expires_in": 300, "id_token": "<JWT>", "refresh_token": "<128 hex>"}
```

`refresh_token` is present only when `offline_access` was granted (and, on refresh, when rotated). Errors are `400 {"error", "error_description"}`:

| `error` | When |
|---|---|
| `invalid_client` | Unknown `client_id`, or a `redirect_uri` that isn't registered at all (Authentik's choice) |
| `invalid_grant` | Missing, unknown, expired or used code; wrong or missing verifier; `redirect_uri` ≠ the authorize one; unknown, expired or rotated-out refresh token |
| `invalid_scope` | Refresh scope beyond the grant, or without `offline_access` |
| `unsupported_grant_type` | Anything but the two grants above |

### Tokens

Both tokens are signed with the current key (header `alg`, `kid`, `typ: JWT`).

| Claim | Access token | ID token |
|---|---|---|
| `iss`, `sub`, `aud` (= client id), `exp`, `iat`, `auth_time`, `acr`, `amr`, `sid` | yes | yes (same values) |
| `email`, `email_verified` | with scope `email` | with scope `email` |
| `name`, `given_name`, `preferred_username`, `nickname`, `groups` | with scope `profile` | with scope `profile` |
| `nonce` | code exchange only | code exchange only |
| `azp`, `uid`, `scope` | yes | no |

`sub`, `auth_time` and `sid` stay the same across refreshes. The server takes identity from `sub`, `preferred_username` and `email`, so **request `openid email profile offline_access`**.

## Issuer URL and emulator networking

The server accepts a token only if `iss` **exactly** equals `HABITS_OIDC_ISSUER`, trailing slash included. The app discovers its endpoints from that same issuer. So the issuer must be one URL that is right for the app, the server and the token at once.

Authentik derives `iss` from the request's host. dev-oidc instead advertises one fixed URL (`--issuer`) and routes by path, whatever `Host` says.

An Android emulator reaches the host's loopback as `10.0.2.2`. There are two working setups.

**A. `adb reverse` (simplest).** The app uses `127.0.0.1` exactly like the host does:

```sh
dev-oidc serve --port 10311
HABITS_OIDC_ISSUER=http://127.0.0.1:10311/application/o/habits/ HABITS_OIDC_AUDIENCE=habits … habits-server
adb reverse tcp:10311 tcp:10311     # issuer
adb reverse tcp:10310 tcp:10310     # sync server
```

In a debug build of the app, set Settings → Sign-in server to `http://127.0.0.1:10311/application/o/habits/` and Settings → Sync server to `http://127.0.0.1:10310` (see [Pointing the app at dev-oidc](#pointing-the-app-at-dev-oidc)).

**B. `10.0.2.2`.** Advertise the emulator's view of the issuer, and tell the server where the JWKS really is. The host can't reach `10.0.2.2`, so the server must not discover the JWKS URL through it:

```sh
dev-oidc serve --port 10311 --issuer http://10.0.2.2:10311/application/o/habits/
HABITS_OIDC_ISSUER=http://10.0.2.2:10311/application/o/habits/ \
HABITS_OIDC_JWKS_URL=http://127.0.0.1:10311/application/o/habits/jwks/ \
HABITS_OIDC_AUDIENCE=habits … habits-server
```

The app uses `http://10.0.2.2:10311/application/o/habits/` and `http://10.0.2.2:10310`.

Other setups:
- **iOS Simulator** shares the Mac's network, so `127.0.0.1` works as in A.
- **Physical phone:** `--listen 0.0.0.0:10311 --issuer http://<lan-ip>:10311/application/o/habits/`, with the server's issuer set to the same URL.

**Forcing expiry.** Use `--access-token-ttl 5` and server `HABITS_JWT_LEEWAY_SECS=0`; the server's default leeway is 60 s. The sync API then answers `401` with `"message": "invalid token: token expired"` and `WWW-Authenticate: Bearer … error="invalid_token"`.

AppAuth treats a token as needing refresh 60 s before it expires, so any TTL ≤ 60 makes every `performActionWithFreshTokens` refresh.

## Driving it from the apps

The login is: discovery → authorize in a browser → custom-scheme redirect → code exchange. That's what [`NativeClient::login`](../crates/testkit/src/oidc.rs) does. Only the browser leg differs on a device.

### Pointing the app at dev-oidc

The issuer and client id are core preferences (`pref_auth_issuer`, `pref_auth_client_id`), defaulting to Authentik's habits application. Every `Auth::SignIn` and token refresh uses the stored values. Only a **debug build** (`PlatformInfo::debug_build`: Android `BuildConfig.DEBUG`, iOS `#if DEBUG`) can change them:

- **Settings → Account → Sign-in server** (`SettingKey::AuthServer`, enabled while signed out) opens `DialogVm::AuthServer`; its Save sends `DialogEvent::AuthServerSaved { issuer, client_id }` (trimmed; a blank field restores the default). Release builds have no such row, and the event does nothing there.
- **Settings → Account → Sync server** (`SettingKey::ServerUrl`) takes an `http://` URL only in a debug build; a release build requires `https://`.

The end-to-end tests set both through these settings. Plain HTTP works only in debug builds, at every layer: the core, the shells' HTTP and auth handlers, Android's network security config and iOS's App Transport Security exception (`docs/core.md`, "Plain HTTP").

### Android (AppAuth)

AppAuth refuses plain HTTP twice: `DefaultConnectionBuilder` rejects non-`https` URLs ("only https connections are permitted"), and ID token validation rejects a non-`https` issuer. Debug builds that talk to dev-oidc therefore need both escape hatches below. Release builds keep the defaults.

```kotlin
// debug source set only
object PlainHttpConnectionBuilder : ConnectionBuilder {
    override fun openConnection(uri: Uri): HttpURLConnection =
        (URL(uri.toString()).openConnection() as HttpURLConnection).apply {
            connectTimeout = 15_000
            readTimeout = 10_000
            instanceFollowRedirects = false
        }
}

val appAuthConfig = AppAuthConfiguration.Builder()
    .setConnectionBuilder(PlainHttpConnectionBuilder)
    .setSkipIssuerHttpsCheck(true)
    .build()
val service = AuthorizationService(context, appAuthConfig)

AuthorizationServiceConfiguration.fetchFromIssuer(
    Uri.parse(signIn.issuer), // AuthOperation.SignIn's: the core's sign-in server
    { config, ex -> /* … */ }, PlainHttpConnectionBuilder,
)
val request = AuthorizationRequest.Builder(
    config, "habits", ResponseTypeValues.CODE, Uri.parse("com.idanreed.habits:/oauth2redirect"),
).setScopes("openid", "email", "profile", "offline_access")
    .setLoginHint(testUser) // e2e only; PKCE S256, state and nonce are AppAuth's defaults
    .build()
```

Other setup:
- **Redirect.** Set `manifestPlaceholders["appAuthRedirectScheme"] = "com.idanreed.habits"`.
- **Cleartext.** Android 9+ blocks cleartext, so add a debug-only `network_security_config.xml` that permits it for `10.0.2.2` and `127.0.0.1`.
- **The browser leg.** With a signed-in user or a `login_hint`, dev-oidc answers the Custom Tab's request with an immediate 302 to `com.idanreed.habits:/oauth2redirect?code=…`, so no UI automation is needed. Headless emulator images may have no Custom Tabs browser, and a browser may refuse to hand a redirect to an app without a user gesture. In either case use the `--picker` page and tap the user with UI Automator. Or run the authorize GET from the test itself (no redirects followed, as `NativeClient` does) and deliver the `Location` to the app's redirect handler, with the code exchange and everything after it running for real.

### iOS (`ASWebAuthenticationSession`)

- Use `callbackURLScheme: "com.idanreed.habits"`, and `prefersEphemeralWebBrowserSession = true` in tests.
- PKCE (`S256`), `state` and `nonce` are the app's job. Then POST the code to the token endpoint.
- Only the debug app has an App Transport Security exception (`NSAllowsLocalNetworking`, from `Support/Habits-Info.debug.plist`), and only debug builds' handlers send plain HTTP (`docs/ios.md`, "Plain HTTP").

### Token handling (the core, PLAN §4)

The shell's `AuthOperation::SignIn` (`crates/core/src/effects.rs`) returns an `AuthSession`, filled in from the flow:
- `token_endpoint` from discovery;
- `access_token` and `refresh_token` from the token response;
- `expires_at_ms` = now + `expires_in` × 1000;
- `username` and `email` from the ID token's `preferred_username` and `email`.

The core's defaults already match dev-oidc's:
- client id `habits`;
- redirect URI `com.idanreed.habits:/oauth2redirect`;
- scopes `openid profile email offline_access`.

Only the issuer differs: set it in a debug build's Settings → Sign-in server ([above](#pointing-the-app-at-dev-oidc)).

The rules dev-oidc enforces and Authentik relies on:
- **Store the new refresh token before using the new access token.** Each successful refresh may revoke the token just used, and a crash in between loses the session.
- **Refresh single-flight.** Two refreshes racing with the same token mean one gets `invalid_grant` (reuse), which forces a re-login.
- **Keep the old refresh token if the response has none.** That happens with Authentik's form default threshold. AppAuth's `AuthState` already does this.
- **Refresh proactively** from `expires_in`, and **on a sync `401`** refresh once and retry. On `invalid_grant` from the token endpoint, sign in again. The outbox survives all of this (ADR 0004).
- **Verify the ID token's `nonce`** after the code exchange. Refresh responses carry no `nonce`.

## Differences from Authentik

| | Authentik | dev-oidc |
|---|---|---|
| PKCE | Optional; `plain` or `S256`; discovery lists both | **Required, `S256` only**; discovery lists `S256` |
| `state` | Optional | **Required** |
| Token `redirect_uri` | Checked against the allow-list only | Also must equal the authorize request's (RFC 6749 §4.1.3) |
| Issuer | From the request's host (`build_absolute_uri`) | Fixed (`--issuer`), routes by path |
| `sub` | Hashed user id by default | The username, or `--user …:SUB` |
| Login | Flows, passwords, MFA, consent | `login_hint`, signed-in user, or a picker; no password |
| Rotation default | Model `seconds=0` (always); admin form pre-fills `hours=1` (rarely) | `0` (always). `--refresh-token-threshold 3600` mimics the form |
| Refresh reuse | `invalid_grant` + `suspicious_request` event | `invalid_grant` + counter (`refresh_reuse_detected`) |
| Endpoints | Also userinfo, introspect, device, DCR; implicit, hybrid, client credentials, device grants | Authorize (code), token (code, refresh), revoke, end-session (no-op), JWKS |
| `jti`, DPoP, encryption, `at_hash` | Newer versions add `jti`; DPoP (`bound_key`) and ID-token encryption optional | Not emitted |
| Access-token TTL default | Model `hours=1`, form `minutes=5` | `300` s |

## Authentik provider settings the apps need

These are for the D1 deploy track:
- **Client type:** public.
- **Redirect URI:** `com.idanreed.habits:/oauth2redirect`, strict.
- **Signing key:** a certificate (RS256).
- **Scope mappings:** openid, email, profile **and offline_access**. Without offline_access there is no refresh token.
- **Token lifetimes:** access-token validity of a few minutes, refresh-token validity of `days=30` (or longer, since the phones may stay offline).
- **Rotation:** decide the refresh-token threshold. `seconds=0` rotates every time, which is what dev-oidc tests by default. The app must handle both.
- **Server config:** `HABITS_OIDC_ISSUER=https://auth.idanreed.com/application/o/<slug>/` and `HABITS_OIDC_AUDIENCE=<client id>`.
