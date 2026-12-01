//! The Crux app core. It owns all behaviour; shells only render the
//! [`ViewModel`] and perform effects.
//!
//! M0/S2 walking skeleton: a counter persisted through a custom [`Store`]
//! effect. `Store` never reaches the shells: `habits-ffi` routes it to a Rust
//! SQLite handler via Crux's `EffectRouter`. Only `Render` crosses the FFI.
//!
//! [`Store`]: Effect::Store

use crux_core::{
    App, Command,
    capability::Operation,
    macros::effect,
    render::{RenderOperation, render},
};
use facet::Facet;
use serde::{Deserialize, Serialize};

pub mod views;

/// Store key under which the counter is persisted.
pub const COUNT_KEY: &str = "count";

/// What the view shows until the persisted count has been loaded.
pub const LOADING: &str = "…";

/// A key-value persistence request. Handled in Rust (see `habits-ffi`), so the
/// shells never see it.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum StoreOperation {
    /// Read the value stored under `key`.
    Get { key: String },
    /// Insert or replace the value stored under `key`.
    Put { key: String, value: Vec<u8> },
}

/// The outcome of a [`StoreOperation`].
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum StoreResult {
    /// Reply to `Get`: the stored bytes, or `None` if the key is absent.
    Value { value: Option<Vec<u8>> },
    /// Reply to `Put`: the value was written.
    Written,
    /// The store could not be opened, read or written.
    Error { message: String },
}

impl Operation for StoreOperation {
    type Output = StoreResult;
}

/// Events the shell sends, plus internal events the core sends itself.
///
/// Internal variants are last and `skip`ped, so they get no foreign type and
/// the shell-visible variant indices never shift.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum Event {
    /// Sent once by the shell when it creates the core: loads persisted state.
    Start,
    Increment,
    Decrement,
    Reset,

    // ── internal ──
    /// The persisted count arrived from the store.
    #[serde(skip)]
    #[facet(skip)]
    Loaded(StoreResult),
}

