//! Drives the FFI surface exactly as a shell would — bincode bytes in,
//! `process_effects` callbacks out, `resolve` for the shell-bound requests —
//! against real SQLite files (`habits_store::DeviceStore`) and real Loop
//! `.db` files (`habits-io`).

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::Duration,
};

use crux_core::bridge::{BincodeFfiFormat, EffectId, FfiFormat, Request};
use habits_core::effects::{
    AuthOperation, AuthResult, FolderFile, PickedFolder, PlatformOperation, PlatformResult,
    TimeOperation, TimeResult,
};
use habits_core::event::{
    AppEvent, DialogEvent, EditEvent, Event, ImportEvent, ListEvent, PlatformInfo, PlatformKind,
    SettingKey, SettingsEvent,
};
use habits_core::view_model::{CellContent, ListRowVm, ViewModel};
use habits_core::views::Glyph;
use habits_ffi::{CoreFfi, CruxShell, EffectFfi};

/// 2015-01-25 12:00 UTC.
const NOW_MS: i64 = 1_422_187_200_000;

/// A shell that forwards every `process_effects` call.
struct RecordingShell(Sender<Vec<u8>>);

impl CruxShell for RecordingShell {
    fn process_effects(&self, bytes: Vec<u8>) {
        let _ = self.0.send(bytes);
    }
}

struct Shell {
    core: CoreFfi,
    effects: Receiver<Vec<u8>>,
    files: String,
    platform: Vec<PlatformOperation>,
    timers: usize,
    /// What the folder picker picks; its path is the folder's token.
    pick: Option<PathBuf>,
}

fn encode<T: serde::Serialize>(value: &T) -> Vec<u8> {
    let mut bytes = Vec::new();
    BincodeFfiFormat::serialize(&mut bytes, value).unwrap();
    bytes
}

impl Shell {
    fn open(db: &Path, files: &Path) -> Self {
        let (tx, effects) = channel();
        let core = CoreFfi::new(
            Arc::new(RecordingShell(tx)),
            db.to_str().unwrap().to_owned(),
        );
        Shell {
            core,
            effects,
            files: files.to_str().unwrap().to_owned(),
            platform: Vec::new(),
            timers: 0,
            pick: None,
        }
    }

    fn send(&mut self, event: &Event) {
        self.core.update(&encode(event));
        self.pump();
    }

    fn resolve<T: serde::Serialize>(&self, id: EffectId, output: &T) {
        self.core.resolve(id.0, &encode(output));
    }

    /// Performs effects (answering Time and Auth like a signed-out device)
    /// until the core goes quiet.
    fn pump(&mut self) {
        loop {
            let bytes = match self.effects.recv_timeout(Duration::from_millis(300)) {
                Ok(bytes) => bytes,
                Err(RecvTimeoutError::Timeout) => return,
                Err(RecvTimeoutError::Disconnected) => panic!("core dropped"),
            };
            let batch: Vec<Request<EffectFfi>> =
                BincodeFfiFormat::deserialize(&bytes).expect("shell-visible effects decode");
            for Request { id, effect } in batch {
                match effect {
                    EffectFfi::Render(_) => {}
                    EffectFfi::Time(TimeOperation::Now) => self.resolve(
                        id,
                        &TimeResult::Now {
                            epoch_ms: NOW_MS,
                            utc_offset_ms: 0,
                        },
                    ),
                    // Timers never fire in these tests.
                    EffectFfi::Time(TimeOperation::After { .. }) => self.timers += 1,
                    EffectFfi::Auth(AuthOperation::Load) => {
                        self.resolve(id, &AuthResult::Session { session: None });
                    }
                    EffectFfi::Auth(_) => self.resolve(id, &AuthResult::Cancelled),
                    EffectFfi::Http(_) => panic!("a signed-out device made an HTTP request"),
                    EffectFfi::Platform(op) => {
                        if let Some(answer) = self.folder(&op) {
                            self.resolve(id, &answer);
                        }
                        self.platform.push(op);
                    }
                    EffectFfi::Notify(_) | EffectFfi::Widgets(_) => {}
                }
            }
        }
    }

