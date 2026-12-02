//! Sync orchestration (ADR 0004 device flow) against a fake server that
//! answers the Http effects: push and pull, debounce, offline backoff, token
//! refresh on 401, a lost response, batching, convergence of two devices,
//! sign-in and sign-out, and a server restored or replaced under the devices
//! (ADR 0004 amendment).

use crux_http::HttpError;
use crux_http::protocol::{HttpRequest, HttpResult};
use habits_domain::testing::HabitFixtures;
use habits_domain::{Entry, PaletteColor};
use habits_sync::{Change, HabitField, Hlc, ReplicaState, SyncRequest, SyncResponse};

use super::harness::{DAY_MS, Shell, json_response, status_response};
use crate::effects::{AuthOperation, AuthResult, AuthSession, PlatformOperation};
use crate::event::{
    AppEvent, CheckmarkChoice, DialogEvent, EditEvent, Event, ListEvent, SettingKey, SettingsEvent,
};
use crate::model::{LocalEdit, Mutation, Pending};
use crate::sync::{BACKOFF_MS, BATCH_LIMIT, DEBOUNCE_MS, TokenResponse};
use crate::view_model::{DialogVm, SyncStateVm, TextFieldVm};

const SERVER: &str = "https://tandem.svc.idanreed.com";
const TOKEN_ENDPOINT: &str = "https://auth.idanreed.com/application/o/token/";

/// ADR 0004's server: LWW merge, a log of the changes that won, and every
/// logged change after the request's cursor in the response.
#[derive(Clone)]
struct FakeServer {
    /// Its database's id, sent with every response.
    id: String,
    state: ReplicaState,
    log: Vec<Change>,
    /// The `server_id` of every sync request, in order.
    seen_ids: Vec<String>,
    /// The access token it accepts.
    token: String,
    /// What the token endpoint answers a refresh with.
    refresh: Option<HttpResult>,
    now_ms: i64,
    requests: usize,
}

impl FakeServer {
    fn new(now_ms: i64) -> Self {
        FakeServer {
            id: "server-1".to_owned(),
            state: ReplicaState::new(),
            log: Vec::new(),
            seen_ids: Vec::new(),
            token: "access-1".to_owned(),
            refresh: Some(json_response(
                200,
                &TokenResponse {
                    access_token: "access-1".to_owned(),
                    refresh_token: Some("refresh-2".to_owned()),
                    expires_in: Some(300),
                },
            )),
            now_ms,
            requests: 0,
        }
    }

    fn handle(&mut self, req: &HttpRequest) -> HttpResult {
        self.requests += 1;
        if req.url == TOKEN_ENDPOINT {
            let body = String::from_utf8_lossy(&req.body);
            assert!(
                body.starts_with("grant_type=refresh_token&refresh_token="),
                "{body}"
            );
            assert!(body.ends_with("&client_id=tandem"), "{body}");
            return self.refresh.clone().expect("a refresh answer");
        }
        assert_eq!(req.url, format!("{SERVER}/api/v1/sync"));
        assert_eq!(req.method, "POST");
        let auth = req
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case("authorization"))
            .map(|h| h.value.clone());
        if auth.as_deref() != Some(format!("Bearer {}", self.token).as_str()) {
            return status_response(401);
        }
        let request: SyncRequest = serde_json::from_slice(&req.body).expect("a SyncRequest body");
        assert_eq!(request.api_version, habits_sync::API_VERSION);
        self.seen_ids.push(request.server_id.clone());
        for change in &request.changes {
            change
                .validate(self.now_ms)
                .expect("devices send valid changes");
            if self.state.apply(change) {
                self.log.push(change.clone());
            }
        }
        let after = usize::try_from(request.cursor).unwrap();
        json_response(
            200,
            &SyncResponse {
                cursor: self.log.len() as u64,
                changes: self.log[after.min(self.log.len())..].to_vec(),
                server_id: self.id.clone(),
            },
        )
    }
}

fn session(expires_at_ms: i64) -> AuthSession {
    AuthSession {
        access_token: "access-1".to_owned(),
        refresh_token: "refresh-1".to_owned(),
        expires_at_ms,
        token_endpoint: TOKEN_ENDPOINT.to_owned(),
        username: "idan".to_owned(),
        email: "idan@example.com".to_owned(),
    }
}

fn signed_in(node: u64) -> Shell {
    let mut shell = Shell::new().not_first_run();
    shell.store.node = node;
    shell.stored_session = Some(session(shell.now_ms + 3_600_000));
    shell.start()
}

/// `command.run()` for a local edit.
fn edit(shell: &mut Shell, mutation: Mutation) {
    let now = crate::effects::TimeResult::Now {
        epoch_ms: shell.now_ms,
        utc_offset_ms: shell.utc_offset_ms,
    };
    shell.send(Event::Internal(Box::new(crate::event::Internal::Now(
        now,
        Pending::Edit(Box::new(LocalEdit::new(mutation))),
    ))));
}

fn create(shell: &mut Shell, name: &str) -> String {
    let mut habit = habits_domain::Habit::new("");
    habit.name = name.to_owned();
    edit(
        shell,
        Mutation::CreateHabit {
            habit: Box::new(habit),
        },
    );
    shell.uuid_of(name)
}

/// Answer every parked request with the server, until none are left.
fn serve(shell: &mut Shell, server: &mut FakeServer) {
    while !shell.http.is_empty() {
        shell.resolve_http(|r| server.handle(r));
    }
}

#[test]
fn signed_out_devices_never_sync() {
    let mut shell = Shell::new().not_first_run().start();
    create(&mut shell, "Read");
    shell.fire_timers_of(DEBOUNCE_MS);
    assert!(shell.http.is_empty());
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::SignedOut);
    assert_eq!(sync.label, "Not signed in");
    // Local changes wait in the outbox for the first sync.
    assert_eq!(sync.pending, shell.store.outbox.len() as u32);
    assert!(sync.pending > 0);
}

