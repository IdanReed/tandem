//! Sync orchestration and the account (beyond upstream; ADR 0004 device flow,
//! ADR 0005 "Sync orchestration").
//!
//! A round: (refresh the token if it's about to expire) → `Store::Outbox` →
//! `POST /api/v1/sync` → merge into the replica → `Store::ApplyResponse` →
//! `Store::Ack` → loop while the outbox had a full batch. A 401 refreshes the
//! token once and retries the same batch once. Transport failures and server
//! errors back off exponentially. Every step is a single-await request.
//!
//! A response from another server database than the one the cursor counts in
//! (the server was restored from a backup or replaced, ADR 0004 amendment)
//! resets the cursor to 0, queues the whole replica in the outbox, and runs
//! another round right after this one, which sends and receives everything.
//!
//! Every step's reply carries its round's [`RoundTag`] and is dropped unless
//! that round is still the running one for the same account: sign-out and
//! session expiry end a round while its requests may still be out, and their
//! late replies must not touch the next round or the next account's replica.

use std::collections::BTreeSet;

use crux_core::Command;
use habits_sync::{API_VERSION, Change, SyncRequest, SyncResponse, server_changed};
use serde::{Deserialize, Serialize};

use crate::app;
use crate::cmd::{self, Cmd};
use crate::effects::{AuthOperation, AuthResult, AuthSession, Effect, StoreOperation, StoreResult};
use crate::event::{Event, Internal, TimerKind};
use crate::format;
use crate::model::{Model, Pending, Phase, RoundTag, SyncProblem, SyncRound};
use crate::prefs::{self, keys};
use crate::strings;
use crate::view_model::{SyncStateVm, SyncVm};

type Http = crux_http::command::Http<Effect, Event>;

/// Outbox changes pushed per request (ADR 0004: push is batched).
pub const BATCH_LIMIT: usize = 500;
/// Quiet time after a local edit before syncing.
pub const DEBOUNCE_MS: u64 = 2_000;
/// Foreground periodic sync.
pub const PERIODIC_MS: u64 = 15 * 60_000;
/// First retry delay after a failure; doubles up to [`MAX_BACKOFF_MS`].
pub const BACKOFF_MS: u64 = 30_000;
pub const MAX_BACKOFF_MS: u64 = 15 * 60_000;
/// Refresh the access token when it expires within this margin.
pub const TOKEN_MARGIN_MS: i64 = 60_000;

/// An HTTP exchange's result, as the core needs it.
#[derive(Clone, Debug, PartialEq)]
pub enum HttpOutcome<T> {
    Ok(T),
    /// The server answered with an error status.
    Status {
        code: u16,
        body: String,
    },
    /// The request never completed (offline, timeout, bad URL).
    Transport(String),
    /// A success status whose body didn't decode.
    Invalid(String),
}

impl<T> From<crux_http::Result<crux_http::Response<T>>> for HttpOutcome<T> {
    fn from(result: crux_http::Result<crux_http::Response<T>>) -> Self {
        match result {
            Ok(mut response) => match response.take_body() {
                Some(body) => HttpOutcome::Ok(body),
                None => HttpOutcome::Invalid("empty body".to_owned()),
            },
            Err(error) => match error.code() {
                Some(code) => HttpOutcome::Status {
                    code,
                    body: String::from_utf8_lossy(error.body().unwrap_or_default()).into_owned(),
                },
                None => match error {
                    crux_http::HttpError::Json(m) => HttpOutcome::Invalid(m),
                    other => HttpOutcome::Transport(other.to_string()),
                },
            },
        }
    }
}

/// An OAuth 2.0 token endpoint response (RFC 6749 §5.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<i64>,
}

/// The refresh request (RFC 6749 §6), form-encoded.
#[derive(Serialize)]
struct RefreshForm<'a> {
    grant_type: &'a str,
    refresh_token: &'a str,
    client_id: &'a str,
}

fn now_ms(model: &Model) -> i64 {
    model.now.map_or(0, |n| n.epoch_ms)
}

// ── plain HTTP ──

