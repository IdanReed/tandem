//! The public backup folder (upstream `SettingsFragment`'s
//! `publicBackupFolder`, `AutoBackup.runInPublicDir`, `ExportDBTask`;
//! acceptance test `BackupTest.shouldExportBackupToPublicFolder`). The
//! shell picks the folder and copies files into it; the core decides what
//! goes there, as for the app's own directory (`io_test.rs`).

use habits_domain::testing::HabitFixtures;

use super::harness::{DAY_MS, Shell, default_folder, default_io};
use crate::effects::{
    FolderFile, IoOperation, IoResult, PickedFolder, PlatformOperation, PlatformResult,
};
use crate::event::{AppEvent, Event, ListEvent, SettingKey, SettingsEvent};
use crate::prefs::keys;
use crate::strings;
use crate::view_model::{SettingItemVm, SettingKind};

const TREE: &str = "content://com.android.externalstorage.documents/tree/primary%3ADownload";
const PATH: &str = "/storage/emulated/0/Download";
const NAME: &str = "Loop Habits Backup 2015-01-25 120000.db";
const STAGED: &str = "/data/cache/Backups/Loop Habits Backup 2015-01-25 120000.db";
const PRIVATE: &str = "/data/files/Backups/Loop Habits Backup 2015-01-25 120000.db";

/// A launch with one habit; `folder` is a picked folder (token, label).
fn shell(folder: Option<(&str, &str)>) -> Shell {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let mut shell = Shell::new().with_fixtures(&[&habit]).not_first_run();
    if let Some((token, label)) = folder {
        shell = shell
            .with_pref(keys::PUBLIC_BACKUP_FOLDER, token)
            .with_pref(keys::PUBLIC_BACKUP_FOLDER_LABEL, label);
    }
    shell
}

fn tap(shell: &mut Shell, key: SettingKey) {
    shell.send(Event::Settings(SettingsEvent::Tapped { key }));
}

fn row(shell: &mut Shell) -> SettingItemVm {
    shell.send(Event::List(ListEvent::OpenSettings));
    let settings = shell.view().settings.expect("the settings screen");
    let database = settings
        .sections
        .iter()
        .find(|s| s.title == strings::DATABASE)
        .expect("the database section");
    database
        .items
        .iter()
        .find(|i| i.key == SettingKey::PublicBackupFolder)
        .cloned()
        .expect("the public backup folder row")
}

fn copy_to_folder(source_path: &str) -> PlatformOperation {
    PlatformOperation::WriteToFolder {
        folder: TREE.to_owned(),
        source_path: source_path.to_owned(),
        name: NAME.to_owned(),
        mime_type: "application/octet-stream".to_owned(),
    }
}

fn exports(shell: &Shell) -> Vec<String> {
    shell
        .io_log
        .iter()
        .filter_map(|op| match op {
            IoOperation::ExportLoopDb { path, .. } => Some(path.clone()),
            _ => None,
        })
        .collect()
}

/// `preferences.xml`: the Database category's last row, "No folder
/// selected" until one is picked.
#[test]
fn the_row_follows_import_data_in_the_database_section() {
    for kind in [
        crate::event::PlatformKind::Android,
        crate::event::PlatformKind::Ios,
    ] {
        let mut shell = shell(None);
        shell.platform.kind = kind;
        let mut shell = shell.start();
        shell.send(Event::List(ListEvent::OpenSettings));
        let settings = shell.view().settings.unwrap();
        let database = settings
            .sections
            .iter()
            .find(|s| s.title == strings::DATABASE)
            .unwrap();
        let keys: Vec<_> = database.items.iter().map(|i| i.key).collect();
        assert_eq!(
            keys,
            [
                SettingKey::ExportDb,
                SettingKey::ExportCsv,
                SettingKey::ImportData,
                SettingKey::PublicBackupFolder
            ]
        );
        let row = database.items.last().unwrap();
        assert_eq!(row.title, "Select public backup folder");
        assert_eq!(row.summary, "No folder selected");
        assert_eq!(row.kind, SettingKind::Action);
        assert!(row.enabled);
    }
}

