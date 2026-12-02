//! Lifecycle: startup, foreground, back, the clock and timers, and routing of
//! internal events to the flows that own them.

use crux_core::Command;

use crate::cmd::{self, Cmd};
use crate::effects::{AuthOperation, StoreOperation, StoreResult, TimeResult};
use crate::event::{AppEvent, Internal, PlatformInfo, TimerKind};
use crate::model::{Model, Now, Pending, Phase, Replica, Route};
use crate::prefs::{Prefs, keys};
use crate::{edits, hints, io_flows, reminders, strings, sync, widgets};

pub fn start(platform: PlatformInfo, model: &mut Model) -> Cmd {
    if model.phase != crate::model::Phase::Booting {
        return Command::done();
    }
    model.system_dark = platform.system_dark;
    model
        .prefs
        .set_locale_first_weekday(platform.locale_first_weekday);
    model.platform = Some(platform);
    model.phase = Phase::Loading;
    if model.nav.is_empty() {
        model.nav.push(Route::List);
    }
    load()
}

fn load() -> Cmd {
    cmd::store(
        StoreOperation::Load {
            pref_keys: keys::ALL.iter().map(|k| (*k).to_owned()).collect(),
        },
        Internal::Loaded,
    )
}

pub fn update(event: AppEvent, model: &mut Model) -> Cmd {
    match event {
        AppEvent::Start { .. } => Command::done(),
        AppEvent::Foreground => cmd::now(Pending::Refresh),
        AppEvent::SystemThemeChanged { dark } => {
            model.system_dark = dark;
            Command::done()
        }
        AppEvent::Back => back(model),
        AppEvent::SyncRequested => sync::trigger(model),
    }
}

/// System back.
fn back(model: &mut Model) -> Cmd {
    if model.dialog.is_some() {
        model.dialog = None;
        return Command::done();
    }
    match model.top() {
        Route::List => {
            if model.list.search.is_some() {
                model.list.search = None;
            } else if !model.list.selection.is_empty() {
                model.list.selection.clear();
            }
        }
        Route::Edit => {
            model.edit = None;
            model.nav.pop();
        }
        Route::Detail { .. } if model.history_editor => model.history_editor = false,
        _ => {
            model.nav.pop();
            model.history_editor = false;
        }
    }
    Command::done()
}

/// Every internal event, routed to its flow.
pub fn internal(event: Internal, model: &mut Model) -> Cmd {
    match event {
        Internal::Loaded(result) => loaded(result, model),
        Internal::Now(time, pending) => on_now(time, pending, model),
        Internal::LocalSaved(result) | Internal::PrefSaved(result) => {
            if let StoreResult::Error(_) = result {
                cmd::message(strings::SAVE_FAILED)
            } else {
                Command::done()
            }
        }
        Internal::Timer(kind, generation) => on_timer(kind, generation, model),
        Internal::AuthLoaded(r) => sync::on_auth_loaded(r, model),
        Internal::SignedIn(r) => sync::on_signed_in(r, model),
        Internal::SessionStored(_) => Command::done(),
        Internal::SignedOut(_) => sync::on_signed_out(model),
        Internal::ResetDone(r) => reloaded(r, model),
        Internal::OutboxRead(tag, r) => sync::on_outbox(tag, r, model),
        Internal::SyncResponse(tag, r) => sync::on_response(tag, r, model),
        Internal::RemoteApplied(tag, r) => sync::on_remote_applied(tag, r, model),
        Internal::Acked(tag, r) => sync::on_acked(tag, r, model),
        Internal::TokenRefreshed(tag, r) => sync::on_token_refreshed(tag, r, model),
        Internal::Imported(r) => io_flows::on_imported(r, model),
        Internal::ImportFileDeleted(_) => Command::done(),
        Internal::Exported(r) => io_flows::on_exported(r, model),
        Internal::BackupsListed(r) => io_flows::on_backups_listed(r, model),
        Internal::BackupPruned { write } => io_flows::on_backup_pruned(write, model),
        Internal::BackupWritten(_) => io_flows::finish_auto_backup(model),
        Internal::BackupFolderPruned { folder, write } => {
            io_flows::on_backup_folder_pruned(folder, write, model)
        }
        Internal::BackupFolderPicked(r) => io_flows::on_backup_folder_picked(r, model),
        Internal::BackupFolderListed { folder, result } => {
            io_flows::on_backup_folder_listed(folder, result, model)
        }
        Internal::BackupStaged {
            purpose,
            folder,
            result,
        } => io_flows::on_backup_staged(purpose, folder, result, model),
        Internal::BackupCopied {
            purpose,
            staged,
            result,
        } => io_flows::on_backup_copied(purpose, staged, result),
        Internal::StagedBackupDeleted { purpose, copied } => {
            io_flows::on_staged_backup_deleted(purpose, copied, model)
        }
    }
}