#[effect(facet_typegen)]
#[derive(Debug)]
pub enum Effect {
    Render(RenderOperation),
    Store(StoreOperation),
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Model {
    count: i64,
    /// False until the persisted count is in. Edits before that are dropped,
    /// so a late `Loaded` can never clobber (or be clobbered by) a fresh edit.
    loaded: bool,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ViewModel {
    /// The count, formatted for display.
    pub count: String,
}

#[derive(Default)]
pub struct Habits;

impl App for Habits {
    type Event = Event;
    type Model = Model;
    type ViewModel = ViewModel;
    type Effect = Effect;

    fn update(&self, event: Event, model: &mut Model) -> Command<Effect, Event> {
        match event {
            Event::Start => Command::request_from_shell(StoreOperation::Get {
                key: COUNT_KEY.to_owned(),
            })
            .then_send(Event::Loaded),
            Event::Loaded(result) => {
                model.count = match result {
                    StoreResult::Value { value: Some(bytes) } => decode_count(&bytes).unwrap_or(0),
                    // Absent key (first run), or an unreadable store: start from zero.
                    StoreResult::Value { value: None }
                    | StoreResult::Written
                    | StoreResult::Error { .. } => 0,
                };
                model.loaded = true;
                render()
            }
            Event::Increment | Event::Decrement | Event::Reset if !model.loaded => Command::done(),
            Event::Increment => change(model, model.count.saturating_add(1)),
            Event::Decrement => change(model, model.count.saturating_sub(1)),
            Event::Reset => change(model, 0),
        }
    }

    fn view(&self, model: &Model) -> ViewModel {
        ViewModel {
            count: if model.loaded {
                model.count.to_string()
            } else {
                LOADING.to_owned()
            },
        }
    }
}

/// Apply a new count, re-render, and persist it.
fn change(model: &mut Model, count: i64) -> Command<Effect, Event> {
    model.count = count;
    // The `Put` reply is ignored: a failed write only loses this one value,
    // and the next change retries. M2's real store surfaces write errors.
    let persist = Command::request_from_shell(StoreOperation::Put {
        key: COUNT_KEY.to_owned(),
        value: encode_count(count),
    })
    .build();
    render().and(persist)
}

/// The persisted encoding of the count: 8 bytes, little-endian.
#[must_use]
pub fn encode_count(count: i64) -> Vec<u8> {
    count.to_le_bytes().to_vec()
}

/// Inverse of [`encode_count`]; `None` for anything that isn't 8 bytes.
#[must_use]
pub fn decode_count(bytes: &[u8]) -> Option<i64> {
    <[u8; 8]>::try_from(bytes).ok().map(i64::from_le_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded(count: i64) -> Model {
        Model {
            count,
            loaded: true,
        }
    }

    fn put(count: i64) -> StoreOperation {
        StoreOperation::Put {
            key: COUNT_KEY.to_owned(),
            value: encode_count(count),
        }
    }

    #[test]
    fn start_reads_the_count_from_the_store() {
        let app = Habits;
        let mut model = Model::default();

        let mut cmd = app.update(Event::Start, &mut model);

        let mut request = cmd.effects().next().unwrap().expect_store();
        assert_eq!(
            request.operation,
            StoreOperation::Get {
                key: COUNT_KEY.to_owned()
            }
        );
        assert!(cmd.effects().next().is_none(), "Start must not render yet");

        let stored = StoreResult::Value {
            value: Some(encode_count(5)),
        };
        request.resolve(stored.clone()).unwrap();

        let event = cmd.events().next().unwrap();
        assert_eq!(event, Event::Loaded(stored));
        assert!(cmd.is_done());

        app.update(event, &mut model).expect_only_render();
        assert_eq!(model, loaded(5));
        assert_eq!(app.view(&model).count, "5");
    }

    #[test]
    fn first_run_with_empty_store_shows_zero() {
        let app = Habits;
        let mut model = Model::default();

        app.update(
            Event::Loaded(StoreResult::Value { value: None }),
            &mut model,
        )
        .expect_only_render();

        assert_eq!(model, loaded(0));
        assert_eq!(app.view(&model).count, "0");
    }

    #[test]
    fn unreadable_store_or_garbage_falls_back_to_zero() {
        let app = Habits;
        for result in [
            StoreResult::Error {
                message: "disk on fire".to_owned(),
            },
            StoreResult::Value {
                value: Some(vec![1, 2, 3]),
            },
        ] {
            let mut model = Model::default();
            app.update(Event::Loaded(result), &mut model)
                .expect_only_render();
            assert_eq!(model, loaded(0));
        }
    }

    #[test]
    fn shows_placeholder_until_loaded() {
        let app = Habits;
        assert_eq!(app.view(&Model::default()).count, LOADING);
    }

    #[test]
    fn edits_before_load_are_dropped() {
        let app = Habits;
        let mut model = Model::default();

        for event in [Event::Increment, Event::Decrement, Event::Reset] {
            let mut cmd = app.update(event, &mut model);
            assert!(cmd.is_done(), "no render, no write before load");
        }
        assert_eq!(model, Model::default());
    }

    #[test]
    fn increment_renders_and_persists() {
        let app = Habits;
        let mut model = loaded(1);

        app.update(Event::Increment, &mut model)
            .expect_render()
            .expect_only_store_with(|op| assert_eq!(op, &put(2)));

        assert_eq!(app.view(&model).count, "2");
    }

    #[test]
    fn decrement_renders_and_persists() {
        let app = Habits;
        let mut model = loaded(0);

        app.update(Event::Decrement, &mut model)
            .expect_render()
            .expect_only_store_with(|op| assert_eq!(op, &put(-1)));

        assert_eq!(app.view(&model).count, "-1");
    }

    #[test]
    fn reset_renders_and_persists_zero() {
        let app = Habits;
        let mut model = loaded(42);

        app.update(Event::Reset, &mut model)
            .expect_render()
            .expect_only_store_with(|op| assert_eq!(op, &put(0)));

        assert_eq!(app.view(&model).count, "0");
    }

    #[test]
    fn write_reply_is_absorbed() {
        let app = Habits;
        let mut model = loaded(0);

        let mut cmd = app.update(Event::Increment, &mut model);
        let mut effects = cmd.effects();
        let _render = effects.next().unwrap().expect_render();
        let mut write = effects.next().unwrap().expect_store();
        drop(effects);

        write.resolve(StoreResult::Written).unwrap();
        assert!(cmd.events().next().is_none());
        assert!(cmd.is_done());
    }

    #[test]
    fn count_saturates_instead_of_overflowing() {
        let app = Habits;

        let mut model = loaded(i64::MAX);
        let _ = app.update(Event::Increment, &mut model);
        assert_eq!(model, loaded(i64::MAX));

        let mut model = loaded(i64::MIN);
        let _ = app.update(Event::Decrement, &mut model);
        assert_eq!(model, loaded(i64::MIN));
    }

    #[test]
    fn count_encoding_round_trips() {
        for n in [0, 1, -1, 2, i64::MAX, i64::MIN] {
            assert_eq!(decode_count(&encode_count(n)), Some(n));
        }
        assert_eq!(decode_count(&[]), None);
        assert_eq!(decode_count(&[0; 9]), None);
    }
}
