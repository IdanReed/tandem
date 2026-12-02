//! Import, export and automatic backups (upstream `ImportDataTask`,
//! `ExportDBTask`, `ExportCSVTask`, `AutoBackup`). The Io effect is answered
//! here; `habits-io` itself is tested in `crates/io` and through the FFI.

use habits_domain::testing::HabitFixtures;
use habits_domain::{Entry, Habit, PaletteColor};

use super::harness::{DAY_MS, Shell, default_io};
use crate::effects::{BackupFile, ImportStep, IoOperation, IoResult, PlatformOperation};
use crate::event::{AppEvent, Event, ImportEvent, SettingKey, SettingsEvent};
use crate::io_flows::{BACKUPS_KEPT, backup_plan};
use crate::strings;

fn shell_with_short_habit() -> (Shell, Habit) {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .start();
    (shell, habit.habit)
}

fn pick(shell: &mut Shell, path: &str) {
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::ImportData,
    }));
    shell.send(Event::ImportData(ImportEvent::FilePicked {
        path: Some(path.to_owned()),
    }));
}

fn new_habit(uuid: &str, name: &str) -> Habit {
    let mut h = Habit::new(uuid);
    h.name = name.to_owned();
    h.color = PaletteColor(4);
    h
}

#[test]
fn import_applies_the_plan_as_local_changes() {
    let (mut shell, existing) = shell_with_short_habit();
    let today = shell.today();
    pick(&mut shell, "/data/cache/import123");
    // The existing habits and their original entries go to the planner.
    let Some(IoOperation::ImportLoopDb {
        path,
        existing: sent,
    }) = shell.io_log.last().cloned()
    else {
        panic!("an import request");
    };
    assert_eq!(path, "/data/cache/import123");
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0.uuid, existing.uuid);
    assert_eq!(sent[0].1.len(), 10);

    let mut renamed = existing.clone();
    renamed.name = "Wake up at 5".to_owned();
    let outbox = shell.store.outbox.len();
    shell.resolve_io(|_| {
        IoResult::Imported(vec![
            ImportStep {
                update: false,
                habit: new_habit("00000000000000000000000000000abc", "Imported"),
                entries: vec![Entry::with_notes(today, Entry::YES_MANUAL, "from file")],
            },
            ImportStep {
                update: true,
                habit: renamed.clone(),
                entries: vec![Entry::new(today.minus(20), Entry::YES_MANUAL)],
            },
        ])
    });
    assert_eq!(
        shell.habit("00000000000000000000000000000abc").name,
        "Imported"
    );
    assert_eq!(
        shell
            .original("00000000000000000000000000000abc", today)
            .notes,
        "from file"
    );
    assert_eq!(shell.habit(&existing.uuid).name, "Wake up at 5");
    assert_eq!(
        shell.original(&existing.uuid, today.minus(20)).value,
        Entry::YES_MANUAL
    );
    // Imported habits are appended; everything syncs.
    assert_eq!(shell.names_by_position(), ["Wake up at 5", "Imported"]);
    assert!(shell.store.outbox.len() > outbox);
    assert_eq!(shell.messages(), [strings::HABITS_IMPORTED]);
    // The temporary copy is deleted.
    assert!(shell.io_log.contains(&IoOperation::Delete {
        paths: vec!["/data/cache/import123".to_owned()]
    }));
}

#[test]
fn duplicate_uuids_fold_into_one_change_per_register() {
    let (mut shell, _) = shell_with_short_habit();
    let today = shell.today();
    pick(&mut shell, "/data/cache/dup");
    let uuid = "00000000000000000000000000000def";
    let outbox = shell.store.outbox.len();
    shell.resolve_io(|_| {
        IoResult::Imported(vec![
            ImportStep {
                update: false,
                habit: new_habit(uuid, "First"),
                entries: vec![Entry::new(today, Entry::NO)],
            },
            ImportStep {
                update: true,
                habit: new_habit(uuid, "Second"),
                entries: vec![Entry::new(today, Entry::YES_MANUAL)],
            },
        ])
    });
    assert_eq!(shell.habit(uuid).name, "Second");
    assert_eq!(shell.original(uuid, today).value, Entry::YES_MANUAL);
    let batch: Vec<_> = shell.store.outbox[outbox..]
        .iter()
        .map(|(_, c)| c)
        .collect();
    let names = batch
        .iter()
        .filter(|c| {
            matches!(
                c,
                habits_sync::Change::Habit {
                    field: habits_sync::HabitField::Name(_),
                    ..
                }
            )
        })
        .count();
    let values = batch
        .iter()
        .filter(|c| matches!(c, habits_sync::Change::EntryValue { .. }))
        .count();
    assert_eq!((names, values), (1, 1));
}