#[test]
fn a_picked_folder_is_kept_and_shown() {
    let mut shell = shell(None).start();
    shell.folder_handler = Box::new(|op| match op {
        PlatformOperation::PickFolder => Some(PlatformResult::Picked {
            folder: Some(PickedFolder {
                token: TREE.to_owned(),
                label: PATH.to_owned(),
            }),
        }),
        other => default_folder(other),
    });
    tap(&mut shell, SettingKey::PublicBackupFolder);
    assert!(shell.platform_log.contains(&PlatformOperation::PickFolder));
    assert_eq!(
        shell.store.prefs.get(keys::PUBLIC_BACKUP_FOLDER).unwrap(),
        TREE
    );
    assert_eq!(
        shell
            .store
            .prefs
            .get(keys::PUBLIC_BACKUP_FOLDER_LABEL)
            .unwrap(),
        PATH
    );
    assert_eq!(row(&mut shell).summary, PATH);

    // After a restart too.
    let mut restarted = Shell::new().not_first_run();
    restarted.store = shell.store.clone();
    let mut restarted = restarted.start();
    assert_eq!(row(&mut restarted).summary, PATH);
}

/// `onActivityResult`: `data?.data ?: return`.
#[test]
fn a_cancelled_pick_keeps_the_folder() {
    let mut shell = shell(Some((TREE, PATH))).start();
    tap(&mut shell, SettingKey::PublicBackupFolder);
    assert!(shell.platform_log.contains(&PlatformOperation::PickFolder));
    assert_eq!(
        shell.store.prefs.get(keys::PUBLIC_BACKUP_FOLDER).unwrap(),
        TREE
    );
    assert_eq!(row(&mut shell).summary, PATH);
}

/// `updatePublicBackupFolderSummary`: the URI string when no path can be
/// made of it.
#[test]
fn without_a_label_the_summary_is_the_token() {
    let mut shell = shell(Some((TREE, ""))).start();
    assert_eq!(row(&mut shell).summary, TREE);
}

/// `AutoBackup.runInPublicDir`: written to the folder, nothing in the
/// app's directory.
#[test]
fn auto_backup_goes_to_the_folder() {
    let shell = shell(Some((TREE, PATH))).launch();
    assert!(shell.platform_log.contains(&PlatformOperation::ListFolder {
        folder: TREE.to_owned()
    }));
    // Written to the cache, copied into the folder, then removed.
    assert_eq!(exports(&shell), [STAGED]);
    assert!(shell.platform_log.contains(&copy_to_folder(STAGED)));
    assert!(shell.io_log.contains(&IoOperation::Delete {
        paths: vec![STAGED.to_owned()]
    }));
    assert!(
        !shell
            .io_log
            .iter()
            .any(|op| matches!(op, IoOperation::ListBackups { .. }))
    );
}

/// Only `Loop Habits Backup *.db` files count: the newest 5 stay, and a
/// fresh one means no new backup.
#[test]
fn the_folder_keeps_five_backups() {
    let mut shell = shell(Some((TREE, PATH)));
    let now = shell.now_ms;
    shell.folder_handler = Box::new(move |op| match op {
        PlatformOperation::ListFolder { .. } => {
            let mut files: Vec<FolderFile> = (0..7)
                .map(|d| FolderFile {
                    name: format!("Loop Habits Backup d{d}.db"),
                    modified_ms: now - d * DAY_MS - 1000,
                })
                .collect();
            files.push(FolderFile {
                name: "Loop Habits CSV 2015-01-01.zip".to_owned(),
                modified_ms: 0,
            });
            files.push(FolderFile {
                name: "notes.txt".to_owned(),
                modified_ms: 1,
            });
            Some(PlatformResult::Files { files })
        }
        other => default_folder(other),
    });
    let shell = shell.launch();
    assert!(
        shell
            .platform_log
            .contains(&PlatformOperation::DeleteFromFolder {
                folder: TREE.to_owned(),
                names: vec![
                    "Loop Habits Backup d6.db".to_owned(),
                    "Loop Habits Backup d5.db".to_owned()
                ],
            })
    );
    assert!(exports(&shell).is_empty());
}

/// A folder that can't be read (permission revoked, folder deleted): the
/// backup goes to the app's directory, as without a folder. Upstream lets
/// the exception through (deviation core-16).
#[test]
fn an_unreadable_folder_falls_back_to_the_app_directory() {
    let mut shell = shell(Some((TREE, PATH)));
    shell.folder_handler = Box::new(|op| match op {
        PlatformOperation::ListFolder { .. } => Some(PlatformResult::Failed {
            message: "Permission Denial".to_owned(),
        }),
        other => default_folder(other),
    });
    let shell = shell.launch();
    assert!(shell.io_log.contains(&IoOperation::ListBackups {
        dir: "/data/files/Backups".to_owned()
    }));
    assert_eq!(exports(&shell), [PRIVATE]);
}