#[test]
fn the_sync_state_is_loading_until_the_stored_session_is_read() {
    let mut shell = Shell::new().not_first_run();
    assert_eq!(shell.view().sync.state, SyncStateVm::Loading);
    shell.park_auth_load = true;
    let mut shell = shell.start();
    // The core is ready, the account isn't: neither signed in nor out.
    assert!(!shell.view().loading);
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::Loading);
    assert_eq!(sync.label, "Loading…");
    assert!(!sync.signed_in);
    shell.finish_auth_load();
    assert_eq!(shell.view().sync.state, SyncStateVm::SignedOut);
}

#[test]
fn a_sync_requested_before_the_core_loads_runs_once_the_account_has() {
    let mut shell = Shell::new().not_first_run();
    shell.stored_session = Some(session(shell.now_ms + 3_600_000));
    shell.park_auth_load = true;
    // A background sync wakes a cold process: the request comes first.
    shell.send(Event::App(AppEvent::SyncRequested));
    let mut shell = shell.start();
    assert!(!shell.view().loading);
    assert_eq!(shell.view().sync.state, SyncStateVm::Loading);
    assert!(shell.http.is_empty(), "no round before the session is read");
    // Once it is, one round runs (the request and the start's own sync are
    // the same round).
    shell.finish_auth_load();
    assert_eq!(shell.view().sync.state, SyncStateVm::Syncing);
    let mut server = FakeServer::new(shell.now_ms);
    serve(&mut shell, &mut server);
    assert_eq!(server.requests, 1);
    assert_eq!(shell.view().sync.state, SyncStateVm::Idle);
    assert_eq!(shell.model.sync_rounds, 1);
}

#[test]
fn a_sync_requested_while_signed_out_does_nothing() {
    let mut shell = Shell::new().not_first_run();
    shell.send(Event::App(AppEvent::SyncRequested));
    let mut shell = shell.start();
    assert_eq!(shell.view().sync.state, SyncStateVm::SignedOut);
    shell.send(Event::App(AppEvent::SyncRequested));
    assert!(shell.http.is_empty());
    assert_eq!(shell.model.sync_rounds, 0);
}

#[test]
fn startup_sync_then_debounced_push() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    // On start: a pull with an empty outbox.
    assert_eq!(shell.view().sync.state, SyncStateVm::Syncing);
    serve(&mut shell, &mut server);
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::Idle);
    assert_eq!(sync.label, "Last synced 12:00 PM");
    assert_eq!(sync.account.as_deref(), Some("idan"));

    // An edit arms the debounce; nothing is sent before it fires.
    let uuid = create(&mut shell, "Read");
    assert!(shell.http.is_empty());
    assert!(shell.view().sync.pending > 0);
    shell.fire_timers_of(DEBOUNCE_MS);
    serve(&mut shell, &mut server);
    assert!(shell.store.outbox.is_empty());
    assert_eq!(shell.view().sync.pending, 0);
    assert_eq!(server.state.habit(&uuid).unwrap().name.value, "Read");
    assert_eq!(shell.store.cursor, server.log.len() as u64);
    assert_eq!(shell.model.replica.cursor, server.log.len() as u64);
}

#[test]
fn edits_during_a_round_sync_right_after_it() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    // The startup round is in flight; an edit and its debounce arrive.
    create(&mut shell, "Read");
    shell.fire_timers_of(DEBOUNCE_MS);
    assert_eq!(shell.http.len(), 1, "one round at a time");
    serve(&mut shell, &mut server);
    assert!(shell.store.outbox.is_empty());
    assert_eq!(server.state.habits().len(), 1);
}

#[test]
fn offline_then_online() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    create(&mut shell, "Read");
    shell.resolve_http(|_| HttpResult::Err(HttpError::Io("network unreachable".to_owned())));
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::Offline);
    assert!(sync.error.unwrap().starts_with("Offline"));
    assert!(sync.pending > 0);
    // Backoff: 30 s, then doubling.
    assert!(shell.timers.iter().any(|(m, _)| *m == BACKOFF_MS));
    shell.fire_timers_of(BACKOFF_MS);
    shell.resolve_http(|_| HttpResult::Err(HttpError::Timeout));
    assert!(shell.timers.iter().any(|(m, _)| *m == 2 * BACKOFF_MS));
    // Back online.
    shell.fire_timers_of(2 * BACKOFF_MS);
    serve(&mut shell, &mut server);
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::Idle);
    assert_eq!(sync.pending, 0);
    assert_eq!(shell.model.sync.failures, 0);
    assert_eq!(server.state.habits().len(), 1);
}

#[test]
fn server_errors_back_off_too() {
    let mut shell = signed_in(1);
    shell.resolve_http(|_| status_response(503));
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::Error);
    assert_eq!(sync.error.as_deref(), Some("Sync failed: HTTP 503"));
    assert!(shell.timers.iter().any(|(m, _)| *m == BACKOFF_MS));
}

#[test]
fn a_rejected_batch_is_reported_and_not_retried_blindly() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    serve(&mut shell, &mut server);
    create(&mut shell, "Read");
    shell.fire_timers_of(DEBOUNCE_MS);
    shell.resolve_http(|_| status_response(400));
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::Error);
    assert_eq!(
        sync.error.as_deref(),
        Some("Sync failed: the server rejected a change (HTTP 400)")
    );
    assert!(sync.pending > 0);
    assert!(!shell.timers.iter().any(|(m, _)| *m == BACKOFF_MS));
    // A manual sync tries again.
    shell.send(Event::App(AppEvent::SyncRequested));
    serve(&mut shell, &mut server);
    assert_eq!(shell.view().sync.state, SyncStateVm::Idle);
}