#[test]
fn reimporting_a_deleted_habit_brings_it_back() {
    let (mut shell, existing) = shell_with_short_habit();
    shell.send(Event::List(crate::event::ListEvent::HabitLongPressed {
        uuid: existing.uuid.clone(),
    }));
    shell.send(Event::List(crate::event::ListEvent::DeleteSelected));
    shell.send(Event::Dialog(crate::event::DialogEvent::Confirmed));
    assert!(shell.model.cache.habit(&existing.uuid).is_none());
    pick(&mut shell, "/data/cache/backup");
    shell.resolve_io(|_| {
        IoResult::Imported(vec![ImportStep {
            update: false,
            habit: existing.clone(),
            entries: Vec::new(),
        }])
    });
    assert_eq!(shell.habit(&existing.uuid).name, existing.name);
}

#[test]
fn import_errors() {
    let (mut shell, _) = shell_with_short_habit();
    pick(&mut shell, "/data/cache/a");
    shell.resolve_io(|_| IoResult::NotRecognized);
    pick(&mut shell, "/data/cache/b");
    shell.resolve_io(|_| IoResult::Failed("SQLite error".to_owned()));
    assert_eq!(
        shell.messages(),
        [strings::FILE_NOT_RECOGNIZED, strings::COULD_NOT_IMPORT]
    );
    // A cancelled picker does nothing.
    let requests = shell.io_log.len();
    shell.send(Event::ImportData(ImportEvent::FilePicked { path: None }));
    assert_eq!(shell.io_log.len(), requests);
}

#[test]
fn export_full_backup_and_share() {
    let (mut shell, existing) = shell_with_short_habit();
    shell.io_log.clear();
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::ExportDb,
    }));
    let Some(IoOperation::ExportLoopDb { path, habits }) = shell.io_log.last().cloned() else {
        panic!("a .db export");
    };
    assert_eq!(
        path,
        "/data/files/Backups/Loop Habits Backup 2015-01-25 120000.db"
    );
    assert_eq!(habits.len(), 1);
    assert_eq!(habits[0].0.uuid, existing.uuid);
    assert_eq!(habits[0].1.len(), 10);
    // Oldest entry first, as the exporter writes rows.
    assert!(habits[0].1[0].date < habits[0].1[9].date);
    assert!(shell.platform_log.contains(&PlatformOperation::ShareFile {
        path,
        mime_type: "application/octet-stream".to_owned(),
    }));
}

#[test]
fn export_failure_shows_a_message() {
    let (mut shell, _) = shell_with_short_habit();
    shell.io_handler = Box::new(|op| match op {
        IoOperation::ExportLoopDb { .. } => Some(IoResult::Failed("disk full".to_owned())),
        other => default_io(other),
    });
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::ExportDb,
    }));
    assert_eq!(shell.messages(), [strings::COULD_NOT_EXPORT]);
}

fn backup(name: &str, modified_ms: i64) -> BackupFile {
    BackupFile {
        path: format!("/b/{name}.db"),
        modified_ms,
    }
}

#[test]
fn backup_plan_keeps_five_and_writes_daily() {
    let now = 100 * DAY_MS;
    // Nothing yet: write.
    let plan = backup_plan(&[], now, BACKUPS_KEPT);
    assert!(plan.write && plan.delete.is_empty());
    // A fresh backup: nothing to do.
    let plan = backup_plan(&[backup("a", now - DAY_MS / 2)], now, BACKUPS_KEPT);
    assert!(!plan.write && plan.delete.is_empty());
    // Exactly a day old is still fresh (upstream compares `>`).
    assert!(!backup_plan(&[backup("a", now - DAY_MS)], now, BACKUPS_KEPT).write);
    // Seven old ones (unsorted): the two oldest go, and a new one is written.
    let files: Vec<_> = [3, 7, 1, 5, 2, 6, 4]
        .iter()
        .map(|d| backup(&format!("d{d}"), now - d * DAY_MS - 1))
        .collect();
    let plan = backup_plan(&files, now, BACKUPS_KEPT);
    assert_eq!(plan.delete, ["/b/d7.db", "/b/d6.db"]);
    assert!(plan.write);
}

