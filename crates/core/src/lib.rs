//! The Crux app core (`habits-core`). It owns every behaviour of the app —
//! the list screen, editing, settings, import/export, reminders, widgets and
//! sync — and exposes a [`ViewModel`] that shells render without logic.
//!
//! Architecture: `docs/adr/0005-core-architecture.md`; guide: `docs/core.md`.
//!
//! - Effects ([`effects::Effect`]): `Store` and `Io` are handled in Rust by
//!   `habits-ffi`; `Render`, `Http`, `Time`, `Auth`, `Notify`, `Platform` and
//!   `Widgets` go to the shell.
//! - State ([`model::Model`]): the `ReplicaState` and HLC of ADR 0004, a
//!   per-habit cache of computed data, preferences, navigation and per-screen
//!   UI state.
//! - Every multi-step flow is a chain of single-await requests and internal
//!   events (Crux #577).

pub mod credits;
pub mod effects;
pub mod event;
pub mod format;
pub mod model;
pub mod prefs;
pub mod strings;
pub mod view_model;
pub mod views;

mod app;
mod cmd;
mod dialogs;
mod edits;
mod hints;
mod io_flows;
mod reminders;
mod screens;
mod sync;
mod widgets;

#[cfg(test)]
mod tests;

use crux_core::{App, Command, render::render};

pub use effects::Effect;
pub use event::{Event, Internal};
pub use model::Model;
pub use sync::{HttpOutcome, TokenResponse};
pub use view_model::ViewModel;

use crate::event::{AppEvent, PlatformKind};
use crate::model::Phase;

#[derive(Default)]
pub struct Habits;

impl App for Habits {
    type Event = Event;
    type Model = Model;
    type ViewModel = ViewModel;
    type Effect = Effect;

    fn update(&self, event: Event, model: &mut Model) -> Command<Effect, Event> {
        let command = dispatch(event, model);
        let persist = cmd::persist_prefs(model);
        screens::list::prune_selection(model);
        command.and(persist).and(render())
    }

    fn view(&self, model: &Model) -> ViewModel {
        screens::view(model)
    }
}

fn dispatch(event: Event, model: &mut Model) -> Command<Effect, Event> {
    if model.phase != Phase::Ready {
        match event {
            Event::Internal(internal) => return app::internal(*internal, model),
            Event::App(AppEvent::Start { platform }) => return app::start(platform, model),
            Event::App(AppEvent::SystemThemeChanged { dark }) => {
                model.system_dark = dark;
                return Command::done();
            }
            // The cold start's resume: one is enough (one backup per resume).
            e @ Event::App(AppEvent::Foreground) => {
                if !model
                    .queued
                    .iter()
                    .any(|q| matches!(q, Event::App(AppEvent::Foreground)))
                {
                    model.queued.push(e);
                }
                return Command::done();
            }
            // Actions that can arrive on a cold start (a widget tap, a
            // notification button, a picked file, a background sync) wait
            // for the load.
            e @ (Event::Notification(_)
            | Event::Widget(_)
            | Event::ImportData(_)
            | Event::App(AppEvent::SyncRequested)) => {
                model.queued.push(e);
                return Command::done();
            }
            // The UI shows a loading state; nothing else can be acted on.
            _ => return Command::done(),
        }
    }
    match event {
        Event::Internal(internal) => app::internal(*internal, model),
        Event::App(e) => app::update(e, model),
        Event::List(e) => screens::list::update(e, model),
        Event::Dialog(e) => dialogs::update(e, model),
        Event::Edit(e) => screens::edit::update(e, model),
        Event::Detail(e) => screens::detail::update(e, model),
        Event::Settings(e) => screens::settings::update(e, model),
        Event::ImportData(e) => io_flows::on_import_event(e, model),
        Event::Notification(e) => reminders::update(e, model),
        Event::Widget(e) => widgets::update(e, model),
        Event::Intro(e) => screens::intro::update(e, model),
    }
}

/// Whether the shell is the Android app (for Android-only settings).
pub(crate) fn is_android(model: &Model) -> bool {
    model.platform_kind() == PlatformKind::Android
}