#[test]
fn a_401_refreshes_the_token_and_retries_once() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    server.token = "access-2".to_owned();
    server.refresh = Some(json_response(
        200,
        &TokenResponse {
            access_token: "access-2".to_owned(),
            refresh_token: None,
            expires_in: Some(600),
        },
    ));
    serve(&mut shell, &mut server);
    // POST (401) → refresh → POST again.
    assert_eq!(server.requests, 3);
    assert_eq!(shell.view().sync.state, SyncStateVm::Idle);
    // The next round uses the new token straight away.
    create(&mut shell, "Read");
    shell.fire_timers_of(DEBOUNCE_MS);
    serve(&mut shell, &mut server);
    assert_eq!(server.requests, 4);
    assert!(shell.store.outbox.is_empty());
    let stored = shell.stored_session.clone().unwrap();
    assert_eq!(stored.access_token, "access-2");
    assert_eq!(stored.refresh_token, "refresh-1");
    assert_eq!(stored.expires_at_ms, shell.now_ms + 600_000);
    assert!(
        shell
            .auth_log
            .iter()
            .any(|a| matches!(a, AuthOperation::Store { .. }))
    );
}

#[test]
fn a_second_401_after_refresh_expires_the_session() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    server.token = "never".to_owned();
    serve(&mut shell, &mut server);
    assert_eq!(server.requests, 3);
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::SignedOut);
    assert_eq!(sync.label, "Session expired. Sign in again to sync.");
    assert_eq!(shell.stored_session, None);
}

#[test]
fn a_rejected_refresh_token_expires_the_session() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    server.token = "access-2".to_owned();
    server.refresh = Some(status_response(400));
    let uuid = create(&mut shell, "Read");
    serve(&mut shell, &mut server);
    assert_eq!(shell.view().sync.state, SyncStateVm::SignedOut);
    // Local data is kept; it syncs after the next sign-in.
    assert!(shell.model.cache.habit(&uuid).is_some());
    assert!(!shell.store.outbox.is_empty());
}

#[test]
fn an_expired_token_is_refreshed_before_syncing() {
    let mut shell = Shell::new().not_first_run();
    shell.stored_session = Some(session(shell.now_ms - 1));
    let mut shell = shell.start();
    let mut server = FakeServer::new(shell.now_ms);
    assert_eq!(shell.http.len(), 1);
    assert_eq!(shell.http[0].operation.url, TOKEN_ENDPOINT);
    serve(&mut shell, &mut server);
    assert_eq!(server.requests, 2);
    assert_eq!(shell.view().sync.state, SyncStateVm::Idle);
}

#[test]
fn a_lost_response_is_resent_and_the_server_dedupes() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    serve(&mut shell, &mut server);
    let uuid = create(&mut shell, "Read");
    let sent = shell.store.outbox.len();
    shell.fire_timers_of(DEBOUNCE_MS);
    // The server applies the push, but the response never arrives.
    shell.resolve_http(|r| {
        server.handle(r);
        HttpResult::Err(HttpError::Timeout)
    });
    assert_eq!(server.log.len(), sent);
    assert_eq!(shell.store.outbox.len(), sent, "nothing acknowledged");
    assert_eq!(shell.view().sync.state, SyncStateVm::Offline);
    // The retry re-sends the same changes: the server logs nothing new.
    shell.fire_timers_of(BACKOFF_MS);
    serve(&mut shell, &mut server);
    assert_eq!(server.log.len(), sent);
    assert!(shell.store.outbox.is_empty());
    assert_eq!(shell.view().sync.state, SyncStateVm::Idle);
    assert_eq!(shell.model.cache.habit(&uuid).unwrap().name, "Read");
    assert_eq!(shell.model.replica.state, server.state);
}

#[test]
fn large_outboxes_go_in_batches() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    serve(&mut shell, &mut server);
    let uuid = create(&mut shell, "Read");
    let today = shell.today();
    // One edit with a value change per day: more than a batch.
    let steps = vec![crate::effects::ImportStep {
        update: true,
        habit: shell.habit(&uuid),
        entries: (1..=BATCH_LIMIT as i32 + 20)
            .map(|i| Entry::new(today.minus(i), Entry::YES_MANUAL))
            .collect(),
    }];
    edit(&mut shell, Mutation::Import { steps });
    assert!(shell.store.outbox.len() > BATCH_LIMIT);
    shell.fire_timers_of(DEBOUNCE_MS);
    let before = server.requests;
    serve(&mut shell, &mut server);
    assert_eq!(server.requests - before, 2);
    assert!(shell.store.outbox.is_empty());
    assert_eq!(shell.view().sync.pending, 0);
}

#[test]
fn invalid_remote_changes_are_dropped() {
    let mut shell = signed_in(1);
    let now = shell.now_ms;
    let bad = Change::Habit {
        habit: "0123456789abcdef0123456789abcdef".to_owned(),
        field: HabitField::Color(PaletteColor(99)),
        hlc: Hlc {
            wall_ms: now,
            counter: 0,
            node: 7,
        },
    };
    let good = Change::Habit {
        habit: "0123456789abcdef0123456789abcdef".to_owned(),
        field: HabitField::Name("Remote".to_owned()),
        hlc: Hlc {
            wall_ms: now,
            counter: 0,
            node: 7,
        },
    };
    let response = SyncResponse {
        cursor: 2,
        changes: vec![bad, good],
        server_id: String::new(),
    };
    shell.resolve_http(|_| json_response(200, &response));
    let habit = shell.habit("0123456789abcdef0123456789abcdef");
    assert_eq!(habit.name, "Remote");
    assert_eq!(habit.color, PaletteColor::DEFAULT);
    assert_eq!(shell.store.cursor, 2);
}

