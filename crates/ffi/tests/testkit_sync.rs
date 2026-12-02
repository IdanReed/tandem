//! Crux cores syncing through the real server (`habits-testkit`'s
//! `TestEnv`: in-process `habits-server`, `dev-oidc` and a shared clock),
//! together with a testkit `SimDevice`. Each core runs in a headless shell
//! that answers its effects for real: Store with `DeviceStore` (the FFI's
//! handler), Io with `habits-io`, Http with reqwest, Time with the shared
//! clock, Auth with a minted token.

use crux_core::{App, Command};
use crux_http::protocol::{HttpHeader, HttpRequest, HttpResponse, HttpResult};
use habits_core::effects::{
    AuthOperation, AuthResult, AuthSession, Effect, TimeOperation, TimeResult,
};
use habits_core::event::{
    AppEvent, DialogEvent, EditEvent, Event, ListEvent, PlatformInfo, PlatformKind,
};
use habits_core::view_model::SyncStateVm;
use habits_core::{Habits, Model};
use habits_domain::Entry;
use habits_ffi::store::Store;
use habits_testkit::TestEnv;

struct CoreDevice {
    app: Habits,
    model: Model,
    commands: Vec<Command<Effect, Event>>,
    store: Store,
    session: AuthSession,
    files: tempfile::TempDir,
    timers: Vec<crux_core::Request<TimeOperation>>,
}

impl CoreDevice {
    fn open(env: &TestEnv, user: &str, rt: &tokio::runtime::Runtime) -> Self {
        let files = tempfile::tempdir().unwrap();
        let mut store = Store::open(&files.path().join("habits.db"));
        // The debug override of PLAN §4: the server under test.
        store.execute(&habits_core::effects::StoreOperation::SetPref {
            key: habits_core::prefs::keys::SYNC_SERVER_URL.to_owned(),
            value: env.base_url(),
        });
        let mut device = CoreDevice {
            app: Habits,
            model: Model::default(),
            commands: Vec::new(),
            store,
            session: AuthSession {
                access_token: env.token(user),
                refresh_token: "unused".to_owned(),
                expires_at_ms: env.clock.now_ms() + 3_600_000,
                token_endpoint: format!("{}/token", env.oidc.url()),
                username: user.to_owned(),
                email: format!("{user}@example.com"),
            },
            files,
            timers: Vec::new(),
        };
        let platform = PlatformInfo {
            kind: PlatformKind::Android,
            files_dir: device.files.path().to_string_lossy().into_owned(),
            cache_dir: device.files.path().to_string_lossy().into_owned(),
            system_dark: false,
            is_24_hour: true,
            locale_first_weekday: 1,
            app_version: "test".to_owned(),
            // The server under test is plain HTTP, which only a debug build
            // syncs with (docs/core.md, "Plain HTTP").
            debug_build: true,
        };
        device.send(Event::App(AppEvent::Start { platform }), env, rt);
        device.send(Event::Intro(habits_core::event::IntroEvent::Done), env, rt);
        device
    }

    fn send(&mut self, event: Event, env: &TestEnv, rt: &tokio::runtime::Runtime) {
        let command = self.app.update(event, &mut self.model);
        self.commands.push(command);
        self.settle(env, rt);
    }

    fn settle(&mut self, env: &TestEnv, rt: &tokio::runtime::Runtime) {
        for _ in 0..10_000 {
            let mut effects = Vec::new();
            let mut events = Vec::new();
            for command in &mut self.commands {
                effects.extend(command.effects());
                events.extend(command.events());
            }
            self.commands.retain_mut(|c| !c.is_done());
            if effects.is_empty() && events.is_empty() {
                return;
            }
            for effect in effects {
                self.handle(effect, env, rt);
            }
            for event in events {
                let command = self.app.update(event, &mut self.model);
                self.commands.push(command);
            }
        }
        panic!("the core did not settle");
    }

    fn handle(&mut self, effect: Effect, env: &TestEnv, rt: &tokio::runtime::Runtime) {
        match effect {
            Effect::Store(mut r) => {
                let out = self.store.execute(&r.operation);
                r.resolve(out).unwrap();
            }
            Effect::Io(mut r) => {
                let out = habits_ffi::io::execute(&r.operation);
                r.resolve(out).unwrap();
            }
            Effect::Time(mut r) => match r.operation {
                TimeOperation::Now => r
                    .resolve(TimeResult::Now {
                        epoch_ms: env.clock.now_ms(),
                        utc_offset_ms: 0,
                    })
                    .unwrap(),
                TimeOperation::After { .. } => self.timers.push(r),
            },
            Effect::Auth(mut r) => {
                let out = match &r.operation {
                    AuthOperation::Load => AuthResult::Session {
                        session: Some(self.session.clone()),
                    },
                    AuthOperation::Store { session } => {
                        self.session = session.clone();
                        AuthResult::Done
                    }
                    AuthOperation::SignIn { .. } | AuthOperation::SignOut => AuthResult::Done,
                };
                r.resolve(out).unwrap();
            }
            Effect::Http(mut r) => {
                let out = rt.block_on(perform(env, &r.operation));
                r.resolve(out).unwrap();
            }
            Effect::Render(_) | Effect::Notify(_) | Effect::Platform(_) | Effect::Widgets(_) => {}
        }
    }