/// Whether the core may send the session's tokens or the habits to `url`.
/// Release builds: https only. Debug builds also allow http, for dev-oidc
/// and a local server (docs/dev-oidc.md). The shells refuse the same URLs
/// (iOS `HttpHandler`, Android `HttpEffects` and its network security
/// config), and iOS release builds carry no App Transport Security
/// exception.
fn scheme_allowed(url: &crux_http::Url, debug_build: bool) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => debug_build,
        _ => false,
    }
}

/// Why `url` can't be the sync server, if it can't: the server URL
/// dialog's validation text.
pub fn server_url_error(url: &str, debug_build: bool) -> Option<&'static str> {
    let valid = crux_http::Url::parse(url).is_ok_and(|u| {
        scheme_allowed(&u, debug_build) && u.host_str().is_some_and(|h| !h.is_empty())
    });
    match (valid, debug_build) {
        (true, _) => None,
        (false, false) => Some(strings::SERVER_URL_HTTPS_ONLY),
        (false, true) => Some(strings::SERVER_URL_HTTP_OR_HTTPS),
    }
}

// ── account ──

pub fn sign_in(model: &mut Model) -> Cmd {
    // While a sign-out is still wiping the replica, a new account's first
    // round would push the old account's outbox.
    if model.account.signing_in || model.account.signing_out || model.account.session.is_some() {
        return Command::done();
    }
    model.account.signing_in = true;
    cmd::auth(
        AuthOperation::SignIn {
            issuer: model.prefs.auth_issuer(),
            client_id: model.prefs.auth_client_id(),
            redirect_uri: prefs::AUTH_REDIRECT_URI.to_owned(),
            scopes: prefs::AUTH_SCOPES.iter().map(|s| (*s).to_owned()).collect(),
        },
        Internal::SignedIn,
    )
}

pub fn on_signed_in(result: AuthResult, model: &mut Model) -> Cmd {
    model.account.signing_in = false;
    match result {
        AuthResult::Session {
            session: Some(session),
        } => {
            model.account.session = Some(session);
            model.account.epoch += 1;
            model.sync.problem = None;
            model.sync.failures = 0;
            Command::all([trigger(model), periodic(model)])
        }
        AuthResult::Cancelled | AuthResult::Session { session: None } | AuthResult::Done => {
            Command::done()
        }
        AuthResult::Failed { .. } => cmd::message(strings::SIGN_IN_FAILED),
    }
}

pub fn on_auth_loaded(result: AuthResult, model: &mut Model) -> Cmd {
    model.account.loaded = true;
    if let AuthResult::Session { session } = result {
        model.account.session = session;
        model.account.epoch += 1;
    }
    if model.account.session.is_some() {
        Command::all([trigger(model), periodic(model)])
    } else {
        Command::done()
    }
}

/// Sign out (confirmed): forget the tokens, then wipe the replica
/// (`DeviceStore::reset`, ADR 0004). Preferences stay. The running round, if
/// any, ends here: its replies are dropped when they come back.
pub fn sign_out(model: &mut Model) -> Cmd {
    model.account.session = None;
    model.account.epoch += 1;
    model.account.signing_out = true;
    model.sync = Default::default();
    model.prefs.put_string(keys::LAST_SYNC_MS, "-1");
    cmd::auth(AuthOperation::SignOut, Internal::SignedOut)
}

pub fn on_signed_out(model: &mut Model) -> Cmd {
    model.list.selection.clear();
    model.dialog = None;
    model.edit = None;
    model.nav.truncate(1);
    cmd::store(
        StoreOperation::Reset {
            pref_keys: keys::ALL.iter().map(|k| (*k).to_owned()).collect(),
        },
        Internal::ResetDone,
    )
}

// ── triggers ──