#[test]
fn two_devices_converge() {
    let mut a = signed_in(1);
    let mut b = signed_in(2);
    let mut server = FakeServer::new(a.now_ms);
    serve(&mut a, &mut server);
    serve(&mut b, &mut server);

    let uuid = create(&mut a, "Meditate");
    let today = a.today();
    edit(
        &mut a,
        Mutation::SetEntry {
            habit: uuid.clone(),
            date: today,
            value: Entry::YES_MANUAL,
            notes: "calm".to_owned(),
        },
    );
    a.fire_timers_of(DEBOUNCE_MS);
    serve(&mut a, &mut server);

    // B pulls on foreground, then edits the same habit.
    b.send(Event::App(AppEvent::Foreground));
    serve(&mut b, &mut server);
    assert_eq!(b.habit(&uuid).name, "Meditate");
    assert_eq!(b.computed(&uuid, today).notes, "calm");
    b.now_ms += 60_000;
    edit(
        &mut b,
        Mutation::SetColor {
            habits: vec![uuid.clone()],
            color: PaletteColor(2),
        },
    );
    edit(
        &mut b,
        Mutation::SetEntry {
            habit: uuid.clone(),
            date: today.minus(1),
            value: Entry::NO,
            notes: String::new(),
        },
    );
    b.fire_timers_of(DEBOUNCE_MS);
    serve(&mut b, &mut server);

    a.send(Event::App(AppEvent::SyncRequested));
    serve(&mut a, &mut server);
    assert_eq!(a.habit(&uuid).color, PaletteColor(2));
    assert_eq!(a.original(&uuid, today.minus(1)).value, Entry::NO);
    assert_eq!(a.model.replica.state, b.model.replica.state);
    assert_eq!(a.model.replica.state, server.state);
    // Each device's clock is past everything it has seen.
    assert!(a.model.replica.clock.last() >= server.state.max_hlc());
}

#[test]
fn remote_deletion_closes_the_open_habit() {
    let mut a = signed_in(1);
    let mut b = signed_in(2);
    let mut server = FakeServer::new(a.now_ms);
    serve(&mut a, &mut server);
    serve(&mut b, &mut server);
    let uuid = create(&mut a, "Read");
    a.fire_timers_of(DEBOUNCE_MS);
    serve(&mut a, &mut server);
    b.send(Event::App(AppEvent::SyncRequested));
    serve(&mut b, &mut server);
    b.send(Event::List(ListEvent::HabitClicked { uuid: uuid.clone() }));
    assert!(b.view().detail.is_some());
    edit(
        &mut a,
        Mutation::Delete {
            habits: vec![uuid.clone()],
        },
    );
    a.fire_timers_of(DEBOUNCE_MS);
    serve(&mut a, &mut server);
    b.send(Event::App(AppEvent::SyncRequested));
    serve(&mut b, &mut server);
    assert!(b.model.cache.habit(&uuid).is_none());
    assert!(b.view().detail.is_none());
}

#[test]
fn sign_in_then_sign_out() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let mut shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .with_pref(crate::prefs::keys::SHOW_ARCHIVED, "true")
        .start();
    let mut server = FakeServer::new(shell.now_ms);
    shell.send(Event::List(ListEvent::OpenSettings));
    shell.sign_in_result = AuthResult::Session {
        session: Some(session(shell.now_ms + 3_600_000)),
    };
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::SignIn,
    }));
    assert!(matches!(
        shell.auth_log.last(),
        Some(AuthOperation::SignIn { client_id, scopes, .. })
            if client_id == "tandem" && scopes.iter().any(|s| s == "offline_access")
    ));
    serve(&mut shell, &mut server);
    assert_eq!(shell.view().sync.state, SyncStateVm::Idle);

    let node = shell.model.replica.clock.node();
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::SignOut,
    }));
    shell.send(Event::Dialog(DialogEvent::Confirmed));
    assert_eq!(shell.stored_session, None);
    assert!(shell.model.cache.habits.is_empty(), "the replica is wiped");
    assert_ne!(shell.model.replica.clock.node(), node, "a new node id");
    assert_eq!(shell.view().sync.state, SyncStateVm::SignedOut);
    // Preferences stay.
    assert!(shell.model.prefs.show_archived());
}

#[test]
fn sign_in_failure_shows_a_message() {
    let mut shell = Shell::new().not_first_run().start();
    shell.sign_in_result = AuthResult::Failed {
        message: "boom".to_owned(),
    };
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::SignIn,
    }));
    assert!(
        shell
            .platform_log
            .contains(&PlatformOperation::ShowMessage {
                text: "Sign-in failed.".to_owned()
            })
    );
    assert!(!shell.model.account.signing_in);
}

// ── plain HTTP (release builds: never) ──

const PLAIN_SERVER: &str = "http://127.0.0.1:10310";

/// A device whose stored server URL is `url` (one stored before the dialog
/// validated it), signed in with a token valid for an hour.
fn signed_in_with_server(url: &str, debug_build: bool) -> Shell {
    let mut shell = Shell::new()
        .not_first_run()
        .with_pref(crate::prefs::keys::SYNC_SERVER_URL, url);
    shell.platform.debug_build = debug_build;
    shell.stored_session = Some(session(shell.now_ms + 3_600_000));
    shell.start()
}

