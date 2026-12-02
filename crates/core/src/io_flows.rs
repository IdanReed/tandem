//! Import, export and automatic backups (upstream `ImportDataTask`,
//! `ExportDBTask`, `ExportCSVTask`, `AutoBackup`). File formats are
//! `habits-io`'s, run by the FFI's Io worker; files reach other apps through
//! `Platform::ShareFile`.

use crux_core::Command;
use habits_domain::list::{self, Order};

use crate::cmd::{self, Cmd};
use crate::edits;
use crate::effects::{
    BackupFile, HabitWithEntries, IoOperation, IoResult, PlatformOperation, PlatformResult,
    is_backup_name,
};
use crate::event::{ImportEvent, Internal};
use crate::format;
use crate::model::{BackupPurpose, LocalEdit, Model, Mutation, Now, Pending};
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

/// Upstream `ExportDBTask`: into the public backup folder when one is
/// picked, else the app's `Backups` directory; then shared.
pub fn export_db(model: &mut Model) -> Cmd {
    match model.prefs.public_backup_folder() {
        Some(folder) => stage_backup(BackupPurpose::Export, folder, model),
        None => export_db_private(model),
    }
}

/// Upstream `DatabaseUtils.saveDatabaseCopy`'s file name.
fn backup_name(now: Now) -> String {
    format!(
        "Loop Habits Backup {}.db",
        format::backup_timestamp(now.epoch_ms, now.utc_offset_ms)
    )
}

