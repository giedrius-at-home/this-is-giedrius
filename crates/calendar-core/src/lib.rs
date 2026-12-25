//! Calendar: the owner's calendars as the backend keeps them.
//!
//! Its own SQLite file (`calendar.sqlite3`). Every method answers the short
//! error text the UI shows.

mod entries;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use calendar_types::{CalendarInfo, GeneralNote, Role};
use rusqlite::{Connection, OptionalExtension, params};

pub type Res<T> = Result<T, String>;

pub(crate) fn db<T>(result: rusqlite::Result<T>) -> Res<T> {
    result.map_err(|e| format!("The calendar data could not be read or written ({e})."))
}

/// What a calendar is first used for: the primary one for its details, one
/// the owner owns for events, any other not at all.
pub fn default_role(primary: bool, owned: bool) -> Role {
    if primary {
        Role::Details
    } else if owned {
        Role::Events
    } else {
        Role::NotRead
    }
}

fn role_text(role: Role) -> &'static str {
    match role {
        Role::Events => "events",
        Role::Details => "details",
        Role::NotRead => "not_read",
    }
}

fn role_of(text: &str) -> Role {
    match text {
        "events" => Role::Events,
        "details" => Role::Details,
        _ => Role::NotRead,
    }
}

/// The settings key the general note is kept under, as JSON.
const GENERAL_NOTE: &str = "general_note";

/// The settings key that marks a calendar not read since it became
/// readable: added, back in Google's list, or read again after Not read.
/// Until a window of it is stored, its removed entries say nothing of
/// what Google deleted.
fn unread_key(calendar_id: &str) -> String {
    format!("unread:{calendar_id}")
}

pub(crate) fn mark_unread(tx: &rusqlite::Transaction<'_>, calendar_id: &str) -> Res<()> {
    db(tx.execute(
        "INSERT INTO settings (key, value) VALUES (?1, '1')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [unread_key(calendar_id)],
    ))?;
    Ok(())
}

pub(crate) fn mark_read(tx: &rusqlite::Transaction<'_>, calendar_id: &str) -> Res<()> {
    db(tx.execute(
        "DELETE FROM settings WHERE key = ?1",
        [unread_key(calendar_id)],
    ))?;
    Ok(())
}

#[derive(Debug)]
pub struct Service {
    conn: Mutex<Connection>,
}