#[test]
fn a_release_build_never_syncs_over_plain_http() {
    let mut shell = signed_in_with_server(PLAIN_SERVER, false);
    assert!(shell.http.is_empty(), "no request, no token in the clear");
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::Error);
    assert_eq!(
        sync.error.as_deref(),
        Some("Sync failed: the sync server must use https://")
    );
    assert!(
        !shell.timers.iter().any(|(m, _)| *m == BACKOFF_MS),
        "retrying can't help"
    );
    // Every trigger is refused the same way.
    create(&mut shell, "Read");
    shell.fire_timers_of(DEBOUNCE_MS);
    shell.send(Event::App(AppEvent::SyncRequested));
    assert!(shell.http.is_empty());
    assert_eq!(shell.view().sync.state, SyncStateVm::Error);

    // Once the URL is https, the next sync goes through.
    shell.send(Event::List(ListEvent::OpenSettings));
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::ServerUrl,
    }));
    shell.send(Event::Dialog(DialogEvent::TextConfirmed {
        text: SERVER.to_owned(),
    }));
    shell.send(Event::App(AppEvent::SyncRequested));
    let mut server = FakeServer::new(shell.now_ms);
    serve(&mut shell, &mut server);
    assert_eq!(server.requests, 1);
    assert_eq!(shell.view().sync.state, SyncStateVm::Idle);
    assert_eq!(server.state.habits().len(), 1);
}

#[test]
fn a_debug_build_syncs_with_a_plain_http_server() {
    let shell = signed_in_with_server(PLAIN_SERVER, true);
    assert_eq!(shell.http.len(), 1);
    assert_eq!(
        shell.http[0].operation.url,
        format!("{PLAIN_SERVER}/api/v1/sync")
    );
    assert_eq!(shell.view().sync.state, SyncStateVm::Syncing);
}

#[test]
fn a_release_build_never_refreshes_over_plain_http() {
    const PLAIN_TOKEN_ENDPOINT: &str = "http://127.0.0.1:10311/application/o/token/";
    let expired = |shell: &Shell| AuthSession {
        token_endpoint: PLAIN_TOKEN_ENDPOINT.to_owned(),
        ..session(shell.now_ms)
    };
    let mut shell = Shell::new().not_first_run();
    shell.stored_session = Some(expired(&shell));
    let shell = shell.start();
    assert!(shell.http.is_empty(), "no refresh token in the clear");
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::Error);
    assert_eq!(
        sync.error.as_deref(),
        Some("Sync failed: the sign-in server must use https://")
    );
    assert!(
        sync.signed_in,
        "the session stays; signing in again fixes it"
    );
    assert!(!shell.timers.iter().any(|(m, _)| *m == BACKOFF_MS));

    // A debug build refreshes with dev-oidc over plain HTTP.
    let mut shell = Shell::new().not_first_run();
    shell.platform.debug_build = true;
    shell.stored_session = Some(expired(&shell));
    let shell = shell.start();
    assert_eq!(shell.http.len(), 1);
    assert_eq!(shell.http[0].operation.url, PLAIN_TOKEN_ENDPOINT);
}

#[test]
fn last_synced_label_on_another_day() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    serve(&mut shell, &mut server);
    shell.now_ms += DAY_MS;
    shell.send(Event::App(AppEvent::Foreground));
    shell.resolve_http(|_| HttpResult::Err(HttpError::Timeout));
    assert_eq!(shell.view().sync.label, "Last synced 2015-01-25 12:00 PM");
}

// ── a restored or replaced server (ADR 0004 amendment) ──

#[test]
fn the_first_server_id_is_adopted_and_sent_back() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    serve(&mut shell, &mut server);
    assert_eq!(shell.model.replica.server_id, "server-1");
    assert_eq!(shell.store.server_id, "server-1");
    assert_eq!(server.requests, 1, "no extra round");
    create(&mut shell, "Read");
    shell.fire_timers_of(DEBOUNCE_MS);
    serve(&mut shell, &mut server);
    assert_eq!(server.seen_ids, ["", "server-1"]);
    assert!(shell.store.outbox.is_empty());

    // A server that names no database (an older one) changes nothing.
    server.id.clear();
    shell.send(Event::App(AppEvent::SyncRequested));
    serve(&mut shell, &mut server);
    assert_eq!(shell.model.replica.server_id, "server-1");
    assert_eq!(shell.store.server_id, "server-1");
    assert!(shell.store.outbox.is_empty());
    assert_eq!(shell.view().sync.state, SyncStateVm::Idle);
}

/// Devices `a` and `b`, both synced with one server, which has `a`'s habit.
fn two_synced_devices() -> (Shell, Shell, FakeServer, String) {
    let mut a = signed_in(1);
    let mut b = signed_in(2);
    let mut server = FakeServer::new(a.now_ms);
    serve(&mut a, &mut server);
    serve(&mut b, &mut server);
    let uuid = create(&mut a, "Meditate");
    a.fire_timers_of(DEBOUNCE_MS);
    serve(&mut a, &mut server);
    b.send(Event::App(AppEvent::SyncRequested));
    serve(&mut b, &mut server);
    assert_eq!(b.habit(&uuid).name, "Meditate");
    (a, b, server, uuid)
}

