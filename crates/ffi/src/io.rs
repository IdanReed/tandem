//! The Rust-side handler for `habits_core::Effect::Io`: Loop `.db` import
//! and export and CSV export with `habits-io`, plus the backup directory
//! listing and file deletes the core's auto-backup plan needs. It runs on the
//! io worker, so a slow export never blocks storage.

use std::{fs, path::Path};

use habits_core::effects::{BackupFile, HabitWithEntries, ImportStep, IoOperation, IoResult};
use habits_domain::{Clock, ComputedHabit, EntryList, Habit, recompute};
use habits_io::HabitChange;

/// Upstream `AutoBackup`'s `^Loop Habits Backup .+\.db$`.
pub fn is_backup_name(name: &str) -> bool {
    name.strip_prefix("Loop Habits Backup ")
        .and_then(|rest| rest.strip_suffix(".db"))
        .is_some_and(|middle| !middle.is_empty())
}

fn entry_lists(habits: &[HabitWithEntries]) -> Vec<(Habit, EntryList)> {
    habits
        .iter()
        .map(|(h, entries)| (h.clone(), entries.iter().cloned().collect()))
        .collect()
}

fn with_parent(path: &Path) -> std::io::Result<()> {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => fs::create_dir_all(dir),
        _ => Ok(()),
    }
}

/// Perform one operation.
pub fn execute(operation: &IoOperation) -> IoResult {
    match operation {
        IoOperation::ImportLoopDb { path, existing } => {
            match habits_io::import_loop_db(Path::new(path), &entry_lists(existing)) {
                Ok(plan) => IoResult::Imported(
                    plan.habits
                        .into_iter()
                        .map(|step| {
                            let (update, habit) = match step.change {
                                HabitChange::Create(h) => (false, h),
                                HabitChange::Update(h) => (true, h),
                            };
                            ImportStep {
                                update,
                                habit,
                                entries: step.entries,
                            }
                        })
                        .collect(),
                ),
                Err(habits_io::Error::NotLoopDatabase(_)) => IoResult::NotRecognized,
                Err(e) => IoResult::Failed(e.to_string()),
            }
        }
        IoOperation::ExportLoopDb { path, habits } => {
            let path = Path::new(path);
            let result = with_parent(path).map_err(|e| e.to_string()).and_then(|()| {
                habits_io::export_loop_db(path, &entry_lists(habits)).map_err(|e| e.to_string())
            });
            written(path, result)
        }
        IoOperation::ExportCsv {
            path,
            habits,
            selected,
            clock,
        } => {
            let path = Path::new(path);
            let result = csv_archive(habits, selected, *clock).and_then(|bytes| {
                with_parent(path)
                    .and_then(|()| fs::write(path, bytes))
                    .map_err(|e| e.to_string())
            });
            written(path, result)
        }
        IoOperation::ListBackups { dir } => IoResult::Backups(list_backups(Path::new(dir))),
        IoOperation::Delete { paths } => {
            for path in paths {
                // Already gone is fine.
                let _ = fs::remove_file(path);
            }
            IoResult::Done
        }
    }
}

fn written(path: &Path, result: Result<(), String>) -> IoResult {
    match result {
        Ok(()) => IoResult::Written {
            path: path.to_string_lossy().into_owned(),
        },
        Err(e) => IoResult::Failed(e),
    }
}

/// `HabitsCSVExporter.writeArchive` over freshly computed habits.
fn csv_archive(
    habits: &[HabitWithEntries],
    selected: &[usize],
    clock: Clock,
) -> Result<Vec<u8>, String> {
    if selected.iter().any(|&i| i >= habits.len()) {
        return Err("selected habit out of range".to_owned());
    }
    let computed: Vec<(Habit, ComputedHabit)> = habits
        .iter()
        .map(|(h, entries)| {
            let list: EntryList = entries.iter().cloned().collect();
            (h.clone(), recompute(h, &list, clock))
        })
        .collect();
    habits_io::write_csv_archive(&computed, selected, clock.today).map_err(|e| e.to_string())
}