/// Start a round now if possible, or right after the running one.
///
/// Before the stored session is read there is nothing to sync with yet;
/// that read starts a round itself when it finds a session
/// ([`on_auth_loaded`]), so a request made while loading still runs.
pub fn trigger(model: &mut Model) -> Cmd {
    if model.phase != Phase::Ready || !model.account.loaded || model.account.session.is_none() {
        return Command::done();
    }
    if model.sync.round.is_some() {
        model.sync.again = true;
        return Command::done();
    }
    // Claim the round now so a second trigger waits for this one.
    model.sync_rounds += 1;
    let tag = RoundTag {
        round: model.sync_rounds,
        account: model.account.epoch,
    };
    model.sync.round = Some(SyncRound {
        tag,
        batch: Vec::new(),
        retried: false,
        cursor: 0,
    });
    cmd::now(Pending::Sync(tag))
}

/// Whether a reply tagged `tag` belongs to the running round, for the account
/// that started it. Anything else is a reply to a round that already ended
/// (sign-out, expiry, a failure) and is dropped without touching the model,
/// the store or the session.
fn is_current(tag: RoundTag, model: &Model) -> bool {
    model.account.epoch == tag.account && model.sync.round.as_ref().is_some_and(|r| r.tag == tag)
}

/// The running round's tag.
fn running(model: &Model) -> Option<RoundTag> {
    model.sync.round.as_ref().map(|r| r.tag)
}

/// After a local edit: sync once edits pause.
pub fn schedule_debounced(model: &mut Model) -> Cmd {
    if model.account.session.is_none() {
        return Command::done();
    }
    cmd::timer(model, TimerKind::SyncDebounce, DEBOUNCE_MS)
}

fn periodic(model: &mut Model) -> Cmd {
    cmd::timer(model, TimerKind::SyncPeriodic, PERIODIC_MS)
}

pub fn on_timer(kind: TimerKind, model: &mut Model) -> Cmd {
    match kind {
        TimerKind::SyncPeriodic => {
            if model.account.session.is_none() {
                return Command::done();
            }
            Command::all([trigger(model), periodic(model)])
        }
        _ => trigger(model),
    }
}

// ── the round ──

/// The time is fresh: refresh the token first if it's about to expire.
pub fn start_round(tag: RoundTag, model: &mut Model) -> Cmd {
    if !is_current(tag, model) {
        return Command::done();
    }
    let Some(session) = &model.account.session else {
        model.sync.round = None;
        return Command::done();
    };
    if session.expires_at_ms <= now_ms(model) + TOKEN_MARGIN_MS {
        refresh(model)
    } else {
        read_outbox(tag)
    }
}

fn read_outbox(tag: RoundTag) -> Cmd {
    cmd::store(StoreOperation::Outbox { limit: BATCH_LIMIT }, move |r| {
        Internal::OutboxRead(tag, r)
    })
}

pub fn on_outbox(tag: RoundTag, result: StoreResult, model: &mut Model) -> Cmd {
    if !is_current(tag, model) {
        return Command::done();
    }
    let StoreResult::Outbox(batch) = result else {
        return fail(SyncProblem::Failed("outbox".to_owned()), model);
    };
    if let Some(round) = &mut model.sync.round {
        round.batch = batch;
    }
    post(model)
}

fn post(model: &mut Model) -> Cmd {
    let (Some(session), Some(round)) = (&model.account.session, &model.sync.round) else {
        return Command::done();
    };
    let tag = round.tag;
    let url = format!(
        "{}/api/v1/sync",
        model.prefs.sync_server_url().trim_end_matches('/')
    );
    let bearer = format!("Bearer {}", session.access_token);
    let parsed = crux_http::Url::parse(&url);
    if let Ok(parsed) = &parsed
        && !scheme_allowed(parsed, model.is_debug_build())
    {
        // Never the token and the habits in the clear: a URL stored before
        // the dialog validated it. Retrying can't help; the next trigger
        // (after the URL is fixed) tries again.
        record_failure(
            SyncProblem::Failed(strings::SYNC_SERVER_NOT_HTTPS.to_owned()),
            model,
        );
        return Command::done();
    }
    if parsed.is_err() || crux_http::http::HeaderValue::from_str(&bearer).is_err() {
        return fail(
            SyncProblem::Failed(format!("invalid server URL {url}")),
            model,
        );
    }
    let request = SyncRequest {
        api_version: API_VERSION,
        node: model.replica.clock.node(),
        cursor: model.replica.cursor,
        changes: round.batch.iter().map(|(_, c)| c.clone()).collect(),
        server_id: model.replica.server_id.clone(),
    };
    match Http::post(&url)
        .header("Authorization", &bearer)
        .body_json(&request)
    {
        Ok(builder) => builder
            .expect_json::<SyncResponse>()
            .build()
            .then_send(move |r| Event::internal(Internal::SyncResponse(tag, r.into()))),
        Err(e) => fail(SyncProblem::Failed(e.to_string()), model),
    }
}

