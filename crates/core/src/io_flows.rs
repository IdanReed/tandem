//! Import, export and automatic backups (upstream `ImportDataTask`,
//! `ExportDBTask`, `ExportCSVTask`, `AutoBackup`). File formats are
//! `habits-io`'s, run by the FFI's Io worker; files reach other apps through
//! `Platform::ShareFile`.

use crux_core::Command;
use habits_domain::list::{self, Order};

use crate::cmd::{self, Cmd};
use crate::edits;
use crate::effects::{BackupFile, HabitWithEntries, IoOperation, IoResult, PlatformOperation};
use crate::event::{ImportEvent, Internal};
use crate::format;
use crate::model::{LocalEdit, Model, Mutation, Pending};
use crate::strings;

/// Upstream `AutoBackup.run(keep = 5)`.
pub const BACKUPS_KEPT: usize = 5;
/// Upstream `DateUtils.DAY_LENGTH`.
pub const DAY_MS: i64 = 86_400_000;
pub const DB_MIME: &str = "application/octet-stream";
pub const CSV_MIME: &str = "application/zip";

fn backups_dir(model: &Model) -> Option<String> {
    model
        .platform
        .as_ref()
        .map(|p| format!("{}/Backups", p.files_dir))
}

fn csv_dir(model: &Model) -> Option<String> {
    model
        .platform
        .as_ref()
        .map(|p| format!("{}/CSV", p.files_dir))
}

/// Every habit with its original entries, in upstream's `HabitList` order
/// (category, then manual position, then name; archived included).
fn habits_in_list_order(model: &Model) -> Vec<HabitWithEntries> {
    let items = model.cache.items();
    let order = list::display_order(&items, Order::ByPosition, Order::ByNameAsc, model.today);
    let all = model.cache.with_entries();
    order
        .into_iter()
        .map(|i| {
            let (habit, entries) = &all[i];
            (
                habit.clone(),
                entries.get_known().into_iter().rev().collect(),
            )
        })
        .collect()
}

// ── import ──

/// Settings → "Import data": the system file picker.
pub fn request_import() -> Cmd {
    cmd::platform(PlatformOperation::PickFile {
        mime_types: vec!["*/*".to_owned()],
    })
}

pub fn on_import_event(event: ImportEvent, model: &mut Model) -> Cmd {
    let ImportEvent::FilePicked { path } = event;
    let Some(path) = path else {
        return Command::done();
    };
    let existing = model
        .cache
        .with_entries()
        .into_iter()
        .map(|(h, e)| (h, e.get_known().into_iter().rev().collect()))
        .collect();
    model.import_path = Some(path.clone());
    cmd::io(
        IoOperation::ImportLoopDb { path, existing },
        Internal::Imported,
    )
}

pub fn on_imported(result: IoResult, model: &mut Model) -> Cmd {
    // The picked file is a temporary copy, deleted once imported (upstream's
    // `onFinished` deletes the temp file).
    let cleanup = match model.import_path.take() {
        Some(path) => cmd::io(
            IoOperation::Delete { paths: vec![path] },
            Internal::ImportFileDeleted,
        ),
        None => Command::done(),
    };
    cleanup.and(match result {
        IoResult::Imported(steps) => edits::submit(
            LocalEdit::new(Mutation::Import { steps }).with_message(strings::HABITS_IMPORTED),
        ),
        IoResult::NotRecognized => cmd::message(strings::FILE_NOT_RECOGNIZED),
        _ => cmd::message(strings::COULD_NOT_IMPORT),
    })
}

// ── export ──

/// Settings → "Export full backup" (the file name needs the time).
pub fn request_export_db() -> Cmd {
    cmd::now(Pending::ExportDb)
}

pub fn export_db(model: &mut Model) -> Cmd {
    let (Some(dir), Some(now)) = (backups_dir(model), model.now) else {
        return cmd::message(strings::COULD_NOT_EXPORT);
    };
    let path = format!(
        "{dir}/Loop Habits Backup {}.db",
        format::backup_timestamp(now.epoch_ms, now.utc_offset_ms)
    );
    cmd::io(
        IoOperation::ExportLoopDb {
            path,
            habits: backup_habits(model),
        },
        Internal::Exported,
    )
}

