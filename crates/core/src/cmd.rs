//! Command builders. Each request is a single-await task that answers with
//! one internal event (ADR 0005 task discipline).

use crux_core::Command;

use crate::effects::{
    AuthOperation, AuthResult, Effect, IoOperation, IoResult, NotifyOperation, PlatformOperation,
    PlatformResult, StoreOperation, StoreResult, TimeOperation, TimeResult, WidgetsOperation,
};
use crate::event::{Event, Internal, TimerKind};
use crate::model::{Model, Pending};

pub type Cmd = Command<Effect, Event>;

pub fn store(
    op: StoreOperation,
    then: impl FnOnce(StoreResult) -> Internal + Send + 'static,
) -> Cmd {
    Command::request_from_shell(op).then_send(move |r| Event::internal(then(r)))
}

pub fn io(op: IoOperation, then: impl FnOnce(IoResult) -> Internal + Send + 'static) -> Cmd {
    Command::request_from_shell(op).then_send(move |r| Event::internal(then(r)))
}

/// A platform operation the shell answers (the public backup folder's).
pub fn platform_request(
    op: PlatformOperation,
    then: impl FnOnce(PlatformResult) -> Internal + Send + 'static,
) -> Cmd {
    Command::request_from_shell(op).then_send(move |r| Event::internal(then(r)))
}

pub fn auth(op: AuthOperation, then: fn(AuthResult) -> Internal) -> Cmd {
    Command::request_from_shell(op).then_send(move |r| Event::internal(then(r)))
}

/// Ask for the time, then continue with `pending`.
pub fn now(pending: Pending) -> Cmd {
    Command::request_from_shell(TimeOperation::Now)
        .then_send(move |t: TimeResult| Event::internal(Internal::Now(t, pending)))
}

/// Arm a timer; its expiry carries the generation it was armed with.
pub fn timer(model: &mut Model, kind: TimerKind, millis: u64) -> Cmd {
    let generation = model.timers.bump(kind);
    Command::request_from_shell(TimeOperation::After { millis })
        .then_send(move |_| Event::internal(Internal::Timer(kind, generation)))
}

pub fn platform(op: PlatformOperation) -> Cmd {
    Command::notify_shell(op).into()
}

pub fn notify(op: NotifyOperation) -> Cmd {
    Command::notify_shell(op).into()
}

pub fn widgets(op: WidgetsOperation) -> Cmd {
    Command::notify_shell(op).into()
}

/// Upstream `showMessage`.
pub fn message(text: impl Into<String>) -> Cmd {
    platform(PlatformOperation::ShowMessage { text: text.into() })
}

/// `Store::SetPref` for every preference written during this update.
pub fn persist_prefs(model: &mut Model) -> Cmd {
    let writes = model.prefs.take_writes();
    if model.platform.is_none() {
        // Nothing to persist into before `Start` (tests poking prefs).
        return Command::done();
    }
    Command::all(
        writes
            .into_iter()
            .map(|(key, value)| store(StoreOperation::SetPref { key, value }, Internal::PrefSaved)),
    )
}
