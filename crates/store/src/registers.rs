//! LWW registers in SQL, shared by the device and server schemas.
//!
//! A habit register is one `habit_registers` row (value as JSON). An entry is
//! one `entries` row holding both of its registers (value and notes), each
//! with its own HLC; an unwritten register holds its default at
//! [`Hlc::ZERO`], exactly like [`habits_sync::EntryRecord`].
//!
//! Merging compares HLCs in Rust with [`Hlc`]'s `Ord` (the stored node is a
//! bit-cast `u64`, so SQL integer order would be wrong), with the same rule as
//! [`habits_sync::Lww::set`]: a write applies only if its HLC is strictly
//! newer than the register's.

use habits_domain::{Entry, LocalDate};
use habits_sync::{Change, HabitField, Hlc, ReplicaState};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{Error, Result};

/// Which rows a query touches: the device's (no user column) or one user's.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Scope {
    Device,
    User(i64),
}

impl Scope {
    /// The value bound to `?1` in every statement.
    fn user(self) -> Option<i64> {
        match self {
            Scope::Device => None,
            Scope::User(id) => Some(id),
        }
    }
}

/// (user column list prefix, row condition, user value prefix) for `scope`.
fn sql_parts(scope: Scope) -> (&'static str, &'static str, &'static str) {
    match scope {
        Scope::Device => ("", "?1 IS NULL", ""),
        Scope::User(_) => ("user_id, ", "user_id = ?1", "?1, "),
    }
}

pub(crate) fn hlc_from_row(wall: i64, counter: i64, node: i64) -> Result<Hlc> {
    let counter = u32::try_from(counter)
        .map_err(|_| Error::Invalid(format!("HLC counter out of range: {counter}")))?;
    Ok(Hlc {
        wall_ms: wall,
        counter,
        node: node as u64,
    })
}

fn hlc_cols(hlc: Hlc) -> (i64, i64, i64) {
    (hlc.wall_ms, i64::from(hlc.counter), hlc.node as i64)
}

/// `HabitField` as (field name, JSON value), and back. Uses the wire
/// encoding (`{"field": ..., "value": ...}`), so names match the protocol.
pub(crate) fn split_field(field: &HabitField) -> Result<(String, String)> {
    let json = serde_json::to_value(field).map_err(|e| Error::Invalid(e.to_string()))?;
    let name = json
        .get("field")
        .and_then(|f| f.as_str())
        .ok_or_else(|| Error::Invalid(format!("unexpected field encoding: {json}")))?
        .to_owned();
    let value = json
        .get("value")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    Ok((name, value.to_string()))
}

pub(crate) fn join_field(name: &str, value: &str) -> Result<HabitField> {
    let value: serde_json::Value = serde_json::from_str(value)
        .map_err(|e| Error::Invalid(format!("habit field {name}: {e}")))?;
    serde_json::from_value(serde_json::json!({ "field": name, "value": value }))
        .map_err(|e| Error::Invalid(format!("habit field {name}: {e}")))
}

/// Rejects changes the store cannot represent faithfully.
pub(crate) fn validate(change: &Change) -> Result<()> {
    if let Change::Habit {
        field: HabitField::TargetValue(v),
        ..
    } = change
        && !v.is_finite()
    {
        return Err(Error::Invalid(format!("target value must be finite: {v}")));
    }
    Ok(())
}

/// Register key used by the server's compacted change log: the habit field
/// name, or `value:<day>` / `notes:<day>` for entries.
pub(crate) fn register_key(change: &Change) -> Result<String> {
    Ok(match change {
        Change::Habit { field, .. } => split_field(field)?.0,
        Change::EntryValue { day, .. } => format!("value:{}", day.0),
        Change::EntryNotes { day, .. } => format!("notes:{}", day.0),
    })
}