/// The habits as a backup stores them: manual order, positions renumbered.
fn backup_habits(model: &Model) -> Vec<HabitWithEntries> {
    model
        .cache
        .with_entries()
        .into_iter()
        .map(|(h, e)| (h, e.get_known().into_iter().rev().collect()))
        .collect()
}

/// List screen / settings → "Export as CSV": every habit.
pub fn request_export_csv_all(model: &Model) -> Cmd {
    let all = model.cache.habits.iter().map(|h| h.uuid.clone()).collect();
    request_export_csv(all, model)
}

pub fn request_export_csv(selected: Vec<String>, _model: &Model) -> Cmd {
    cmd::now(Pending::ExportCsv { selected })
}

/// `ExportCSVTask` (`HabitsCSVExporter.writeArchive`).
pub fn export_csv(selected: Vec<String>, model: &mut Model) -> Cmd {
    let Some(dir) = csv_dir(model) else {
        return cmd::message(strings::COULD_NOT_EXPORT);
    };
    let habits = habits_in_list_order(model);
    let selected: Vec<usize> = habits
        .iter()
        .enumerate()
        .filter(|(_, (h, _))| selected.contains(&h.uuid))
        .map(|(i, _)| i)
        .collect();
    let path = format!("{dir}/Loop Habits CSV {}.zip", model.today.to_csv_string());
    cmd::io(
        IoOperation::ExportCsv {
            path,
            habits,
            selected,
            clock: model.clock(),
        },
        Internal::Exported,
    )
}

pub fn on_exported(result: IoResult, model: &mut Model) -> Cmd {
    let _ = model;
    match result {
        IoResult::Written { path } => {
            let mime_type = if path.ends_with(".zip") {
                CSV_MIME
            } else {
                DB_MIME
            };
            cmd::platform(PlatformOperation::ShareFile {
                path,
                mime_type: mime_type.to_owned(),
            })
        }
        _ => cmd::message(strings::COULD_NOT_EXPORT),
    }
}

// ── automatic backups ──

/// Upstream `AutoBackup.run` (on every resume): list the backups, then
/// [`backup_plan`].
pub fn auto_backup(model: &mut Model) -> Cmd {
    match backups_dir(model) {
        Some(dir) => cmd::io(IoOperation::ListBackups { dir }, Internal::BackupsListed),
        None => Command::done(),
    }
}

/// What `AutoBackup.runInPrivateDir` does with the files it found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupPlan {
    /// The oldest files beyond `keep`.
    pub delete: Vec<String>,
    /// The newest backup is more than a day old (or there is none).
    pub write: bool,
}

/// Sorted by modification time, all but the newest `keep` are removed, and a
/// new copy is written if the newest is over a day old. The count is taken
/// before writing, so up to `keep + 1` files exist afterwards, as upstream.
pub fn backup_plan(files: &[BackupFile], now_ms: i64, keep: usize) -> BackupPlan {
    let mut files: Vec<&BackupFile> = files.iter().collect();
    files.sort_by_key(|f| f.modified_ms);
    let newest = files.last().map_or(0, |f| f.modified_ms);
    let excess = files.len().saturating_sub(keep);
    BackupPlan {
        delete: files[..excess].iter().map(|f| f.path.clone()).collect(),
        write: now_ms - newest > DAY_MS,
    }
}

pub fn on_backups_listed(result: IoResult, model: &mut Model) -> Cmd {
    let IoResult::Backups(files) = result else {
        return Command::done();
    };
    let (Some(now), Some(dir)) = (model.now, backups_dir(model)) else {
        return Command::done();
    };
    let plan = backup_plan(&files, now.epoch_ms, BACKUPS_KEPT);
    let mut commands = Vec::new();
    if !plan.delete.is_empty() {
        commands.push(cmd::io(
            IoOperation::Delete { paths: plan.delete },
            Internal::BackupWritten,
        ));
    }
    if plan.write {
        let path = format!(
            "{dir}/Loop Habits Backup {}.db",
            format::backup_timestamp(now.epoch_ms, now.utc_offset_ms)
        );
        commands.push(cmd::io(
            IoOperation::ExportLoopDb {
                path,
                habits: backup_habits(model),
            },
            Internal::BackupWritten,
        ));
    }
    Command::all(commands)
}