fn export_db_private(model: &mut Model) -> Cmd {
    let (Some(dir), Some(now)) = (backups_dir(model), model.now) else {
        return cmd::message(strings::COULD_NOT_EXPORT);
    };
    let path = format!("{dir}/{}", backup_name(now));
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

/// Upstream `AutoBackup.run`, which `ListHabitsActivity.onResume` starts:
/// list the backups, remove the oldest beyond `keep`, then write a new one if
/// the newest is over a day old ([`backup_plan`]), in that order. In the
/// public backup folder when one is picked (`runInPublicDir`), else in the
/// app's `Backups` directory (`runInPrivateDir`), which is also where it goes
/// when the folder can't be used.
///
/// Upstream runs it once per resume. Here it runs on `AppEvent::Foreground`
/// (not on a start without one, such as a widget tap or a background sync),
/// and one run at a time: a trigger while a run is in progress is skipped
/// (`Model::auto_backup_running`, cleared by [`finish_auto_backup`] when the
/// run's last step answers).
pub fn auto_backup(model: &mut Model) -> Cmd {
    if model.auto_backup_running {
        return Command::done();
    }
    model.auto_backup_running = true;
    match model.prefs.public_backup_folder() {
        Some(folder) => cmd::platform_request(
            PlatformOperation::ListFolder {
                folder: folder.clone(),
            },
            move |result| Internal::BackupFolderListed { folder, result },
        ),
        None => auto_backup_private(model),
    }
}

/// The run is over; the next resume may start another.
pub fn finish_auto_backup(model: &mut Model) -> Cmd {
    model.auto_backup_running = false;
    Command::done()
}

fn auto_backup_private(model: &mut Model) -> Cmd {
    match backups_dir(model) {
        Some(dir) => cmd::io(IoOperation::ListBackups { dir }, Internal::BackupsListed),
        None => finish_auto_backup(model),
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

/// `runInPrivateDir`: `removeOldestPrivate`, then the copy if it is due.
pub fn on_backups_listed(result: IoResult, model: &mut Model) -> Cmd {
    let (IoResult::Backups(files), Some(now)) = (result, model.now) else {
        return finish_auto_backup(model);
    };
    let plan = backup_plan(&files, now.epoch_ms, BACKUPS_KEPT);
    if plan.delete.is_empty() {
        return write_private(plan.write, model);
    }
    let write = plan.write;
    cmd::io(IoOperation::Delete { paths: plan.delete }, move |_| {
        Internal::BackupPruned { write }
    })
}

/// The oldest are gone (or failed to go, which upstream ignores too).
pub fn on_backup_pruned(write: bool, model: &mut Model) -> Cmd {
    write_private(write, model)
}

/// `DatabaseUtils.saveDatabaseCopy` into the app's directory, if due; its
/// answer (`Internal::BackupWritten`) ends the run.
fn write_private(write: bool, model: &mut Model) -> Cmd {
    let (true, Some(dir), Some(now)) = (write, backups_dir(model), model.now) else {
        return finish_auto_backup(model);
    };
    cmd::io(
        IoOperation::ExportLoopDb {
            path: format!("{dir}/{}", backup_name(now)),
            habits: backup_habits(model),
        },
        Internal::BackupWritten,
    )
}

// ── the public backup folder ──

/// Settings → "Select public backup folder" (upstream
/// `ACTION_OPEN_DOCUMENT_TREE`).
pub fn request_pick_backup_folder() -> Cmd {
    cmd::platform_request(PlatformOperation::PickFolder, Internal::BackupFolderPicked)
}

/// The picked folder replaces the previous one; a cancelled pick changes
/// nothing (upstream returns on `data?.data == null`).
pub fn on_backup_folder_picked(result: PlatformResult, model: &mut Model) -> Cmd {
    if let PlatformResult::Picked {
        folder: Some(folder),
    } = result
        && !folder.token.is_empty()
    {
        model
            .prefs
            .set_public_backup_folder(&folder.token, &folder.label);
    }
    Command::done()
}

/// Where a backup for the public folder is written before the shell copies
/// it there (the core writes `.db` files to paths only).
fn staging_dir(model: &Model) -> Option<String> {
    model
        .platform
        .as_ref()
        .map(|p| format!("{}/Backups", p.cache_dir))
}

/// `runInPublicDir`: the folder's `Loop Habits Backup *.db` files, planned
/// as the app's directory is: `removeOldestPublic`, then the copy if it is
/// due. A folder that can't be listed falls back to the app's directory.
pub fn on_backup_folder_listed(folder: String, result: PlatformResult, model: &mut Model) -> Cmd {
    let PlatformResult::Files { files } = result else {
        return auto_backup_private(model);
    };
    let Some(now) = model.now else {
        return finish_auto_backup(model);
    };
    let backups: Vec<BackupFile> = files
        .into_iter()
        .filter(|f| is_backup_name(&f.name))
        .map(|f| BackupFile {
            path: f.name,
            modified_ms: f.modified_ms,
        })
        .collect();
    let plan = backup_plan(&backups, now.epoch_ms, BACKUPS_KEPT);
    if plan.delete.is_empty() {
        return write_to_folder(plan.write, folder, model);
    }
    let write = plan.write;
    cmd::platform_request(
        PlatformOperation::DeleteFromFolder {
            folder: folder.clone(),
            names: plan.delete,
        },
        move |_| Internal::BackupFolderPruned { folder, write },
    )
}

/// The folder's oldest are gone (or failed to go, which upstream ignores).
pub fn on_backup_folder_pruned(folder: String, write: bool, model: &mut Model) -> Cmd {
    write_to_folder(write, folder, model)
}

fn write_to_folder(write: bool, folder: String, model: &mut Model) -> Cmd {
    if write {
        stage_backup(BackupPurpose::Auto, folder, model)
    } else {
        finish_auto_backup(model)
    }
}

/// Writes the backup to the staging directory, for the shell to copy.
fn stage_backup(purpose: BackupPurpose, folder: String, model: &mut Model) -> Cmd {
    let (Some(dir), Some(now)) = (staging_dir(model), model.now) else {
        return match purpose {
            BackupPurpose::Auto => auto_backup_private(model),
            BackupPurpose::Export => export_db_private(model),
        };
    };
    cmd::io(
        IoOperation::ExportLoopDb {
            path: format!("{dir}/{}", backup_name(now)),
            habits: backup_habits(model),
        },
        move |result| Internal::BackupStaged {
            purpose,
            folder,
            result,
        },
    )
}

pub fn on_backup_staged(
    purpose: BackupPurpose,
    folder: String,
    result: IoResult,
    model: &mut Model,
) -> Cmd {
    let IoResult::Written { path } = result else {
        // The app's own storage failed; the folder wouldn't help.
        return match purpose {
            BackupPurpose::Auto => finish_auto_backup(model),
            BackupPurpose::Export => cmd::message(strings::COULD_NOT_EXPORT),
        };
    };
    let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
    cmd::platform_request(
        PlatformOperation::WriteToFolder {
            folder,
            source_path: path.clone(),
            name,
            mime_type: DB_MIME.to_owned(),
        },
        move |result| Internal::BackupCopied {
            purpose,
            staged: path,
            result,
        },
    )
}

/// The copy is in the folder: an export shares the staged file (upstream
/// shares the folder's copy); an automatic backup's staged file is deleted.
/// A copy that failed is deleted too and the backup written to the app's
/// directory instead, as without a folder.
pub fn on_backup_copied(purpose: BackupPurpose, staged: String, result: PlatformResult) -> Cmd {
    let copied = result == PlatformResult::Done;
    if copied && purpose == BackupPurpose::Export {
        return cmd::platform(PlatformOperation::ShareFile {
            path: staged,
            mime_type: DB_MIME.to_owned(),
        });
    }
    cmd::io(
        IoOperation::Delete {
            paths: vec![staged],
        },
        move |_| Internal::StagedBackupDeleted { purpose, copied },
    )
}

pub fn on_staged_backup_deleted(purpose: BackupPurpose, copied: bool, model: &mut Model) -> Cmd {
    match (purpose, copied) {
        (BackupPurpose::Auto, true) => finish_auto_backup(model),
        (BackupPurpose::Auto, false) => auto_backup_private(model),
        (BackupPurpose::Export, _) => export_db_private(model),
    }
}
