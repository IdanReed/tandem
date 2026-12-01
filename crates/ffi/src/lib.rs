//! The FFI surface over `habits-core`, exported with BoltFFI (ADR 0005).
//!
//! An [`EffectRouter`] wraps the Crux [`Core`]:
//! - `Store` requests go to the store worker ([`store::Store`] over
//!   `habits_store::DeviceStore`);
//! - `Io` requests go to the io worker ([`io::execute`] over `habits-io`);
//! - everything else is serialized (bincode) as the shell-facing [`Effect`]
//!   and handed to the shell through [`CruxShell::process_effects`].
//!
//! All effects reach the shell through that callback, asynchronously and
//! possibly from a Rust worker thread, so [`CoreFfi::update`] and
//! [`CoreFfi::resolve`] return nothing. Shells must hop to their UI thread.

pub mod io;
mod log;
pub mod store;
pub mod worker;

use std::{
    path::PathBuf,
    sync::{Arc, Weak},
};

use crux_core::{
    Core,
    bridge::{BincodeFfiFormat, EffectId},
    effects::{EffectRouter, Routes, routes::Serialized},
    macros::effect,
    render::RenderOperation,
};
use crux_http::protocol::HttpRequest;
use habits_core::Habits;
use habits_core::effects::{
    AuthOperation, IoOperation, IoResult, NotifyOperation, PlatformOperation, StoreOperation,
    StoreResult, TimeOperation, WidgetsOperation,
};

use crate::worker::{AfterPanic, Worker};

/// The effects a shell performs. This, not `habits_core::Effect`, is what
/// gets serialized and what gets foreign types, so Rust-handled effects
/// (`Store`, `Io`) never appear in shell code. Each shell-bound core effect
/// is mapped onto it explicitly in the routing closure below.
#[effect(facet_typegen)]
#[derive(Debug)]
pub enum Effect {
    Render(RenderOperation),
    Http(HttpRequest),
    Time(TimeOperation),
    Auth(AuthOperation),
    Notify(NotifyOperation),
    Platform(PlatformOperation),
    Widgets(WidgetsOperation),
}

/// Implemented by the shell.
///
/// `boltffi` parses the source without evaluating `#[cfg]`, so FFI-visible
/// signatures must not be cfg-dependent.
#[boltffi::export]
pub trait CruxShell: Send + Sync {
    /// Effects for the shell to perform: bincode `Vec<Request<Effect>>`.
    /// May be called on any thread.
    fn process_effects(&self, bytes: Vec<u8>);
}

#[derive(Clone)]
struct EffectRoutes {
    serialized: Arc<Serialized<Habits, Self, BincodeFfiFormat>>,
    router: Weak<EffectRouter<Habits, Self>>,
}

impl Routes<Habits> for EffectRoutes {
    fn new(router: Weak<EffectRouter<Habits, Self>>) -> Self {
        Self {
            serialized: Arc::new(Serialized::new(router.clone())),
            router,
        }
    }
}

/// The Rust-side workers, handed out of the route builder.
struct Workers {
    store: Arc<Worker<StoreOperation>>,
    io: Arc<Worker<IoOperation>>,
}

/// The core, as the shell sees it.
///
/// Dropping it (Kotlin: `close()`) finishes pending writes before returning.
pub struct CoreFfi {
    router: Arc<EffectRouter<Habits, EffectRoutes>>,
    workers: Workers,
}

impl Drop for CoreFfi {
    fn drop(&mut self) {
        self.workers.io.shutdown();
        self.workers.store.shutdown();
    }
}

#[boltffi::export]
#[allow(clippy::needless_pass_by_value)] // FFI signatures take owned values
impl CoreFfi {
    /// Create a core persisting to the SQLite file at `db_path` (created if
    /// missing, parent directories included). Send `AppEvent::Start` next.
    ///
    /// # Panics
    /// If a worker thread can't be spawned.
    pub fn new(shell: Arc<dyn CruxShell>, db_path: String) -> Self {
        let mut slot = None;
        let out = &mut slot;
        let router = EffectRouter::new(Core::new(), move |routes: EffectRoutes| {
            let path = PathBuf::from(db_path);
            // A panic answers its request with an error rather than killing
            // the thread (which would leave every later request unresolved).
            // The store may be mid-transaction then, so it stops for good;
            // io operations are independent, so that worker carries on.
            let store = Arc::new(Worker::spawn(
                "habits-store",
                routes.router.clone(),
                AfterPanic::Fail,
                move || store::Store::open(&path),
                store::Store::execute,
                StoreResult::Error,
            ));
            let io = Arc::new(Worker::spawn(
                "habits-io",
                routes.router.clone(),
                AfterPanic::Continue,
                || (),
                |(), op: &IoOperation| io::execute(op),
                IoResult::Failed,
            ));
            *out = Some(Workers {
                store: Arc::clone(&store),
                io: Arc::clone(&io),
            });

            move |effect| {
                let to_shell = match effect {
                    habits_core::Effect::Store(request) => return store.handle(request),
                    habits_core::Effect::Io(request) => return io.handle(request),
                    habits_core::Effect::Render(r) => Effect::Render(r),
                    habits_core::Effect::Http(r) => Effect::Http(r),
                    habits_core::Effect::Time(r) => Effect::Time(r),
                    habits_core::Effect::Auth(r) => Effect::Auth(r),
                    habits_core::Effect::Notify(r) => Effect::Notify(r),
                    habits_core::Effect::Platform(r) => Effect::Platform(r),
                    habits_core::Effect::Widgets(r) => Effect::Widgets(r),
                };
                let bytes = routes
                    .serialized
                    .serialize(to_shell)
                    .expect("shell-bound requests always serialize");
                shell.process_effects(bytes);
            }
        });
        let workers = slot.expect("EffectRouter::new runs the route builder");
        Self { router, workers }
    }

    /// Send a bincode-serialized `Event`.
    ///
    /// # Panics
    /// If `event` is not a valid serialized `Event` (a shell bug).
    pub fn update(&self, event: &[u8]) {
        self.router
            .routes
            .serialized
            .update(event)
            .expect("shell sent an undecodable event");
    }

    /// Resolve the request `effect_id` with a bincode-serialized output.
    ///
    /// # Panics
    /// If the id is unknown or already resolved, or `output` doesn't decode.
    pub fn resolve(&self, effect_id: u32, output: &[u8]) {
        self.router
            .routes
            .serialized
            .resolve(EffectId(effect_id), output)
            .expect("shell resolved an unknown request or sent an undecodable output");
    }

    /// The current `ViewModel`, bincode-serialized.
    ///
    /// # Panics
    /// Never in practice: a `ViewModel` always serializes.
    #[must_use]
    pub fn view(&self) -> Vec<u8> {
        self.router
            .routes
            .serialized
            .view()
            .expect("a ViewModel always serializes")
    }
}
