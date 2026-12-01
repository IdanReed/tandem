//! The Rust-side handler for `habits_core::Effect::Store`.
//!
//! One worker thread owns the SQLite connection and serves requests in FIFO
//! order, so writes land in the order the core issued them and a later `Get`
//! always sees every earlier `Put`. Results go back through the
//! [`EffectRouter`](crux_core::effects::EffectRouter) via [`ResolveSink`],
//! which re-routes any follow-up effects (e.g. `Render` to the shell).

use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, PoisonError, Weak,
        mpsc::{Sender, channel},
    },
    thread::{self, JoinHandle},
};

use crux_core::{Request, effects::ResolveSink};
use habits_core::{StoreOperation, StoreResult};
use rusqlite::{Connection, OptionalExtension, params};

/// A key-value table in a SQLite file. M2 replaces this with `crates/store`.
pub struct SqliteStore {
    conn: Result<Connection, String>,
}

impl SqliteStore {
    /// Open (creating if needed) the database at `path`. Failure is not fatal:
    /// every operation then answers [`StoreResult::Error`].
    #[must_use]
    pub fn open(path: &Path) -> Self {
        Self {
            conn: Self::try_open(path).map_err(|e| format!("open {}: {e}", path.display())),
        }
    }

    fn try_open(path: &Path) -> Result<Connection, Box<dyn std::error::Error>> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS kv (
                 key   TEXT PRIMARY KEY NOT NULL,
                 value BLOB NOT NULL
             ) STRICT;",
        )?;
        Ok(conn)
    }

    /// Perform one operation.
    pub fn execute(&mut self, operation: &StoreOperation) -> StoreResult {
        let conn = match &self.conn {
            Ok(conn) => conn,
            Err(message) => {
                return StoreResult::Error {
                    message: message.clone(),
                };
            }
        };
        let result = match operation {
            StoreOperation::Get { key } => conn
                .query_row("SELECT value FROM kv WHERE key = ?1", params![key], |row| {
                    row.get::<_, Vec<u8>>(0)
                })
                .optional()
                .map(|value| StoreResult::Value { value }),
            StoreOperation::Put { key, value } => conn
                .execute(
                    "INSERT INTO kv (key, value) VALUES (?1, ?2)
                     ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                    params![key, value],
                )
                .map(|_| StoreResult::Written),
        };
        result.unwrap_or_else(|e| StoreResult::Error {
            message: e.to_string(),
        })
    }
}

/// Owns the store worker thread.
///
/// [`StoreHandler::shutdown`] (also run on drop) closes the queue, lets the
/// worker flush every request already queued, and waits for it, so a fresh
/// core on the same file never races a write from the previous one.
pub struct StoreHandler {
    jobs: Mutex<Option<Sender<Request<StoreOperation>>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl StoreHandler {
    /// Start the worker. The database is opened on the worker, off the
    /// caller's (typically the UI) thread.
    ///
    /// # Panics
    /// If the OS refuses to spawn a thread.
    pub fn spawn<R>(db_path: PathBuf, sink: Weak<R>) -> Self
    where
        R: ResolveSink<StoreOperation> + Send + Sync + 'static,
    {
        let (jobs, queue) = channel::<Request<StoreOperation>>();
        let worker = thread::Builder::new()
            .name("habits-store".to_owned())
            .spawn(move || {
                let mut store = SqliteStore::open(&db_path);
                while let Ok(mut request) = queue.recv() {
                    let output = store.execute(&request.operation);
                    // While the router is being torn down there is nobody to
                    // tell, but the write above still happened.
                    if let Some(sink) = sink.upgrade() {
                        // Only fails if this request was already resolved,
                        // which a once-only Store request never is.
                        let _ = sink.resolve_request(&mut request, output);
                    }
                }
            })
            .expect("failed to spawn the store worker thread");

        Self {
            jobs: Mutex::new(Some(jobs)),
            worker: Mutex::new(Some(worker)),
        }
    }

    /// Queue a request. Never blocks on I/O. Dropped after [`Self::shutdown`].
    pub fn handle(&self, request: Request<StoreOperation>) {
        if let Some(jobs) = &*lock(&self.jobs) {
            // Err only once the worker has exited, i.e. during teardown.
            let _ = jobs.send(request);
        }
    }

    /// Stop accepting requests, flush the queued ones, and wait for the
    /// worker (unless called on the worker itself). Idempotent.
    ///
    /// Requests resolved during the flush still route their follow-up
    /// effects, so the shell's `process_effects` must not block on the
    /// thread calling this.
    pub fn shutdown(&self) {
        drop(lock(&self.jobs).take());
        let worker = lock(&self.worker).take();
        if let Some(worker) = worker
            && worker.thread().id() != thread::current().id()
        {
            let _ = worker.join();
        }
    }
}

impl Drop for StoreHandler {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(key: &str) -> StoreOperation {
        StoreOperation::Get {
            key: key.to_owned(),
        }
    }

    fn put(key: &str, value: &[u8]) -> StoreOperation {
        StoreOperation::Put {
            key: key.to_owned(),
            value: value.to_vec(),
        }
    }

    #[test]
    fn get_put_overwrite_and_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/dir/habits.db");

        let mut store = SqliteStore::open(&path);
        assert_eq!(store.execute(&get("a")), StoreResult::Value { value: None });
        assert_eq!(store.execute(&put("a", b"one")), StoreResult::Written);
        assert_eq!(store.execute(&put("a", b"two")), StoreResult::Written);
        assert_eq!(store.execute(&put("b", b"")), StoreResult::Written);
        assert_eq!(
            store.execute(&get("a")),
            StoreResult::Value {
                value: Some(b"two".to_vec())
            }
        );
        drop(store);

        let mut reopened = SqliteStore::open(&path);
        assert_eq!(
            reopened.execute(&get("a")),
            StoreResult::Value {
                value: Some(b"two".to_vec())
            }
        );
        assert_eq!(
            reopened.execute(&get("b")),
            StoreResult::Value {
                value: Some(Vec::new())
            }
        );
    }

    #[test]
    fn unopenable_store_answers_errors() {
        let dir = tempfile::tempdir().unwrap();
        // A directory where the database file should be.
        let mut store = SqliteStore::open(dir.path());
        assert!(matches!(
            store.execute(&get("a")),
            StoreResult::Error { .. }
        ));
        assert!(matches!(
            store.execute(&put("a", b"x")),
            StoreResult::Error { .. }
        ));
    }
}