pub fn on_response(tag: RoundTag, outcome: HttpOutcome<SyncResponse>, model: &mut Model) -> Cmd {
    // A response to a round that ended (sign-out, sign-in as someone else)
    // must not be merged into, or persisted to, the replica that replaced it.
    if !is_current(tag, model) {
        return Command::done();
    }
    match outcome {
        HttpOutcome::Ok(response) => merge_remote(tag, response, model),
        HttpOutcome::Status { code: 401, .. } => {
            let retried = model.sync.round.as_ref().is_some_and(|r| r.retried);
            if retried {
                expire_session(model)
            } else {
                if let Some(round) = &mut model.sync.round {
                    round.retried = true;
                }
                refresh(model)
            }
        }
        // ADR 0004: an invalid change. Re-sending the same batch would fail
        // the same way, so no automatic retry; the next edit, foreground or
        // manual sync tries again.
        HttpOutcome::Status { code: 400, .. } => {
            record_failure(SyncProblem::Failed(REJECTED.to_owned()), model);
            Command::done()
        }
        // Server errors (503: the identity provider is unreachable) back off.
        HttpOutcome::Status { code, .. } => {
            fail(SyncProblem::Failed(format!("HTTP {code}")), model)
        }
        HttpOutcome::Transport(_) => fail(SyncProblem::Offline, model),
        HttpOutcome::Invalid(m) => fail(SyncProblem::Failed(m), model),
    }
}

/// The status of a batch the server rejected (HTTP 400).
pub const REJECTED: &str = "the server rejected a change (HTTP 400)";

/// ADR 0004: merge into the in-memory replica and observe every HLC, then
/// persist with `Store::ApplyResponse`. Changes failing `validate_shape` are
/// dropped (not drift: this device's clock may be the skewed one, and the
/// server checked drift when it accepted them). Only for the running round's
/// response (`on_response` checked its tag).
///
/// ADR 0004 amendment: if the response comes from another server database
/// than the stored cursor's, that server may lack what was acknowledged
/// before. Its changes are still merged (LWW makes that safe), but its cursor
/// is not trusted: the cursor goes back to 0, the store queues the whole
/// replica in the outbox (in the same transaction), and another round runs
/// after this one to send it.
fn merge_remote(tag: RoundTag, response: SyncResponse, model: &mut Model) -> Cmd {
    let now = now_ms(model);
    let SyncResponse {
        cursor: response_cursor,
        changes,
        server_id,
    } = response;
    let changes: Vec<Change> = changes
        .into_iter()
        .filter(|c| c.validate_shape().is_ok())
        .collect();
    for change in &changes {
        model.replica.clock.observe(change.hlc(), now);
    }
    let applied = model.replica.state.apply_all(&changes);
    let touched: BTreeSet<String> = applied.iter().map(|c| c.habit().to_owned()).collect();
    if !touched.is_empty() {
        model.cache.refresh(&model.replica.state, &touched);
        app::close_routes_for_missing(model);
    }
    let changed = server_changed(&model.replica.server_id, &server_id);
    let cursor = if changed {
        // The store queues exactly these (its state equals ours).
        model.replica.outbox_len += model.replica.state.to_changes().len();
        model.sync.again = true;
        0
    } else {
        response_cursor
    };
    if !server_id.is_empty() {
        model.replica.server_id = server_id.clone();
    }
    if let Some(round) = &mut model.sync.round {
        round.cursor = cursor;
    }
    model.replica.cursor = cursor;
    let mut commands = vec![cmd::store(
        StoreOperation::ApplyResponse {
            server_id,
            changes,
            cursor: response_cursor,
            last_hlc: model.replica.clock.last(),
        },
        move |r| Internal::RemoteApplied(tag, r),
    )];
    if !touched.is_empty() {
        commands.push(crate::widgets::push(model));
        commands.push(crate::reminders::schedule_all(model));
    }
    Command::all(commands)
}