#[test]
fn a_failed_copy_falls_back_to_the_app_directory() {
    let mut shell = shell(Some((TREE, PATH)));
    shell.folder_handler = Box::new(|op| match op {
        PlatformOperation::WriteToFolder { .. } => Some(PlatformResult::Failed {
            message: "No space left".to_owned(),
        }),
        other => default_folder(other),
    });
    let shell = shell.launch();
    assert_eq!(exports(&shell), [STAGED, PRIVATE]);
    assert!(shell.io_log.contains(&IoOperation::Delete {
        paths: vec![STAGED.to_owned()]
    }));
}

/// The folder's answers can take their time; the flow waits for each.
#[test]
fn auto_backup_waits_for_the_folder() {
    let mut shell = shell(Some((TREE, PATH)));
    shell.folder_handler = Box::new(|_| None);
    let mut shell = shell.launch();
    assert!(exports(&shell).is_empty());
    shell.resolve_platform(|_| PlatformResult::Files { files: Vec::new() });
    assert_eq!(exports(&shell), [STAGED]);
    assert_eq!(shell.parked_platform.len(), 1, "the copy is parked");
    // A resume while the run is still copying starts no second run.
    shell.send(Event::App(AppEvent::Foreground));
    assert_eq!(shell.parked_platform.len(), 1, "no second listing");
    shell.resolve_platform(|op| {
        assert_eq!(op, &copy_to_folder(STAGED));
        PlatformResult::Done
    });
    assert!(shell.io_log.contains(&IoOperation::Delete {
        paths: vec![STAGED.to_owned()]
    }));
    // The run is over once the staged copy is gone: the next resume lists
    // the folder again.
    shell.send(Event::App(AppEvent::Foreground));
    assert!(matches!(
        shell.parked_platform.as_slice(),
        [r] if matches!(r.operation, PlatformOperation::ListFolder { .. })
    ));
}

/// Upstream `BackupTest.shouldExportBackupToPublicFolder`: with a folder
/// picked, "Export full backup" writes there (`ExportDBTask`), and the copy
/// is shared.
#[test]
fn export_full_backup_goes_to_the_folder_and_is_shared() {
    let mut shell = shell(Some((TREE, PATH))).start();
    shell.io_log.clear();
    shell.platform_log.clear();
    tap(&mut shell, SettingKey::ExportDb);
    assert_eq!(exports(&shell), [STAGED]);
    assert!(shell.platform_log.contains(&copy_to_folder(STAGED)));
    assert!(shell.platform_log.contains(&PlatformOperation::ShareFile {
        path: STAGED.to_owned(),
        mime_type: "application/octet-stream".to_owned(),
    }));
    // The shared file stays for the share target to read.
    assert!(
        !shell
            .io_log
            .iter()
            .any(|op| matches!(op, IoOperation::Delete { .. }))
    );
}

#[test]
fn export_falls_back_to_the_app_directory() {
    let mut shell = shell(Some((TREE, PATH))).start();
    shell.folder_handler = Box::new(|op| match op {
        PlatformOperation::WriteToFolder { .. } => Some(PlatformResult::Failed {
            message: "gone".to_owned(),
        }),
        other => default_folder(other),
    });
    shell.io_log.clear();
    shell.platform_log.clear();
    tap(&mut shell, SettingKey::ExportDb);
    assert_eq!(exports(&shell), [STAGED, PRIVATE]);
    assert!(shell.platform_log.contains(&PlatformOperation::ShareFile {
        path: PRIVATE.to_owned(),
        mime_type: "application/octet-stream".to_owned(),
    }));
    assert!(shell.messages().is_empty());
}

#[test]
fn export_fails_when_the_app_cannot_write() {
    let mut shell = shell(Some((TREE, PATH))).start();
    shell.io_handler = Box::new(|op| match op {
        IoOperation::ExportLoopDb { .. } => Some(IoResult::Failed("disk full".to_owned())),
        other => default_io(other),
    });
    shell.platform_log.clear();
    tap(&mut shell, SettingKey::ExportDb);
    assert_eq!(shell.messages(), [strings::COULD_NOT_EXPORT]);
    assert!(
        !shell
            .platform_log
            .iter()
            .any(|op| matches!(op, PlatformOperation::WriteToFolder { .. }))
    );
}

/// Resuming runs the folder's backup again (upstream `onResume`): the
/// launch's run is over, so the next resume starts another.
#[test]
fn resume_backs_up_to_the_folder() {
    let mut shell = shell(Some((TREE, PATH))).launch();
    shell.platform_log.clear();
    shell.send(Event::App(AppEvent::Foreground));
    assert!(shell.platform_log.contains(&PlatformOperation::ListFolder {
        folder: TREE.to_owned()
    }));
}