fn loaded(result: StoreResult, model: &mut Model) -> Cmd {
    apply_snapshot(result, model).and(cmd::now(Pending::Startup))
}

/// After sign-out's `Store::Reset`: the (empty) replica replaces the old one.
fn reloaded(result: StoreResult, model: &mut Model) -> Cmd {
    let problem = apply_snapshot(result, model);
    // The old account's data is gone: a sign-in may start now.
    model.account.signing_out = false;
    model.cache.rebuild(&model.replica.state, model.clock());
    Command::all([problem, resumed(model)])
}

/// Installs a loaded replica and preferences; an error message if the
/// database is unusable.
fn apply_snapshot(result: StoreResult, model: &mut Model) -> Cmd {
    let mut problem = Command::done();
    match result {
        StoreResult::Loaded(snapshot) => {
            let snapshot = *snapshot;
            // A fresh store's last HLC is `Hlc::ZERO` (node 0): the clock is
            // always this install's node.
            let mut clock = habits_sync::HlcClock::restore(habits_sync::Hlc {
                node: snapshot.node,
                ..snapshot.last_hlc
            });
            let newest = snapshot.state.max_hlc();
            if newest > clock.last() {
                clock.observe(newest, 0);
            }
            model.replica = Replica {
                state: snapshot.state,
                clock,
                cursor: snapshot.cursor,
                server_id: snapshot.server_id,
                outbox_len: snapshot.outbox_len,
            };
            let mut prefs = Prefs::from_values(snapshot.prefs);
            if let Some(p) = &model.platform {
                prefs.set_locale_first_weekday(p.locale_first_weekday);
            }
            model.prefs = prefs;
        }
        // An unusable database: run unpersisted rather than not at all
        // (with a placeholder node id, as HLCs need one).
        _ => {
            model.replica = Replica {
                clock: habits_sync::HlcClock::new(1),
                ..Replica::default()
            };
            problem = cmd::message(strings::SAVE_FAILED);
        }
    }
    // Derived data of the replica that was replaced.
    model.cache = crate::model::HabitCache::default();
    // Upstream's adapter reads the default orders once (bogus names are
    // rewritten by the getters).
    model.list.sort.primary = model.prefs.default_primary_order();
    model.list.sort.secondary = model.prefs.default_secondary_order();
    model.sync.last_synced_ms = model.prefs.last_sync_ms();
    problem
}

/// Applies a wall-clock reading; recomputes everything if the day changed.
pub fn set_now(time: TimeResult, model: &mut Model) {
    let TimeResult::Now {
        epoch_ms,
        utc_offset_ms,
    } = time
    else {
        return;
    };
    let now = Now {
        epoch_ms,
        utc_offset_ms,
    };
    model.now = Some(now);
    let today = now.today(model.prefs.midnight_delay_hours());
    let clock = habits_domain::Clock::new(today, model.first_weekday());
    if model.cache.clock != Some(clock) {
        model.today = today;
        model.cache.rebuild(&model.replica.state, clock);
    }
}

/// Recompute everything after a preference that feeds the clock changed.
pub fn clock_changed(model: &mut Model) {
    if let Some(now) = model.now {
        model.today = now.today(model.prefs.midnight_delay_hours());
    }
    let clock = model.clock();
    model.cache.rebuild(&model.replica.state, clock);
}

fn on_now(time: TimeResult, pending: Pending, model: &mut Model) -> Cmd {
    let before = (model.now.map(|n| n.utc_offset_ms), model.today);
    set_now(time, model);
    // Start, refresh and the midnight timer arm the timer themselves. Any
    // other reading on another day or in another time zone (travel, a DST
    // change) than the last one means the timer was armed for a boundary
    // that has passed or moved: act as if it had just fired, which re-arms
    // it from this reading.
    let catch_up = (model.now.map(|n| n.utc_offset_ms), model.today) != before
        && !matches!(
            pending,
            Pending::Startup | Pending::Refresh | Pending::Midnight
        );
    let command = match pending {
        Pending::Startup => ready(model),
        Pending::Refresh => foreground(model),
        Pending::Midnight => new_day(model),
        Pending::Edit(edit) => edits::apply(*edit, model),
        Pending::ExportDb => io_flows::export_db(model),
        Pending::ExportCsv { selected } => io_flows::export_csv(selected, model),
        Pending::AutoBackup => io_flows::auto_backup(model),
        Pending::Sync(tag) => sync::start_round(tag, model),
        Pending::Reschedule => {
            reminders::prune_snoozes(model);
            reminders::schedule_all(model)
        }
        Pending::Snooze { habit, minutes, at } => reminders::snooze(&habit, minutes, at, model),
    };
    if catch_up {
        command.and(new_day(model))
    } else {
        command
    }
}