/// One sync round of `shell` against a server it has not seen yet: the
/// response is merged, the cursor goes back to 0, the whole replica is
/// queued, and the next round, already under way, sends it from cursor 0.
fn see_new_server(shell: &mut Shell, server: &mut FakeServer) {
    shell.send(Event::App(AppEvent::SyncRequested));
    assert_eq!(shell.http.len(), 1);
    shell.resolve_http(|r| server.handle(r));
    assert_eq!(shell.model.replica.server_id, server.id);
    assert_eq!(shell.store.server_id, server.id);
    assert_eq!(shell.model.replica.cursor, 0, "its cursor is not trusted");
    assert_eq!(shell.store.cursor, 0);
    let everything = shell.model.replica.state.to_changes();
    let queued: Vec<Change> = shell.store.outbox.iter().map(|(_, c)| c.clone()).collect();
    assert_eq!(queued, everything, "the whole replica, queued once");
    assert_eq!(shell.view().sync.pending as usize, everything.len());
    // The next round is already posting it.
    assert_eq!(shell.http.len(), 1, "a second round runs straight away");
    let next: SyncRequest = serde_json::from_slice(&shell.http[0].operation.body).unwrap();
    assert_eq!(next.cursor, 0);
    assert_eq!(next.server_id, server.id);
    assert_eq!(next.changes, everything);
    serve(shell, server);
    assert!(shell.store.outbox.is_empty());
    assert_eq!(shell.view().sync.pending, 0);
    assert_eq!(shell.view().sync.state, SyncStateVm::Idle);
    assert_eq!(shell.store.cursor, server.log.len() as u64);
    assert_eq!(shell.model.replica.cursor, shell.store.cursor);
}

#[test]
fn a_restored_server_gets_acknowledged_edits_back() {
    let (mut a, mut b, mut server, uuid) = two_synced_devices();
    // The nightly backup.
    let backup = server.clone();
    // `a` keeps editing; the server acknowledges it.
    let today = a.today();
    edit(
        &mut a,
        Mutation::SetEntry {
            habit: uuid.clone(),
            date: today,
            value: Entry::YES_MANUAL,
            notes: "calm".to_owned(),
        },
    );
    a.fire_timers_of(DEBOUNCE_MS);
    serve(&mut a, &mut server);
    assert!(a.store.outbox.is_empty(), "acknowledged");

    // The backup is restored. The real server gives a restored database a
    // new id when it starts.
    let mut server = FakeServer {
        id: "server-2".to_owned(),
        ..backup
    };
    assert_ne!(server.state, a.model.replica.state);
    // `b` happens to sync first; it lost nothing but re-sends all the same.
    see_new_server(&mut b, &mut server);
    see_new_server(&mut a, &mut server);
    assert_eq!(server.state, a.model.replica.state, "a's edits are back");
    b.send(Event::App(AppEvent::SyncRequested));
    serve(&mut b, &mut server);
    assert_eq!(b.computed(&uuid, today).notes, "calm");
    assert_eq!(b.model.replica.state, server.state);
}

#[test]
fn a_replaced_server_gets_every_replica_again() {
    let (mut a, mut b, server, uuid) = two_synced_devices();
    b.now_ms += 60_000;
    edit(
        &mut b,
        Mutation::SetColor {
            habits: vec![uuid.clone()],
            color: PaletteColor(4),
        },
    );
    b.fire_timers_of(DEBOUNCE_MS);
    let mut old = server;
    serve(&mut b, &mut old);

    // An empty database with its own id.
    let mut server = FakeServer {
        id: "server-2".to_owned(),
        ..FakeServer::new(a.now_ms)
    };
    see_new_server(&mut a, &mut server);
    see_new_server(&mut b, &mut server);
    a.send(Event::App(AppEvent::SyncRequested));
    serve(&mut a, &mut server);
    assert_eq!(a.habit(&uuid).color, PaletteColor(4));
    assert_eq!(a.model.replica.state, old.state);
    assert_eq!(b.model.replica.state, old.state);
    assert_eq!(server.state, old.state, "nothing was lost");
}

// ── stale continuations (a round that ended before its replies came back) ──

/// A habit only the previous account's server knows.
const FOREIGN: &str = "f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0";

/// A response from the previous account's server (another database than
/// any this device synced with, too).
fn foreign_response(now_ms: i64) -> SyncResponse {
    SyncResponse {
        server_id: "their-server".to_owned(),
        cursor: 7,
        changes: vec![Change::Habit {
            habit: FOREIGN.to_owned(),
            field: HabitField::Name("Theirs".to_owned()),
            hlc: Hlc {
                wall_ms: now_ms,
                counter: 0,
                node: 7,
            },
        }],
    }
}

/// Settings → Sign out → confirm.
fn sign_out(shell: &mut Shell) {
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::SignOut,
    }));
    shell.send(Event::Dialog(DialogEvent::Confirmed));
}

/// Settings → Sign in, as someone else.
fn sign_in_as_other(shell: &mut Shell) {
    let mut other = session(shell.now_ms + 3_600_000);
    other.access_token = "access-b".to_owned();
    other.refresh_token = "refresh-b".to_owned();
    other.username = "someone".to_owned();
    other.email = "someone@example.com".to_owned();
    shell.sign_in_result = AuthResult::Session {
        session: Some(other),
    };
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::SignIn,
    }));
}

/// Nothing of the previous account's response reached the replica or the
/// device store since `writes` Store operations had been issued.
fn assert_not_merged(shell: &Shell, writes: usize) {
    assert!(
        shell.model.replica.state.habit(FOREIGN).is_none(),
        "merged into the replica"
    );
    assert!(shell.model.cache.habit(FOREIGN).is_none());
    assert_eq!(shell.model.replica.cursor, 0);
    assert!(
        shell.store_log[writes..].is_empty(),
        "Store operations after the stale reply: {:?}",
        &shell.store_log[writes..]
    );
    assert!(shell.store.state.habit(FOREIGN).is_none());
    assert_eq!(shell.store.cursor, 0);
    assert!(
        !shell.model.replica.server_id.contains("their"),
        "adopted the stale response's server id"
    );
    assert!(!shell.store.server_id.contains("their"));
}

