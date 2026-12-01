//! The FFI surface over `habits-core`, exported with BoltFFI.
//!
//! An [`EffectRouter`] wraps the Crux [`Core`]: `Store` requests go to a Rust
//! SQLite worker ([`store::StoreHandler`]); everything else is serialized
//! (bincode) and handed to the shell through [`CruxShell::process_effects`].
//!
//! All effects reach the shell through that callback, asynchronously and
//! possibly from a Rust worker thread, so [`CoreFfi::update`] and
//! [`CoreFfi::resolve`] return nothing. Shells must hop to their UI thread.

pub mod store;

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
use habits_core::Habits;

use crate::store::StoreHandler;

/// The effects a shell performs. This, not `habits_core::Effect`, is what
/// gets serialized and what gets foreign types, so Rust-handled effects
/// (`Store`) never appear in shell code. Each shell-bound core effect is
/// mapped onto it explicitly in the routing closure below.
#[effect(facet_typegen)]
#[derive(Debug)]
pub enum Effect {
    Render(RenderOperation),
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

/// The core, as the shell sees it.
///
/// Dropping it (Kotlin: `close()`) flushes pending writes before returning.
pub struct CoreFfi {
    router: Arc<EffectRouter<Habits, EffectRoutes>>,
    store: Arc<StoreHandler>,
}

impl Drop for CoreFfi {
    fn drop(&mut self) {
        self.store.shutdown();
    }
}

#[boltffi::export]
#[allow(clippy::needless_pass_by_value)] // FFI signatures take owned values
impl CoreFfi {
    /// Create a core persisting to the SQLite file at `db_path` (created if
    /// missing, parent directories included). Send `Event::Start` next.
    ///
    /// # Panics
    /// If the store worker thread can't be spawned.
    pub fn new(shell: Arc<dyn CruxShell>, db_path: String) -> Self {
        let mut store_slot = None;
        let store_out = &mut store_slot;
        let router = EffectRouter::new(Core::new(), move |routes: EffectRoutes| {
            let store = Arc::new(StoreHandler::spawn(
                PathBuf::from(db_path),
                routes.router.clone(),
            ));
            *store_out = Some(Arc::clone(&store));

            move |effect| match effect {
                habits_core::Effect::Store(request) => store.handle(request),
                habits_core::Effect::Render(request) => {
                    let bytes = routes
                        .serialized
                        .serialize(Effect::Render(request))
                        .expect("a Render request always serializes");
                    shell.process_effects(bytes);
                }
            }
        });
        let store = store_slot.expect("EffectRouter::new runs the route builder");

        Self { router, store }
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