    /// Fires every pending timer (the sync debounce among them).
    fn fire_timers(&mut self, env: &TestEnv, rt: &tokio::runtime::Runtime) {
        for mut timer in std::mem::take(&mut self.timers) {
            timer.resolve(TimeResult::Elapsed).unwrap();
        }
        self.settle(env, rt);
    }

    fn sync(&mut self, env: &TestEnv, rt: &tokio::runtime::Runtime) {
        self.send(Event::App(AppEvent::SyncRequested), env, rt);
        assert_eq!(
            self.app.view(&self.model).sync.state,
            SyncStateVm::Idle,
            "{:?}",
            self.model.sync.problem
        );
    }

    fn uuid_of(&self, name: &str) -> String {
        self.model
            .cache
            .habits
            .iter()
            .find(|h| h.name == name)
            .unwrap_or_else(|| panic!("no habit {name:?}"))
            .uuid
            .clone()
    }

    fn create(&mut self, name: &str, env: &TestEnv, rt: &tokio::runtime::Runtime) {
        self.send(Event::List(ListEvent::CreateHabit), env, rt);
        self.send(
            Event::Dialog(DialogEvent::HabitTypePicked { numerical: false }),
            env,
            rt,
        );
        self.send(Event::Edit(save(name)), env, rt);
    }
}

fn save(name: &str) -> EditEvent {
    EditEvent::Save {
        name: name.to_owned(),
        question: String::new(),
        notes: String::new(),
        category: String::new(),
        unit: String::new(),
        target: String::new(),
    }
}

/// The shell's HTTP client.
async fn perform(env: &TestEnv, req: &HttpRequest) -> HttpResult {
    let method = reqwest::Method::from_bytes(req.method.as_bytes()).unwrap();
    let mut builder = env.http.request(method, &req.url).body(req.body.clone());
    for h in &req.headers {
        builder = builder.header(&h.name, &h.value);
    }
    match builder.send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let headers = resp
                .headers()
                .iter()
                .map(|(k, v)| HttpHeader {
                    name: k.to_string(),
                    value: v.to_str().unwrap_or_default().to_owned(),
                })
                .collect();
            let body = resp.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
            HttpResult::Ok(HttpResponse {
                status,
                headers,
                body,
            })
        }
        Err(e) => HttpResult::Err(crux_http::HttpError::Io(e.to_string())),
    }
}

#[test]
fn two_cores_and_a_sim_device_converge_through_the_server() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let env = rt.block_on(TestEnv::start());
    let mut a = CoreDevice::open(&env, "idan", &rt);
    let mut b = CoreDevice::open(&env, "idan", &rt);
    let mut sim = env.device("idan", "sim");

    // A creates a habit and checks today; the debounce pushes it.
    a.create("Meditate", &env, &rt);
    let uuid = a.uuid_of("Meditate");
    let today = a.model.today;
    a.send(
        Event::List(ListEvent::CellLongPressed {
            uuid: uuid.clone(),
            date: today.0,
            x: 0.0,
            y: 0.0,
        }),
        &env,
        &rt,
    );
    a.fire_timers(&env, &rt);
    assert_eq!(a.model.replica.outbox_len, 0, "{:?}", a.model.sync);

    // B pulls it, then renames it (later on the shared clock).
    b.sync(&env, &rt);
    assert_eq!(b.uuid_of("Meditate"), uuid);
    env.clock.advance_ms(10_000);
    b.send(
        Event::List(ListEvent::HabitLongPressed { uuid: uuid.clone() }),
        &env,
        &rt,
    );
    b.send(Event::List(ListEvent::EditSelected), &env, &rt);
    b.send(Event::Edit(save("Meditate daily")), &env, &rt);
    b.sync(&env, &rt);

    // The testkit device marks yesterday as NO.
    rt.block_on(sim.sync()).unwrap();
    env.clock.advance_ms(10_000);
    sim.toggle(&uuid, today.minus(1), Entry::NO);
    rt.block_on(sim.sync()).unwrap();

    // A catches up with everything.
    a.sync(&env, &rt);
    b.sync(&env, &rt);
    let server = env.server_state("idan");
    assert_eq!(a.model.replica.state, server);
    assert_eq!(b.model.replica.state, server);
    env.assert_converged("idan", &[&sim]);
    let habit = server.habit(&uuid).unwrap();
    assert_eq!(habit.name.value, "Meditate daily");
    assert_eq!(
        a.model
            .cache
            .data(&uuid)
            .unwrap()
            .entries
            .get(today.minus(1))
            .value,
        Entry::NO
    );
    assert_eq!(
        a.model.cache.data(&uuid).unwrap().entries.get(today).value,
        Entry::YES_MANUAL
    );
}