/// MidnightTimer listeners: the list refreshes (render); widgets and the
/// reminder plan move to the new day; the timer waits for the next one.
fn new_day(model: &mut Model) -> Cmd {
    reminders::prune_snoozes(model);
    Command::all([
        midnight_timer(model),
        widgets::push(model),
        reminders::schedule_all(model),
    ])
}

/// Loaded: upstream `onStartup` and `onResume`, then the queued actions.
fn ready(model: &mut Model) -> Cmd {
    model.phase = Phase::Ready;
    // `set_now` has just built the cache from the loaded replica (it was
    // emptied with the old one), unless the clock reading failed.
    if model.cache.clock != Some(model.clock()) {
        model.cache.rebuild(&model.replica.state, model.clock());
    }
    // ListHabitsBehavior.onStartup.
    model.prefs.increment_launch_count();
    if model.prefs.is_first_run() {
        model.prefs.set_first_run(false);
        model.prefs.update_last_hint(-1, model.today);
        model.nav.push(Route::Intro);
    }
    // HintView attaches with the list screen: HintPresenter.initial().
    model.list.hint = hints::initial(&mut model.prefs, model.today);

    // No automatic backup: upstream's runs on resume (`onResume`), and the
    // shell sends `Foreground` for that, also on a cold start (queued while
    // loading). A start without one (a widget tap, a background sync) makes
    // none, as upstream.
    let mut commands = vec![
        cmd::auth(AuthOperation::Load, Internal::AuthLoaded),
        midnight_timer(model),
        reminders::schedule_all(model),
        widgets::push(model),
    ];
    for event in std::mem::take(&mut model.queued) {
        commands.push(Command::event(event));
    }
    Command::all(commands)
}

/// Upstream `ListHabitsActivity.onResume` (`AppEvent::Foreground`):
/// [`resumed`] and the automatic backup.
fn foreground(model: &mut Model) -> Cmd {
    let refresh = resumed(model);
    refresh.and(io_flows::auto_backup(model))
}

/// Refresh, reminders, widgets; plus a sync. Also after sign-out's reload,
/// which is not a resume (no backup).
fn resumed(model: &mut Model) -> Cmd {
    reminders::prune_snoozes(model);
    Command::all([
        midnight_timer(model),
        reminders::schedule_all(model),
        widgets::push(model),
        sync::trigger(model),
    ])
}

/// The largest UTC offset change of a DST transition (an hour, in every zone
/// that still has DST; Lord Howe's is half that).
const DST_SHIFT_MS: u64 = 3_600_000;

/// Upstream `MidnightTimer`: refresh when the next day starts.
///
/// The wait is counted in the current UTC offset: the core doesn't know the
/// zone's rules. Without the midnight delay the day starts at midnight,
/// before or at every DST change, so that is exact. With it the day starts
/// at 03:00, after the usual 01:00–02:00 changes, and a spring-forward night
/// would make the wait an hour too long. So with the delay the timer wakes
/// an hour early; that reading has the new offset, and the timer is armed
/// again from it (an early wake changes nothing else).
fn midnight_timer(model: &mut Model) -> Cmd {
    let Some(now) = model.now else {
        return Command::done();
    };
    let delay = model.prefs.midnight_delay_hours();
    let mut millis = now.millis_until_tomorrow(delay);
    if delay > 0 && millis > DST_SHIFT_MS {
        millis -= DST_SHIFT_MS;
    }
    cmd::timer(model, TimerKind::Midnight, millis)
}

fn on_timer(kind: TimerKind, generation: u64, model: &mut Model) -> Cmd {
    if model.timers.current(kind) != generation {
        return Command::done();
    }
    match kind {
        TimerKind::Midnight => cmd::now(Pending::Midnight),
        TimerKind::SyncDebounce | TimerKind::SyncRetry | TimerKind::SyncPeriodic => {
            sync::on_timer(kind, model)
        }
    }
}

/// Drop screens of a habit that no longer exists (deleted here or remotely).
pub fn close_routes_for_missing(model: &mut Model) {
    let cache = &model.cache;
    model
        .nav
        .retain(|r| !matches!(r, Route::Detail { uuid } if cache.habit(uuid).is_none()));
    if model.nav.is_empty() {
        model.nav.push(Route::List);
    }
    if !matches!(model.top(), Route::Detail { .. }) {
        model.history_editor = false;
    }
}