/// Backups in `dir` with their modification times; none if it doesn't exist.
fn list_backups(dir: &Path) -> Vec<BackupFile> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| is_backup_name(&e.file_name().to_string_lossy()))
        .filter_map(|e| {
            let modified = e.metadata().ok()?.modified().ok()?;
            let ms = modified
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_millis();
            Some(BackupFile {
                path: e.path().to_string_lossy().into_owned(),
                modified_ms: i64::try_from(ms).ok()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use habits_domain::{DayOfWeek, Entry, LocalDate};

    use super::*;

    fn clock() -> Clock {
        Clock::new(LocalDate::from_ymd(2015, 1, 25), DayOfWeek::Sunday)
    }

    fn habit(uuid: &str, name: &str) -> HabitWithEntries {
        let mut h = Habit::new(uuid);
        h.name = name.to_owned();
        let today = clock().today;
        (
            h,
            vec![
                Entry::new(today.minus(1), Entry::YES_MANUAL),
                Entry::with_notes(today, Entry::NO, "tired"),
            ],
        )
    }

    #[test]
    fn backup_names() {
        assert!(is_backup_name("Loop Habits Backup 2015-01-25 120000.db"));
        assert!(!is_backup_name("Loop Habits Backup .db"));
        assert!(!is_backup_name("Loop Habits CSV 2015-01-25.zip"));
        assert!(!is_backup_name("habits.db"));
    }

    #[test]
    fn export_then_import_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join("Backups/Loop Habits Backup 2015-01-25 120000.db");
        let path_str = path.to_string_lossy().into_owned();
        let habits = vec![habit("00000000000000000000000000000001", "Read")];
        assert_eq!(
            execute(&IoOperation::ExportLoopDb {
                path: path_str.clone(),
                habits: habits.clone(),
            }),
            IoResult::Written {
                path: path_str.clone()
            }
        );
        // Into an empty app: one create with both entries.
        let IoResult::Imported(steps) = execute(&IoOperation::ImportLoopDb {
            path: path_str.clone(),
            existing: Vec::new(),
        }) else {
            panic!("an import plan");
        };
        assert_eq!(steps.len(), 1);
        assert!(!steps[0].update);
        assert_eq!(steps[0].habit.name, "Read");
        assert_eq!(steps[0].entries.len(), 2);
        // Into an app that has it: an update with nothing new.
        let IoResult::Imported(steps) = execute(&IoOperation::ImportLoopDb {
            path: path_str.clone(),
            existing: habits,
        }) else {
            panic!("an import plan");
        };
        assert!(steps[0].update && steps[0].entries.is_empty());

        // The backup is listed; deleting it removes it.
        let IoResult::Backups(files) = execute(&IoOperation::ListBackups {
            dir: dir.path().join("Backups").to_string_lossy().into_owned(),
        }) else {
            panic!("a listing");
        };
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, path_str);
        assert!(files[0].modified_ms > 0);
        execute(&IoOperation::Delete {
            paths: vec![path_str.clone()],
        });
        assert!(!path.exists());
    }

    #[test]
    fn unrecognized_and_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let junk = dir.path().join("junk.txt");
        fs::write(&junk, "not a database").unwrap();
        assert_eq!(
            execute(&IoOperation::ImportLoopDb {
                path: junk.to_string_lossy().into_owned(),
                existing: Vec::new(),
            }),
            IoResult::NotRecognized
        );
        assert_eq!(
            execute(&IoOperation::ListBackups {
                dir: dir.path().join("nope").to_string_lossy().into_owned(),
            }),
            IoResult::Backups(Vec::new())
        );
    }

    #[test]
    fn csv_export_writes_the_archive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CSV/Loop Habits CSV 2015-01-25.zip");
        let habits = vec![
            habit("00000000000000000000000000000001", "Read"),
            habit("00000000000000000000000000000002", "Run"),
        ];
        let result = execute(&IoOperation::ExportCsv {
            path: path.to_string_lossy().into_owned(),
            habits,
            selected: vec![1],
            clock: clock(),
        });
        assert!(matches!(result, IoResult::Written { .. }));
        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[..2], b"PK");
    }
}
