//! S3 spike: a tiny C ABI that the SwiftUI shell and the Linux `swift test`
//! harness call into. It stands in for `crates/ffi` until BoltFFI lands.
//! The C header is `shells/ios/Sources/CHabitsFFI/habits_spike.h`; keep the two in sync.

use std::ffi::c_char;

/// The value the "Hello from Rust" screen shows.
#[unsafe(no_mangle)]
pub extern "C" fn habits_spike_answer() -> i32 {
    42
}

#[unsafe(no_mangle)]
pub extern "C" fn habits_spike_add(a: i32, b: i32) -> i32 {
    a.wrapping_add(b)
}

/// Runs `SELECT 40 + 2` on an in-memory SQLite database, proving the bundled
/// SQLite C code was compiled for the target and linked in.
/// Returns -1 when built without the `sqlite` feature, -2 on SQLite errors.
#[unsafe(no_mangle)]
pub extern "C" fn habits_spike_sqlite_answer() -> i32 {
    sqlite_answer()
}

#[cfg(feature = "sqlite")]
fn sqlite_answer() -> i32 {
    let run = || -> rusqlite::Result<i32> {
        let conn = rusqlite::Connection::open_in_memory()?;
        conn.query_row("SELECT 40 + 2", [], |row| row.get(0))
    };
    run().unwrap_or(-2)
}

#[cfg(not(feature = "sqlite"))]
fn sqlite_answer() -> i32 {
    -1
}

fn greeting() -> String {
    let sqlite = if cfg!(feature = "sqlite") {
        sqlite_version()
    } else {
        "off".to_owned()
    };
    format!(
        "{} (target {}, sqlite {})",
        habits_spike_answer(),
        std::env::consts::OS,
        sqlite
    )
}

#[cfg(feature = "sqlite")]
fn sqlite_version() -> String {
    rusqlite::version().to_owned()
}

#[cfg(not(feature = "sqlite"))]
fn sqlite_version() -> String {
    String::new()
}

/// Writes a NUL-terminated greeting into `buf` (snprintf semantics) and
/// returns its full length in bytes, excluding the NUL. A null `buf` or a
/// zero `len` only measures.
///
/// # Safety
/// `buf` must be null or valid for writes of `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn habits_spike_greeting(buf: *mut c_char, len: usize) -> usize {
    let text = greeting();
    let bytes = text.as_bytes();
    if !buf.is_null() && len > 0 {
        let n = bytes.len().min(len - 1);
        // SAFETY: the caller guarantees `buf` is valid for `len` bytes and
        // `n + 1 <= len`.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf.cast::<u8>(), n);
            *buf.add(n) = 0;
        }
    }
    bytes.len()
}