    /// The public backup folder's requests, over a plain directory.
    fn folder(&self, op: &PlatformOperation) -> Option<PlatformResult> {
        let failed = |e: std::io::Error| PlatformResult::Failed {
            message: e.to_string(),
        };
        Some(match op {
            PlatformOperation::PickFolder => PlatformResult::Picked {
                folder: self.pick.as_ref().map(|p| PickedFolder {
                    token: p.to_str().unwrap().to_owned(),
                    label: format!("Folder {}", p.file_name().unwrap().to_string_lossy()),
                }),
            },
            PlatformOperation::ListFolder { folder } => match fs::read_dir(folder) {
                Ok(entries) => PlatformResult::Files {
                    files: entries
                        .map(|e| {
                            let e = e.unwrap();
                            let modified = e.metadata().unwrap().modified().unwrap();
                            FolderFile {
                                name: e.file_name().to_string_lossy().into_owned(),
                                modified_ms: i64::try_from(
                                    modified
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .unwrap()
                                        .as_millis(),
                                )
                                .unwrap(),
                            }
                        })
                        .collect(),
                },
                Err(e) => failed(e),
            },
            PlatformOperation::WriteToFolder {
                folder,
                source_path,
                name,
                ..
            } => match fs::copy(source_path, Path::new(folder).join(name)) {
                Ok(_) => PlatformResult::Done,
                Err(e) => failed(e),
            },
            PlatformOperation::DeleteFromFolder { folder, names } => {
                for name in names {
                    let _ = fs::remove_file(Path::new(folder).join(name));
                }
                PlatformResult::Done
            }
            _ => return None,
        })
    }

    fn view(&self) -> ViewModel {
        BincodeFfiFormat::deserialize(&self.core.view()).unwrap()
    }

    /// What a shell does on launch.
    fn start(&mut self) {
        assert!(self.view().loading);
        let platform = PlatformInfo {
            kind: PlatformKind::Android,
            files_dir: self.files.clone(),
            cache_dir: format!("{}/cache", self.files),
            system_dark: false,
            is_24_hour: true,
            locale_first_weekday: 2,
            app_version: "0.1.0".to_owned(),
            debug_build: false,
        };
        self.send(&Event::App(AppEvent::Start { platform }));
        assert!(!self.view().loading, "loaded");
        // First run: dismiss the intro.
        self.send(&Event::Intro(habits_core::event::IntroEvent::Done));
    }

    fn names(&self) -> Vec<String> {
        self.view()
            .list
            .rows
            .into_iter()
            .filter_map(|r| match r {
                ListRowVm::Habit(h) => Some(h.name),
                ListRowVm::Category { .. } => None,
            })
            .collect()
    }

    fn create(&mut self, name: &str) {
        self.send(&Event::List(ListEvent::CreateHabit));
        self.send(&Event::Dialog(DialogEvent::HabitTypePicked {
            numerical: false,
        }));
        self.send(&Event::Edit(EditEvent::Save {
            name: name.to_owned(),
            question: String::new(),
            notes: String::new(),
            category: String::new(),
            unit: String::new(),
            target: String::new(),
        }));
    }
}

#[test]
fn habits_persist_across_cores_through_the_device_store() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("files/databases/habits.db");
    let mut shell = Shell::open(&db, dir.path());
    shell.start();
    assert!(shell.names().is_empty());
    shell.create("Read");
    assert_eq!(shell.names(), ["Read"]);
    let ListRowVm::Habit(row) = shell.view().list.rows[0].clone() else {
        panic!("a habit row");
    };
    // Long press toggles today (short toggle is off).
    shell.send(&Event::List(ListEvent::CellLongPressed {
        uuid: row.uuid.clone(),
        date: row.cells[0].date,
        x: 0.0,
        y: 0.0,
    }));
    // Drop right away: closing must flush the queued writes.
    drop(shell);

    let mut shell = Shell::open(&db, dir.path());
    shell.start();
    assert_eq!(shell.names(), ["Read"]);
    let ListRowVm::Habit(row) = shell.view().list.rows[0].clone() else {
        panic!("a habit row");
    };
    assert_eq!(
        row.cells[0].content,
        CellContent::Glyph {
            glyph: Glyph::Check,
            stroked: false
        }
    );
    // Preferences persist too (launch count).
    drop(shell);
}

#[test]
fn many_cores_can_come_and_go() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("habits.db");
    for n in 0..5 {
        let mut shell = Shell::open(&db, dir.path());
        shell.start();
        assert_eq!(shell.names().len(), n);
        shell.create(&format!("Habit {n}"));
    }
}

#[test]
fn export_then_import_through_the_io_worker() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Shell::open(&dir.path().join("a.db"), &dir.path().join("a"));
    a.start();
    a.create("Read");
    a.create("Run");
    a.send(&Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::ExportDb,
    }));
    let path = a
        .platform
        .iter()
        .find_map(|p| match p {
            PlatformOperation::ShareFile { path, .. } => Some(path.clone()),
            _ => None,
        })
        .expect("the export is shared");
    assert!(path.contains("/a/Backups/Loop Habits Backup 2015-01-25 120000.db"));
    // The startup auto-backup wrote one too (same second: same file).
    assert!(Path::new(&path).exists());

    // Another install imports it (the picked file is a temporary copy).
    let copy = dir.path().join("import-copy");
    std::fs::copy(&path, &copy).unwrap();
    let mut b = Shell::open(&dir.path().join("b.db"), &dir.path().join("b"));
    b.start();
    b.send(&Event::ImportData(ImportEvent::FilePicked {
        path: Some(copy.to_str().unwrap().to_owned()),
    }));
    assert_eq!(b.names(), ["Read", "Run"]);
    assert!(b.platform.contains(&PlatformOperation::ShowMessage {
        text: "Habits imported successfully.".to_owned()
    }));
    assert!(!copy.exists(), "the temporary copy is deleted");

    // Not a Loop database.
    let junk = dir.path().join("junk");
    std::fs::write(&junk, "nope").unwrap();
    b.send(&Event::ImportData(ImportEvent::FilePicked {
        path: Some(junk.to_str().unwrap().to_owned()),
    }));
    assert!(b.platform.contains(&PlatformOperation::ShowMessage {
        text: "File not recognized.".to_owned()
    }));
}