/// LWW-merges one change into the register tables. Returns whether it won
/// (changed a register).
pub(crate) fn merge(conn: &Connection, scope: Scope, change: &Change) -> Result<bool> {
    validate(change)?;
    let user = scope.user();
    // Every statement binds `?1` = user id (NULL on the device, whose tables
    // have no user column), so one parameter list serves both schemas.
    let (user_col, user_cond, user_val) = sql_parts(scope);
    match change {
        Change::Habit { habit, field, hlc } => {
            let (name, value) = split_field(field)?;
            let current: Option<Hlc> = conn
                .prepare_cached(&format!(
                    "SELECT hlc_wall, hlc_counter, hlc_node FROM habit_registers
                     WHERE {user_cond} AND habit = ?2 AND field = ?3"
                ))?
                .query_row(params![user, habit, name], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .optional()?
                .map(|(w, c, n)| hlc_from_row(w, c, n))
                .transpose()?;
            if *hlc <= current.unwrap_or(Hlc::ZERO) {
                return Ok(false);
            }
            let (w, c, n) = hlc_cols(*hlc);
            conn.prepare_cached(&format!(
                "INSERT INTO habit_registers ({user_col}habit, field, value, hlc_wall, hlc_counter, hlc_node)
                 VALUES ({user_val}?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT DO UPDATE SET value = excluded.value, hlc_wall = excluded.hlc_wall,
                     hlc_counter = excluded.hlc_counter, hlc_node = excluded.hlc_node"
            ))?
            .execute(params![user, habit, name, value, w, c, n])?;
            Ok(true)
        }
        Change::EntryValue {
            habit,
            day,
            value,
            hlc,
        } => merge_entry(conn, scope, habit, *day, *hlc, EntryReg::Value(*value)),
        Change::EntryNotes {
            habit,
            day,
            notes,
            hlc,
        } => merge_entry(conn, scope, habit, *day, *hlc, EntryReg::Notes(notes)),
    }
}

enum EntryReg<'a> {
    Value(i32),
    Notes(&'a str),
}

fn merge_entry(
    conn: &Connection,
    scope: Scope,
    habit: &str,
    day: LocalDate,
    hlc: Hlc,
    reg: EntryReg<'_>,
) -> Result<bool> {
    let user = scope.user();
    let (user_col, user_cond, user_val) = sql_parts(scope);
    let prefix = match reg {
        EntryReg::Value(_) => "value",
        EntryReg::Notes(_) => "notes",
    };
    let current: Option<Hlc> = conn
        .prepare_cached(&format!(
            "SELECT {prefix}_wall, {prefix}_counter, {prefix}_node FROM entries
             WHERE {user_cond} AND habit = ?2 AND day = ?3"
        ))?
        .query_row(params![user, habit, day.0], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?
        .map(|(w, c, n)| hlc_from_row(w, c, n))
        .transpose()?;
    if hlc <= current.unwrap_or(Hlc::ZERO) {
        return Ok(false);
    }
    let (w, c, n) = hlc_cols(hlc);
    if current.is_none() {
        // New row: the other register stays unwritten (default at Hlc::ZERO).
        let (value, notes, vh, nh) = match reg {
            EntryReg::Value(v) => (v, "", (w, c, n), (0, 0, 0)),
            EntryReg::Notes(s) => (Entry::UNKNOWN, s, (0, 0, 0), (w, c, n)),
        };
        conn.prepare_cached(&format!(
            "INSERT INTO entries ({user_col}habit, day, value, value_wall, value_counter, value_node,
                                  notes, notes_wall, notes_counter, notes_node)
             VALUES ({user_val}?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
        ))?
        .execute(params![
            user, habit, day.0, value, vh.0, vh.1, vh.2, notes, nh.0, nh.1, nh.2
        ])?;
    } else {
        let sql = format!(
            "UPDATE entries SET {prefix} = ?4, {prefix}_wall = ?5, {prefix}_counter = ?6,
                 {prefix}_node = ?7
             WHERE {user_cond} AND habit = ?2 AND day = ?3"
        );
        let mut stmt = conn.prepare_cached(&sql)?;
        match reg {
            EntryReg::Value(v) => stmt.execute(params![user, habit, day.0, v, w, c, n])?,
            EntryReg::Notes(s) => stmt.execute(params![user, habit, day.0, s, w, c, n])?,
        };
    }
    Ok(true)
}

/// Rebuilds the replica state from the register tables.
pub(crate) fn load_state(conn: &Connection, scope: Scope) -> Result<ReplicaState> {
    let user = scope.user();
    let (_, user_cond, _) = sql_parts(scope);
    let mut state = ReplicaState::new();

    let mut stmt = conn.prepare(&format!(
        "SELECT habit, field, value, hlc_wall, hlc_counter, hlc_node FROM habit_registers
         WHERE {user_cond}"
    ))?;
    let mut rows = stmt.query(params![user])?;
    while let Some(r) = rows.next()? {
        let habit: String = r.get(0)?;
        let name: String = r.get(1)?;
        let value: String = r.get(2)?;
        let hlc = hlc_from_row(r.get(3)?, r.get(4)?, r.get(5)?)?;
        state.apply(&Change::Habit {
            habit,
            field: join_field(&name, &value)?,
            hlc,
        });
    }

    let mut stmt = conn.prepare(&format!(
        "SELECT habit, day, value, value_wall, value_counter, value_node,
                notes, notes_wall, notes_counter, notes_node
         FROM entries WHERE {user_cond}"
    ))?;
    let mut rows = stmt.query(params![user])?;
    while let Some(r) = rows.next()? {
        let habit: String = r.get(0)?;
        let day = LocalDate(r.get(1)?);
        let value_hlc = hlc_from_row(r.get(3)?, r.get(4)?, r.get(5)?)?;
        let notes_hlc = hlc_from_row(r.get(7)?, r.get(8)?, r.get(9)?)?;
        if value_hlc > Hlc::ZERO {
            state.apply(&Change::EntryValue {
                habit: habit.clone(),
                day,
                value: r.get(2)?,
                hlc: value_hlc,
            });
        }
        if notes_hlc > Hlc::ZERO {
            state.apply(&Change::EntryNotes {
                habit,
                day,
                notes: r.get(6)?,
                hlc: notes_hlc,
            });
        }
    }
    Ok(state)
}

/// Newest HLC stored in any register (`Hlc::ZERO` when empty).
pub(crate) fn max_hlc(conn: &Connection, scope: Scope) -> Result<Hlc> {
    let user = scope.user();
    let (_, user_cond, _) = sql_parts(scope);
    let mut best = Hlc::ZERO;
    for sql in [
        format!("SELECT hlc_wall, hlc_counter, hlc_node FROM habit_registers WHERE {user_cond}"),
        format!("SELECT value_wall, value_counter, value_node FROM entries WHERE {user_cond}"),
        format!("SELECT notes_wall, notes_counter, notes_node FROM entries WHERE {user_cond}"),
    ] {
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(params![user])?;
        while let Some(r) = rows.next()? {
            best = best.max(hlc_from_row(r.get(0)?, r.get(1)?, r.get(2)?)?);
        }
    }
    Ok(best)
}