pub fn on_remote_applied(tag: RoundTag, result: StoreResult, model: &mut Model) -> Cmd {
    if !is_current(tag, model) {
        return Command::done();
    }
    if let StoreResult::Error(e) = result {
        return fail(SyncProblem::Failed(e), model);
    }
    let up_to = model
        .sync
        .round
        .as_ref()
        .and_then(|r| r.batch.iter().map(|(id, _)| *id).max());
    match up_to {
        Some(up_to) => cmd::store(StoreOperation::Ack { up_to }, move |r| {
            Internal::Acked(tag, r)
        }),
        None => finish(model),
    }
}

pub fn on_acked(tag: RoundTag, result: StoreResult, model: &mut Model) -> Cmd {
    if !is_current(tag, model) {
        return Command::done();
    }
    if let StoreResult::Error(e) = result {
        return fail(SyncProblem::Failed(e), model);
    }
    let sent = model.sync.round.as_ref().map_or(0, |r| r.batch.len());
    model.replica.outbox_len = model.replica.outbox_len.saturating_sub(sent);
    if sent >= BATCH_LIMIT {
        // More in the outbox: next batch, same round.
        if let Some(round) = &mut model.sync.round {
            round.batch.clear();
            round.retried = false;
        }
        return read_outbox(tag);
    }
    finish(model)
}

fn finish(model: &mut Model) -> Cmd {
    model.sync.round = None;
    model.sync.problem = None;
    model.sync.failures = 0;
    let now = now_ms(model);
    model.sync.last_synced_ms = Some(now);
    model.prefs.set_last_sync_ms(now);
    if std::mem::take(&mut model.sync.again) {
        trigger(model)
    } else {
        Command::done()
    }
}

/// Ends the round with `problem`.
fn record_failure(problem: SyncProblem, model: &mut Model) {
    model.sync.round = None;
    model.sync.again = false;
    model.sync.failures += 1;
    model.sync.problem = Some(problem);
}

/// Ends the round with `problem` and retries with exponential backoff.
fn fail(problem: SyncProblem, model: &mut Model) -> Cmd {
    record_failure(problem, model);
    let exponent = model.sync.failures.saturating_sub(1).min(16);
    let delay = BACKOFF_MS.saturating_mul(1 << exponent).min(MAX_BACKOFF_MS);
    cmd::timer(model, TimerKind::SyncRetry, delay)
}

fn expire_session(model: &mut Model) -> Cmd {
    model.sync.round = None;
    model.sync.again = false;
    model.sync.problem = Some(SyncProblem::SessionExpired);
    model.account.session = None;
    model.account.epoch += 1;
    cmd::auth(AuthOperation::SignOut, Internal::SessionStored)
}

// ── token refresh ──

/// Refresh the access token for the running round.
fn refresh(model: &mut Model) -> Cmd {
    let (Some(session), Some(tag)) = (&model.account.session, running(model)) else {
        return Command::done();
    };
    match crux_http::Url::parse(&session.token_endpoint) {
        Err(_) => return expire_session(model),
        // The refresh token never goes in the clear either. A release
        // shell refuses a plain-HTTP issuer at sign-in, so only a session
        // from elsewhere gets here; it stays, and signing in again fixes it.
        Ok(endpoint) if !scheme_allowed(&endpoint, model.is_debug_build()) => {
            record_failure(
                SyncProblem::Failed(strings::SIGN_IN_SERVER_NOT_HTTPS.to_owned()),
                model,
            );
            return Command::done();
        }
        Ok(_) => {}
    }
    let form = RefreshForm {
        grant_type: "refresh_token",
        refresh_token: &session.refresh_token,
        client_id: &model.prefs.auth_client_id(),
    };
    match Http::post(&session.token_endpoint).body_form(&form) {
        Ok(builder) => builder
            .expect_json::<TokenResponse>()
            .build()
            .then_send(move |r| Event::internal(Internal::TokenRefreshed(tag, r.into()))),
        Err(e) => fail(SyncProblem::Failed(e.to_string()), model),
    }
}