fn lists(shell: &Shell) -> usize {
    shell
        .io_log
        .iter()
        .filter(|op| matches!(op, IoOperation::ListBackups { dir } if dir == "/data/files/Backups"))
        .count()
}

fn backups_written(shell: &Shell) -> usize {
    shell
        .io_log
        .iter()
        .filter(|op| matches!(
            op,
            IoOperation::ExportLoopDb { path, .. } if path.starts_with("/data/files/Backups/Loop Habits Backup ")
        ))
        .count()
}

/// Upstream runs `AutoBackup` from `ListHabitsActivity.onResume` only: a
/// start without the app on screen (a widget tap, a notification, a
/// background sync) makes no backup; a resume does.
#[test]
fn auto_backup_runs_on_resume() {
    let (mut shell, _) = shell_with_short_habit();
    assert_eq!(lists(&shell), 0, "a start alone is not a resume");
    shell.send(Event::App(AppEvent::Foreground));
    assert_eq!(lists(&shell), 1);
    // No backups listed (default handler): one is written.
    assert_eq!(backups_written(&shell), 1);

    // With a fresh one present and seven old ones, the old ones are pruned.
    let (mut shell, _) = shell_with_short_habit();
    let now = shell.now_ms;
    shell.io_handler = Box::new(move |op| match op {
        IoOperation::ListBackups { .. } => Some(IoResult::Backups(
            (0..7)
                .map(|d| backup(&format!("d{d}"), now - d * DAY_MS - 1000))
                .collect(),
        )),
        other => default_io(other),
    });
    shell.io_log.clear();
    shell.send(Event::App(AppEvent::Foreground));
    assert!(shell.io_log.contains(&IoOperation::Delete {
        paths: vec!["/b/d6.db".to_owned(), "/b/d5.db".to_owned()]
    }));
    assert_eq!(backups_written(&shell), 0);
}

/// A cold start with the app on screen is one resume: the shell's
/// `Foreground` comes with `Start` (before or after the store has loaded),
/// and exactly one backup runs, as upstream's single `onResume`.
#[test]
fn a_cold_start_makes_one_backup() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();

    // `Foreground` while the store is loading: queued, run once loaded.
    let shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .launch();
    assert_eq!((lists(&shell), backups_written(&shell)), (1, 1));

    // `Foreground` after the load.
    let mut shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .start();
    shell.send(Event::App(AppEvent::Foreground));
    assert_eq!((lists(&shell), backups_written(&shell)), (1, 1));

    // Several while loading still make one resume.
    let mut shell = Shell::new().with_fixtures(&[&habit]).not_first_run();
    let platform = shell.platform.clone();
    shell.send_together(vec![
        Event::App(AppEvent::Start { platform }),
        Event::App(AppEvent::Foreground),
        Event::App(AppEvent::Foreground),
    ]);
    assert_eq!((lists(&shell), backups_written(&shell)), (1, 1));
}

/// One automatic backup at a time: a resume while one runs is skipped, and
/// the next resume after it ends runs again.
#[test]
fn a_resume_during_a_backup_starts_no_second_one() {
    let (mut shell, _) = shell_with_short_habit();
    shell.io_handler = Box::new(|op| match op {
        IoOperation::ListBackups { .. } => None,
        other => default_io(other),
    });
    shell.send(Event::App(AppEvent::Foreground));
    shell.send(Event::App(AppEvent::Foreground));
    assert_eq!(lists(&shell), 1, "the second resume is skipped");
    assert_eq!(shell.io.len(), 1);

    // The listing answers: the backup is written and the run ends.
    shell.resolve_io(|_| IoResult::Backups(Vec::new()));
    assert_eq!(backups_written(&shell), 1);
    shell.send(Event::App(AppEvent::Foreground));
    assert_eq!(lists(&shell), 2);

    // A run that fails also ends.
    shell.resolve_io(|_| IoResult::Failed("unreadable".to_owned()));
    shell.send(Event::App(AppEvent::Foreground));
    assert_eq!(lists(&shell), 3);
}
