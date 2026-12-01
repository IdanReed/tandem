//! Drives the FFI surface exactly as a shell would — bincode bytes in,
//! `process_effects` callbacks out — against a real SQLite file.

use std::{
    path::Path,
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::Duration,
};

use crux_core::bridge::{BincodeFfiFormat, FfiFormat, Request};
use habits_core::{Event, LOADING, ViewModel};
use habits_ffi::{CoreFfi, CruxShell, EffectFfi};

const TIMEOUT: Duration = Duration::from_secs(10);

/// A shell that records every `process_effects` call.
struct RecordingShell(Sender<Vec<u8>>);

impl CruxShell for RecordingShell {
    fn process_effects(&self, bytes: Vec<u8>) {
        let _ = self.0.send(bytes);
    }
}

struct Shell {
    core: CoreFfi,
    effects: Receiver<Vec<u8>>,
}

impl Shell {
    fn open(db: &Path) -> Self {
        let (tx, effects) = channel();
        let core = CoreFfi::new(
            Arc::new(RecordingShell(tx)),
            db.to_str().unwrap().to_owned(),
        );
        Self { core, effects }
    }

    fn send(&self, event: &Event) {
        let mut bytes = Vec::new();
        BincodeFfiFormat::serialize(&mut bytes, event).unwrap();
        self.core.update(&bytes);
    }

    /// The next `process_effects` batch, decoded.
    fn next_batch(&self) -> Vec<Request<EffectFfi>> {
        let bytes = self
            .effects
            .recv_timeout(TIMEOUT)
            .expect("no effects reached the shell");
        BincodeFfiFormat::deserialize(&bytes).expect("shell-visible effects decode as EffectFfi")
    }

    /// Exactly one Render arrives, then nothing else.
    fn expect_only_render(&self) {
        let batch = self.next_batch();
        assert!(
            matches!(
                batch.as_slice(),
                [Request {
                    effect: EffectFfi::Render(_),
                    ..
                }]
            ),
            "expected a single Render, got {} requests",
            batch.len()
        );
        self.expect_quiet();
    }

    fn expect_quiet(&self) {
        assert!(matches!(
            self.effects.recv_timeout(Duration::from_millis(200)),
            Err(RecvTimeoutError::Timeout)
        ));
    }

    fn count(&self) -> String {
        let view: ViewModel = BincodeFfiFormat::deserialize(&self.core.view()).unwrap();
        view.count
    }

    /// What a shell does on launch.
    fn start(&self) {
        assert_eq!(self.count(), LOADING);
        self.send(&Event::Start);
        self.expect_only_render();
    }
}

#[test]
fn count_persists_across_cores_through_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("files/databases/habits.db");

    let shell = Shell::open(&db);
    shell.start();
    assert_eq!(shell.count(), "0");

    shell.send(&Event::Increment);
    shell.expect_only_render();
    shell.send(&Event::Increment);
    shell.expect_only_render();
    assert_eq!(shell.count(), "2");
    // Drop right away: closing must flush the queued writes.
    drop(shell);

    let shell = Shell::open(&db);
    shell.start();
    assert_eq!(shell.count(), "2");
    shell.send(&Event::Decrement);
    shell.expect_only_render();
    assert_eq!(shell.count(), "1");
    drop(shell);

    let shell = Shell::open(&db);
    shell.start();
    assert_eq!(shell.count(), "1");
    shell.send(&Event::Reset);
    shell.expect_only_render();
    drop(shell);

    let shell = Shell::open(&db);
    shell.start();
    assert_eq!(shell.count(), "0");
}

#[test]
fn a_second_start_reads_back_every_earlier_write() {
    let dir = tempfile::tempdir().unwrap();
    let shell = Shell::open(&dir.path().join("habits.db"));
    shell.start();

    for _ in 0..5 {
        shell.send(&Event::Increment);
        shell.expect_only_render();
    }
    // Get is queued behind the five Puts on the same worker.
    shell.send(&Event::Start);
    shell.expect_only_render();
    assert_eq!(shell.count(), "5");
}

#[test]
fn edits_before_load_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let shell = Shell::open(&dir.path().join("habits.db"));

    shell.send(&Event::Increment);
    shell.expect_quiet();
    assert_eq!(shell.count(), LOADING);

    shell.start();
    assert_eq!(shell.count(), "0");
}

#[test]
fn unusable_database_degrades_to_an_unpersisted_counter() {
    let dir = tempfile::tempdir().unwrap();
    // The database path is a directory: every Store op answers Error.
    let shell = Shell::open(dir.path());
    shell.start();
    assert_eq!(shell.count(), "0");

    shell.send(&Event::Increment);
    shell.expect_only_render();
    assert_eq!(shell.count(), "1");
}

/// The same byte fixtures as the Kotlin shell's `WireFormatTest`
/// (shells/android/app/src/test/.../WireFormatTest.kt). Change both together.
#[test]
fn wire_format_fixtures() {
    fn encode<T: serde::Serialize>(value: &T) -> Vec<u8> {
        let mut bytes = Vec::new();
        BincodeFfiFormat::serialize(&mut bytes, value).unwrap();
        bytes
    }

    assert_eq!(encode(&Event::Start), [0, 0, 0, 0]);
    assert_eq!(encode(&Event::Increment), [1, 0, 0, 0]);
    assert_eq!(encode(&Event::Decrement), [2, 0, 0, 0]);
    assert_eq!(encode(&Event::Reset), [3, 0, 0, 0]);

    let view = ViewModel {
        count: "-7".to_owned(),
    };
    assert_eq!(encode(&view), [2, 0, 0, 0, 0, 0, 0, 0, b'-', b'7']);

    // What `process_effects` receives for one Render with id 7.
    let batch: Vec<Request<EffectFfi>> =
        BincodeFfiFormat::deserialize(&[1, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0]).unwrap();
    assert!(matches!(
        batch.as_slice(),
        [Request {
            id: crux_core::bridge::EffectId(7),
            effect: EffectFfi::Render(_),
        }]
    ));
}

#[test]
fn many_cores_can_come_and_go() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("habits.db");
    for expected in 0..10 {
        let shell = Shell::open(&db);
        shell.start();
        assert_eq!(shell.count(), expected.to_string());
        shell.send(&Event::Increment);
        shell.expect_only_render();
    }
}