pub fn on_token_refreshed(
    tag: RoundTag,
    outcome: HttpOutcome<TokenResponse>,
    model: &mut Model,
) -> Cmd {
    // A refresh for a round that ended may be the previous account's: its
    // tokens must not replace the current session (nor its failure expire it).
    if !is_current(tag, model) {
        return Command::done();
    }
    match outcome {
        HttpOutcome::Ok(token) => {
            let now = now_ms(model);
            let Some(session) = &mut model.account.session else {
                return Command::done();
            };
            session.access_token = token.access_token;
            if let Some(refresh) = token.refresh_token {
                session.refresh_token = refresh;
            }
            session.expires_at_ms = now + token.expires_in.unwrap_or(300) * 1000;
            let store = cmd::auth(
                AuthOperation::Store {
                    session: session.clone(),
                },
                Internal::SessionStored,
            );
            let posted = model
                .sync
                .round
                .as_ref()
                .is_some_and(|r| r.retried || !r.batch.is_empty());
            let next = if posted {
                post(model)
            } else {
                read_outbox(tag)
            };
            store.and(next)
        }
        // invalid_grant & co: the refresh token is dead.
        HttpOutcome::Status {
            code: 400 | 401, ..
        } => expire_session(model),
        HttpOutcome::Status { code, .. } => {
            fail(SyncProblem::Failed(format!("HTTP {code}")), model)
        }
        HttpOutcome::Transport(_) => fail(SyncProblem::Offline, model),
        HttpOutcome::Invalid(m) => fail(SyncProblem::Failed(m), model),
    }
}

// ── view ──

pub fn view(model: &Model) -> SyncVm {
    let signed_in = model.account.session.is_some();
    let last = model.sync.last_synced_ms.map(|ms| {
        let offset = model.now.map_or(0, |n| n.utc_offset_ms);
        let t = format::local_date_time(ms, offset);
        let time = format::format_time(t.hour, t.minute, model.is_24_hour());
        if t.date == model.today {
            format!("Last synced {time}")
        } else {
            format!("Last synced {} {time}", t.date.to_csv_string())
        }
    });
    let (state, label, error) = if !model.account.loaded {
        // Neither signed in nor out yet: the stored session isn't read.
        (SyncStateVm::Loading, strings::SYNC_LOADING.to_owned(), None)
    } else if !signed_in {
        let label = match model.sync.problem {
            Some(SyncProblem::SessionExpired) => strings::SYNC_SESSION_EXPIRED,
            _ => strings::SYNC_SIGNED_OUT,
        };
        (SyncStateVm::SignedOut, label.to_owned(), None)
    } else if model.sync.round.is_some() {
        (
            SyncStateVm::Syncing,
            strings::SYNC_IN_PROGRESS.to_owned(),
            None,
        )
    } else {
        let label = last.unwrap_or_else(|| strings::SYNC_NEVER.to_owned());
        match &model.sync.problem {
            Some(SyncProblem::Offline) => (
                SyncStateVm::Offline,
                label,
                Some(strings::SYNC_OFFLINE.to_owned()),
            ),
            Some(SyncProblem::Failed(m)) => (
                SyncStateVm::Error,
                label,
                Some(format!("{}: {m}", strings::SYNC_FAILED)),
            ),
            _ => (SyncStateVm::Idle, label, None),
        }
    };
    let pending = u32::try_from(model.replica.outbox_len).unwrap_or(u32::MAX);
    SyncVm {
        state,
        label,
        pending,
        pending_label: (pending > 0)
            .then(|| strings::SYNC_PENDING.replace("%d", &pending.to_string())),
        error,
        signed_in,
        account: model
            .account
            .session
            .as_ref()
            .map(|s: &AuthSession| s.username.clone()),
    }
}
