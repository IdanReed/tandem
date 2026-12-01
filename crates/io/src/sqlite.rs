//! Connection helpers and column readers that mirror upstream's
//! `PreparedStatement.get*OrNull` (SQLite's own type coercions, then NULL as
//! `None`).

use std::path::Path;
use std::time::Duration;

use rusqlite::backup::Backup;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, Row};

use crate::error::Result;
use crate::migrations::configure_connection;

/// Copies the database at `path` into a new in-memory connection, so that
/// migrating it never touches the user's file. The source is opened
/// read-only; the copy goes through SQLite's backup API, so a WAL file is
/// honoured.
pub fn open_copy_in_memory(path: &Path) -> Result<Connection> {
    let src = open_read_only(path)?;
    let mut mem = Connection::open_in_memory()?;
    copy_database(&src, &mut mem)?;
    configure_connection(&mem)?;
    Ok(mem)
}

/// Copies the whole main database of `src` over `dst` (SQLite backup API).
pub(crate) fn copy_database(src: &Connection, dst: &mut Connection) -> Result<()> {
    let backup = Backup::new(src, dst)?;
    backup.run_to_completion(4096, Duration::from_millis(5), None)?;
    Ok(())
}

pub fn open_read_only(path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    configure_connection(&conn)?;
    Ok(conn)
}

/// SQLite's text-to-integer coercion (`sqlite3Atoi64` on the longest numeric
/// prefix): leading spaces, an optional sign, digits; anything else stops it.
fn text_to_i64(bytes: &[u8]) -> i64 {
    let s = String::from_utf8_lossy(bytes);
    let s = s.trim_start();
    if let Ok(v) = s.parse::<i64>() {
        return v;
    }
    let mut end = 0;
    for (i, c) in s.char_indices() {
        if c.is_ascii_digit() || (i == 0 && (c == '-' || c == '+')) {
            end = i + c.len_utf8();
        } else {
            break;
        }
    }
    s[..end].parse::<i64>().unwrap_or(0)
}

fn text_to_f64(bytes: &[u8]) -> f64 {
    let s = String::from_utf8_lossy(bytes);
    let s = s.trim();
    s.parse::<f64>()
        .unwrap_or_else(|_| text_to_i64(s.as_bytes()) as f64)
}

/// `getLongOrNull`.
pub fn long_or_null(row: &Row<'_>, idx: usize) -> Result<Option<i64>> {
    Ok(match row.get_ref(idx)? {
        ValueRef::Null => None,
        ValueRef::Integer(i) => Some(i),
        ValueRef::Real(f) => Some(f as i64),
        ValueRef::Text(t) | ValueRef::Blob(t) => Some(text_to_i64(t)),
    })
}

/// `getIntOrNull`: the 64-bit value truncated to 32 bits, like
/// `sqlite3_column_int` and Android's `Cursor.getInt`.
pub fn int_or_null(row: &Row<'_>, idx: usize) -> Result<Option<i32>> {
    Ok(long_or_null(row, idx)?.map(|v| v as i32))
}

/// `getRealOrNull`.
pub fn real_or_null(row: &Row<'_>, idx: usize) -> Result<Option<f64>> {
    Ok(match row.get_ref(idx)? {
        ValueRef::Null => None,
        ValueRef::Integer(i) => Some(i as f64),
        ValueRef::Real(f) => Some(f),
        ValueRef::Text(t) | ValueRef::Blob(t) => Some(text_to_f64(t)),
    })
}

/// `getTextOrNull`.
pub fn text_or_null(row: &Row<'_>, idx: usize) -> Result<Option<String>> {
    Ok(match row.get_ref(idx)? {
        ValueRef::Null => None,
        ValueRef::Integer(i) => Some(i.to_string()),
        ValueRef::Real(f) => Some(f.to_string()),
        ValueRef::Text(t) | ValueRef::Blob(t) => Some(String::from_utf8_lossy(t).into_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coercions() {
        assert_eq!(text_to_i64(b"42"), 42);
        assert_eq!(text_to_i64(b"  -7abc"), -7);
        assert_eq!(text_to_i64(b"3.9"), 3);
        assert_eq!(text_to_i64(b"abc"), 0);
        assert_eq!(text_to_f64(b"2.5"), 2.5);
        assert_eq!(text_to_f64(b"x"), 0.0);
    }
}