impl Service {
    /// Open (and create) the calendar data at `path`.
    pub fn open(path: &Path) -> Res<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("No calendar data folder: {e}"))?;
        }
        let conn = db(Connection::open(path))?;
        db(conn.pragma_update(None, "journal_mode", "WAL"))?;
        db(conn.pragma_update(None, "foreign_keys", true))?;
        let version: i64 = db(conn.query_row("PRAGMA user_version", [], |r| r.get(0)))?;
        if version < 1 {
            db(conn.execute_batch(&format!(
                "BEGIN; {} PRAGMA user_version = 1; COMMIT;",
                include_str!("schema.sql")
            )))?;
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub(crate) fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn calendars(&self) -> Res<Vec<CalendarInfo>> {
        let conn = self.conn();
        let mut stmt = db(conn.prepare(
            "SELECT id, name, is_primary, owned, role FROM calendars
             ORDER BY is_primary DESC, name COLLATE NOCASE, id",
        ))?;
        let rows = db(stmt.query_map([], |r| {
            Ok(CalendarInfo {
                id: r.get(0)?,
                name: r.get(1)?,
                primary: r.get(2)?,
                owned: r.get(3)?,
                role: role_of(&r.get::<_, String>(4)?),
            })
        }))?;
        db(rows.collect())
    }

    /// Keeps the role of a known calendar; a new one gets its
    /// [`default_role`]. A calendar not in `seen` (id, name, primary, owned)
    /// is dropped and its entries marked removed.
    pub fn set_calendars(&self, seen: &[(String, String, bool, bool)]) -> Res<()> {
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        for (id, name, primary, owned) in seen {
            let known: bool = db(tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM calendars WHERE id = ?1)",
                [id],
                |r| r.get(0),
            ))?;
            if !known {
                mark_unread(&tx, id)?;
            }
            db(tx.execute(
                "INSERT INTO calendars (id, name, is_primary, owned, role)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name, is_primary = excluded.is_primary,
                   owned = excluded.owned",
                params![
                    id,
                    name,
                    primary,
                    owned,
                    role_text(default_role(*primary, *owned))
                ],
            ))?;
        }
        let known: Vec<String> = {
            let mut stmt = db(tx.prepare("SELECT id FROM calendars"))?;
            let rows = db(stmt.query_map([], |r| r.get(0)))?;
            db(rows.collect())?
        };
        for id in known {
            if !seen.iter().any(|(s, ..)| *s == id) {
                db(tx.execute(
                    "UPDATE entries SET removed = 1 WHERE calendar_id = ?1",
                    [&id],
                ))?;
                db(tx.execute("DELETE FROM calendars WHERE id = ?1", [&id]))?;
            }
        }
        db(tx.commit())
    }

    /// Set what is done with a calendar; `NotRead` marks its entries removed.
    pub fn set_role(&self, calendar_id: &str, role: Role) -> Res<()> {
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        let was: Option<String> = db(tx
            .query_row(
                "SELECT role FROM calendars WHERE id = ?1",
                [calendar_id],
                |r| r.get(0),
            )
            .optional())?;
        if was.is_some_and(|was| role_of(&was) == Role::NotRead) && role != Role::NotRead {
            mark_unread(&tx, calendar_id)?;
        }
        let changed = db(tx.execute(
            "UPDATE calendars SET role = ?2 WHERE id = ?1",
            params![calendar_id, role_text(role)],
        ))?;
        if changed == 0 {
            return Err("That calendar is not known.".to_owned());
        }
        if role == Role::NotRead {
            db(tx.execute(
                "UPDATE entries SET removed = 1 WHERE calendar_id = ?1",
                [calendar_id],
            ))?;
        }
        db(tx.commit())
    }

    /// The calendars not read since they became readable (added, back in
    /// Google's list, or read again after Not read): until a window of one
    /// is stored, its removed entries are not deletions in Google.
    pub fn unread_calendars(&self) -> Res<Vec<String>> {
        let conn = self.conn();
        let mut stmt = db(conn.prepare(
            "SELECT substr(key, 8) FROM settings WHERE key LIKE 'unread:%' ORDER BY key",
        ))?;
        let rows = db(stmt.query_map([], |r| r.get(0)))?;
        db(rows.collect())
    }

    /// What the owner can and cannot do for now; empty before they say.
    pub fn general_note(&self) -> Res<GeneralNote> {
        match self.setting(GENERAL_NOTE)? {
            Some(json) => serde_json::from_str(&json)
                .map_err(|e| format!("The note could not be read ({e}).")),
            None => Ok(GeneralNote::default()),
        }
    }

    /// Replace the note with `can` and `cannot`, saved on `today`. Both
    /// empty clears it.
    pub fn save_general_note(&self, can: &str, cannot: &str, today: &str) -> Res<GeneralNote> {
        let side = |text: &str| {
            let text = text.trim();
            if text.chars().count() > GeneralNote::MAX {
                return Err(format!(
                    "Keep each side of the note under {} characters.",
                    GeneralNote::MAX
                ));
            }
            Ok(text.to_owned())
        };
        let note = GeneralNote {
            can: side(can)?,
            cannot: side(cannot)?,
            updated_on: today.to_owned(),
        };
        let json = serde_json::to_string(&note).map_err(|e| e.to_string())?;
        self.set_setting(GENERAL_NOTE, &json)?;
        Ok(note)
    }

    pub fn setting(&self, key: &str) -> Res<Option<String>> {
        db(self
            .conn()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Res<()> {
        db(self.conn().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        ))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