/// Upstream `BackupTest.shouldExportBackupToPublicFolder`, through the FFI:
/// with a folder picked, "Export full backup" lands in it and is shared, and
/// automatic backups keep five there.
#[test]
fn backups_go_to_a_picked_folder() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Download");
    fs::create_dir(&folder).unwrap();
    let files = dir.path().join("files");
    let mut shell = Shell::open(&dir.path().join("habits.db"), &files);
    shell.start();
    shell.create("Read");
    shell.send(&Event::List(ListEvent::OpenSettings));
    shell.pick = Some(folder.clone());
    shell.send(&Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::PublicBackupFolder,
    }));
    let row = shell
        .view()
        .settings
        .unwrap()
        .sections
        .into_iter()
        .flat_map(|s| s.items)
        .find(|i| i.key == SettingKey::PublicBackupFolder)
        .unwrap();
    assert_eq!(row.summary, "Folder Download");

    shell.send(&Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::ExportDb,
    }));
    let name = "Loop Habits Backup 2015-01-25 120000.db";
    let copy = fs::read(folder.join(name)).expect("the export is in the folder");
    assert!(copy.starts_with(b"SQLite format 3\0"));
    let shared = shell
        .platform
        .iter()
        .find_map(|p| match p {
            PlatformOperation::ShareFile { path, .. } => Some(path.clone()),
            _ => None,
        })
        .expect("the export is shared");
    assert_eq!(
        shared,
        files.join("cache/Backups").join(name).to_str().unwrap()
    );
    assert_eq!(fs::read(&shared).unwrap(), copy);

    // Seven older backups and an unrelated file: on resume, the newest five
    // backups stay (the export among them) and nothing else is touched.
    for d in 1..=7 {
        let old = folder.join(format!("Loop Habits Backup old-{d}.db"));
        fs::write(&old, "old").unwrap();
        let age = Duration::from_secs(86_400 * d);
        let file = fs::File::options().write(true).open(&old).unwrap();
        file.set_modified(std::time::SystemTime::now() - age)
            .unwrap();
    }
    fs::write(folder.join("notes.txt"), "keep").unwrap();
    shell.send(&Event::App(AppEvent::Foreground));
    let mut left: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            name,
            "Loop Habits Backup old-1.db",
            "Loop Habits Backup old-2.db",
            "Loop Habits Backup old-3.db",
            "Loop Habits Backup old-4.db",
            "notes.txt"
        ]
    );
}

#[test]
fn unusable_database_runs_unpersisted() {
    let dir = tempfile::tempdir().unwrap();
    // The database path is a directory: every Store op answers Error.
    let mut shell = Shell::open(dir.path(), dir.path());
    shell.start();
    shell.create("Read");
    assert_eq!(shell.names(), ["Read"]);
    assert!(shell.platform.contains(&PlatformOperation::ShowMessage {
        text: "Failed to save changes.".to_owned()
    }));
}

/// The same byte fixtures as the Kotlin shell's `WireFormatTest`
/// (shells/android/app/src/test/.../WireFormatTest.kt). Change both together.
#[test]
fn wire_format_fixtures() {
    assert_eq!(
        encode(&Event::App(AppEvent::Foreground)),
        [0, 0, 0, 0, 1, 0, 0, 0]
    );
    assert_eq!(
        encode(&Event::List(ListEvent::CreateHabit)),
        [1, 0, 0, 0, 6, 0, 0, 0]
    );
    assert_eq!(
        encode(&TimeResult::Now {
            epoch_ms: 1,
            utc_offset_ms: 2
        }),
        [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0]
    );
    assert_eq!(
        encode(&AuthResult::Session { session: None }),
        [0, 0, 0, 0, 0]
    );

    // What `process_effects` receives for one Time::Now with id 7.
    let batch: Vec<Request<EffectFfi>> = BincodeFfiFormat::deserialize(&[
        1, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0,
    ])
    .unwrap();
    assert!(matches!(
        batch.as_slice(),
        [Request {
            id: EffectId(7),
            effect: EffectFfi::Time(TimeOperation::Now),
        }]
    ));
}