#[test]
fn a_response_arriving_after_sign_out_is_dropped() {
    let mut shell = signed_in(1);
    // The startup round's POST is in flight when the user signs out.
    assert_eq!(shell.http.len(), 1);
    let mut late = shell.http.remove(0);
    sign_out(&mut shell);
    let writes = shell.store_log.len();
    late.resolve(json_response(200, &foreign_response(shell.now_ms)))
        .expect("http request resolves");
    shell.settle();
    assert_not_merged(&shell, writes);
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::SignedOut);
    assert_eq!(sync.label, "Not signed in");
    assert_eq!(shell.model.sync.last_synced_ms, None);
}

#[test]
fn a_response_for_the_previous_account_is_not_merged_into_the_next() {
    let mut shell = signed_in(1);
    let mut late = shell.http.remove(0);
    sign_out(&mut shell);
    sign_in_as_other(&mut shell);
    assert_eq!(shell.http.len(), 1, "the new account's first round");
    let writes = shell.store_log.len();
    late.resolve(json_response(200, &foreign_response(shell.now_ms)))
        .expect("http request resolves");
    shell.settle();
    assert_not_merged(&shell, writes);
    assert_eq!(shell.view().sync.state, SyncStateVm::Syncing);
    // The new account's round completes with its own data only.
    let mut server = FakeServer::new(shell.now_ms);
    server.token = "access-b".to_owned();
    serve(&mut shell, &mut server);
    let sync = shell.view().sync;
    assert_eq!(sync.state, SyncStateVm::Idle);
    assert_eq!(sync.account.as_deref(), Some("someone"));
    assert!(shell.model.replica.state.habit(FOREIGN).is_none());
    assert_eq!(shell.model.replica.state, server.state);
}

#[test]
fn a_token_refreshed_for_the_previous_account_is_dropped() {
    let mut shell = Shell::new().not_first_run();
    shell.stored_session = Some(session(shell.now_ms - 1));
    let mut shell = shell.start();
    // The expired token's refresh is in flight when the user signs out.
    assert_eq!(shell.http.len(), 1);
    assert_eq!(shell.http[0].operation.url, TOKEN_ENDPOINT);
    let mut late = shell.http.remove(0);
    sign_out(&mut shell);
    sign_in_as_other(&mut shell);
    assert_eq!(shell.http.len(), 1, "the new account's first round");
    let auth_ops = shell.auth_log.len();
    late.resolve(json_response(
        200,
        &TokenResponse {
            access_token: "access-a2".to_owned(),
            refresh_token: Some("refresh-a2".to_owned()),
            expires_in: Some(300),
        },
    ))
    .expect("http request resolves");
    shell.settle();
    let current = shell.model.account.session.clone().expect("signed in");
    assert_eq!(current.access_token, "access-b");
    assert_eq!(current.refresh_token, "refresh-b");
    assert_eq!(
        shell.stored_session.map(|s| s.access_token).as_deref(),
        Some("access-b")
    );
    assert!(
        shell.auth_log[auth_ops..].is_empty(),
        "{:?}",
        &shell.auth_log[auth_ops..]
    );
    assert_eq!(shell.http.len(), 1, "no second request in the new round");
}

#[test]
fn signing_in_waits_for_the_sign_out_to_finish() {
    let mut shell = signed_in(1);
    let mut server = FakeServer::new(shell.now_ms);
    serve(&mut shell, &mut server);
    // An edit not synced yet: it belongs to this account only.
    create(&mut shell, "Mine");
    shell.park_sign_out = true;
    sign_out(&mut shell);
    // The keystore hasn't answered yet; the old replica is still on disk.
    sign_in_as_other(&mut shell);
    assert!(
        shell.http.is_empty(),
        "the old outbox went to the new account"
    );
    assert!(
        !shell
            .auth_log
            .iter()
            .any(|a| matches!(a, AuthOperation::SignIn { .. })),
        "a sign-in started before the replica was wiped"
    );
    shell.finish_sign_out();
    assert!(shell.model.cache.habits.is_empty(), "the replica is wiped");
    assert!(shell.store.outbox.is_empty());
    // Now a sign-in goes through, with the wiped replica.
    sign_in_as_other(&mut shell);
    let mut server = FakeServer::new(shell.now_ms);
    server.token = "access-b".to_owned();
    serve(&mut shell, &mut server);
    assert_eq!(shell.view().sync.state, SyncStateVm::Idle);
    assert!(server.state.habits().is_empty());
}

// ── concurrent edits on two devices ──

/// Long-press the habit, then "Edit".
fn open_edit(shell: &mut Shell, uuid: &str) {
    shell.send(Event::List(ListEvent::HabitLongPressed {
        uuid: uuid.to_owned(),
    }));
    shell.send(Event::List(ListEvent::EditSelected));
    assert!(shell.view().edit.is_some());
}

/// The edit form's Save with the texts it shows, except those given: what a
/// shell sends when the user only retyped those fields.
fn save_form(shell: &mut Shell, name: Option<&str>, unit: Option<&str>) {
    let form = shell.view().edit.expect("the edit form is open");
    let text = |f: Option<TextFieldVm>| f.map(|f| f.text).unwrap_or_default();
    shell.send(Event::Edit(EditEvent::Save {
        name: name.map_or(form.name.text, str::to_owned),
        question: form.question.text,
        notes: form.notes.text,
        category: form.category.text,
        unit: unit.map_or_else(|| text(form.unit), str::to_owned),
        target: text(form.target),
    }));
    assert!(shell.view().edit.is_none(), "saved");
}

/// Push `from`'s edits, then pull them on `to`.
fn sync_to(from: &mut Shell, to: &mut Shell, server: &mut FakeServer) {
    from.send(Event::App(AppEvent::SyncRequested));
    serve(from, server);
    to.send(Event::App(AppEvent::SyncRequested));
    serve(to, server);
}

#[test]
fn saving_the_edit_form_keeps_remote_changes_to_untouched_fields() {
    let mut a = signed_in(1);
    let mut b = signed_in(2);
    let mut server = FakeServer::new(a.now_ms);
    serve(&mut a, &mut server);
    serve(&mut b, &mut server);
    a.send(Event::List(ListEvent::CreateHabit));
    a.send(Event::Dialog(DialogEvent::HabitTypePicked {
        numerical: true,
    }));
    a.send(Event::Edit(EditEvent::Save {
        name: "Run".to_owned(),
        question: String::new(),
        notes: String::new(),
        category: String::new(),
        unit: "miles".to_owned(),
        target: "2".to_owned(),
    }));
    let uuid = a.uuid_of("Run");
    sync_to(&mut a, &mut b, &mut server);

    // A opens the edit form.
    open_edit(&mut a, &uuid);
    // Meanwhile B changes the unit and the colour, and A pulls that.
    b.now_ms += 60_000;
    open_edit(&mut b, &uuid);
    b.send(Event::Edit(EditEvent::PickColor));
    b.send(Event::Dialog(DialogEvent::ColorPicked { color: 3 }));
    save_form(&mut b, None, Some("km"));
    sync_to(&mut b, &mut a, &mut server);
    assert_eq!(a.habit(&uuid).unit, "km");
    assert_eq!(a.habit(&uuid).color, PaletteColor(3));

    // A's form still shows the old unit and colour; only the name changes.
    a.now_ms += 60_000;
    save_form(&mut a, Some("Jog"), None);
    let habit = a.habit(&uuid);
    assert_eq!(habit.name, "Jog");
    assert_eq!(habit.unit, "km");
    assert_eq!(habit.color, PaletteColor(3));

    sync_to(&mut a, &mut b, &mut server);
    assert_eq!(b.habit(&uuid), a.habit(&uuid));
    assert_eq!(a.model.replica.state, b.model.replica.state);
}

#[test]
fn closing_a_popup_with_new_notes_keeps_a_remote_value() {
    let mut a = signed_in(1);
    let mut b = signed_in(2);
    let mut server = FakeServer::new(a.now_ms);
    serve(&mut a, &mut server);
    serve(&mut b, &mut server);
    let uuid = create(&mut a, "Read");
    sync_to(&mut a, &mut b, &mut server);
    let today = a.today();
    // Dismissed with new notes, and "Done" on the notes keyboard.
    let answers = [
        DialogEvent::Dismissed {
            notes: Some(" tired ".to_owned()),
        },
        DialogEvent::CheckmarkPicked {
            choice: CheckmarkChoice::KeepValue,
            notes: "tired".to_owned(),
        },
    ];
    for (i, answer) in answers.into_iter().enumerate() {
        let date = today.minus(i as i32);
        // A opens the checkmark popup (a short tap: short toggle is off).
        a.send(Event::List(ListEvent::CellTapped {
            uuid: uuid.clone(),
            date: date.0,
            x: 0.0,
            y: 0.0,
        }));
        assert!(matches!(a.view().dialog, Some(DialogVm::Checkmark { .. })));
        // Meanwhile B checks the day off, and A pulls that.
        b.now_ms += 60_000;
        edit(
            &mut b,
            Mutation::SetEntry {
                habit: uuid.clone(),
                date,
                value: Entry::YES_MANUAL,
                notes: String::new(),
            },
        );
        sync_to(&mut b, &mut a, &mut server);
        assert_eq!(a.original(&uuid, date).value, Entry::YES_MANUAL);

        // A only types a note.
        a.now_ms += 60_000;
        a.send(Event::Dialog(answer));
        assert!(a.view().dialog.is_none());
        let entry = a.original(&uuid, date);
        assert_eq!(entry.value, Entry::YES_MANUAL, "{date:?}");
        assert_eq!(entry.notes, "tired");

        sync_to(&mut a, &mut b, &mut server);
        assert_eq!(b.original(&uuid, date), a.original(&uuid, date));
    }
    assert_eq!(a.model.replica.state, b.model.replica.state);
}

#[test]
fn dismissing_the_number_popup_with_new_notes_keeps_a_remote_value() {
    let mut a = signed_in(1);
    let mut b = signed_in(2);
    let mut server = FakeServer::new(a.now_ms);
    serve(&mut a, &mut server);
    serve(&mut b, &mut server);
    let mut habit = habits_domain::Habit::new("");
    habit.name = "Run".to_owned();
    habit.habit_type = habits_domain::HabitType::Numerical;
    edit(
        &mut a,
        Mutation::CreateHabit {
            habit: Box::new(habit),
        },
    );
    let uuid = a.uuid_of("Run");
    sync_to(&mut a, &mut b, &mut server);
    let today = a.today();
    a.send(Event::List(ListEvent::CellTapped {
        uuid: uuid.clone(),
        date: today.0,
        x: 0.0,
        y: 0.0,
    }));
    assert!(matches!(a.view().dialog, Some(DialogVm::Number { .. })));
    // Meanwhile B enters an amount, and A pulls that.
    b.now_ms += 60_000;
    edit(
        &mut b,
        Mutation::SetEntry {
            habit: uuid.clone(),
            date: today,
            value: 5_000,
            notes: String::new(),
        },
    );
    sync_to(&mut b, &mut a, &mut server);
    // A only types a note, then dismisses the popup.
    a.now_ms += 60_000;
    a.send(Event::Dialog(DialogEvent::Dismissed {
        notes: Some("hilly".to_owned()),
    }));
    let entry = a.original(&uuid, today);
    assert_eq!(entry.value, 5_000);
    assert_eq!(entry.notes, "hilly");
    sync_to(&mut a, &mut b, &mut server);
    assert_eq!(a.model.replica.state, b.model.replica.state);
}
