//! The entries: stored per calendar window, read by day.

use std::collections::HashSet;

use calendar_types::{Entry, Origin, Read, Role};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{Res, Service, db, role_of};

const COLUMNS: &str = "id, calendar_id, google_id, title, location, all_day, first_day, \
     last_day, starts_at, ends_at, repeating, origin, plain, removed";

fn entry(r: &rusqlite::Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get::<_, i64>(0)?.to_string(),
        calendar_id: r.get(1)?,
        google_id: r.get(2)?,
        title: r.get(3)?,
        location: r.get(4)?,
        all_day: r.get(5)?,
        first_day: r.get(6)?,
        last_day: r.get(7)?,
        starts_at: r.get(8)?,
        ends_at: r.get(9)?,
        repeating: r.get(10)?,
        origin: if r.get::<_, String>(11)? == "app" {
            Origin::App
        } else {
            Origin::Google
        },
        plain: r.get(12)?,
        removed: r.get(13)?,
    })
}

const UNKNOWN: &str = "That calendar entry is not known.";

/// The row id of an entry the app made; an error for an unknown one or one
/// from Google.
fn app_entry(conn: &Connection, id: &str) -> Res<i64> {
    let id: i64 = id.parse().map_err(|_| UNKNOWN.to_owned())?;
    let origin: Option<String> = db(conn
        .query_row("SELECT origin FROM entries WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional())?;
    match origin.as_deref() {
        None => Err(UNKNOWN.to_owned()),
        Some("app") => Ok(id),
        Some(_) => Err("An entry from Google is changed in Google Calendar.".to_owned()),
    }
}

fn between(conn: &Connection, from: &str, to: &str, removed_too: bool) -> Res<Vec<Entry>> {
    let mut stmt = db(conn.prepare(&format!(
        "SELECT {COLUMNS} FROM entries
         WHERE first_day <= ?2 AND last_day >= ?1 AND (?3 OR removed = 0)
         ORDER BY first_day, starts_at, id"
    )))?;
    let rows = db(stmt.query_map(params![from, to, removed_too], entry))?;
    db(rows.collect())
}

impl Service {
    /// Replace what is stored for `calendar_id` between `from` and `to`
    /// (days, inclusive): known google ids are updated in place and
    /// unremoved, new ones get an id, stored ones overlapping the window and
    /// absent from `read` are marked removed. `plain` is left as it is.
    ///
    /// Nothing is stored for a calendar that is unknown or not read: a sync
    /// that fetched before the owner chose "Not read" must not bring its
    /// entries back.
    pub fn store_window(&self, calendar_id: &str, from: &str, to: &str, read: &[Read]) -> Res<()> {
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        let role: Option<String> = db(tx
            .query_row(
                "SELECT role FROM calendars WHERE id = ?1",
                [calendar_id],
                |r| r.get(0),
            )
            .optional())?;
        if role.is_none_or(|role| role_of(&role) == Role::NotRead) {
            return Ok(());
        }
        for r in read {
            db(tx.execute(
                "INSERT INTO entries (calendar_id, google_id, title, location, all_day,
                   first_day, last_day, starts_at, ends_at, repeating, origin)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'google')
                 ON CONFLICT(calendar_id, google_id) DO UPDATE SET
                   title = excluded.title, location = excluded.location,
                   all_day = excluded.all_day, first_day = excluded.first_day,
                   last_day = excluded.last_day, starts_at = excluded.starts_at,
                   ends_at = excluded.ends_at, repeating = excluded.repeating,
                   removed = 0",
                params![
                    calendar_id,
                    r.google_id,
                    r.title,
                    r.location,
                    r.all_day,
                    r.first_day,
                    r.last_day,
                    r.starts_at,
                    r.ends_at,
                    r.repeating
                ],
            ))?;
        }
        let seen: HashSet<&str> = read.iter().map(|r| r.google_id.as_str()).collect();
        let stored: Vec<(i64, Option<String>)> = {
            let mut stmt = db(tx.prepare(
                "SELECT id, google_id FROM entries
                 WHERE calendar_id = ?1 AND removed = 0 AND first_day <= ?3 AND last_day >= ?2",
            ))?;
            let rows = db(stmt.query_map(params![calendar_id, from, to], |r| {
                Ok((r.get(0)?, r.get(1)?))
            }))?;
            db(rows.collect())?
        };
        for (id, google_id) in stored {
            if google_id.is_some_and(|g| !seen.contains(g.as_str())) {
                db(tx.execute("UPDATE entries SET removed = 1 WHERE id = ?1", [id]))?;
            }
        }
        crate::mark_read(&tx, calendar_id)?;
        db(tx.commit())
    }

    /// The entries not removed that overlap the days `from` to `to`, by
    /// first day, then start.
    pub fn entries_between(&self, from: &str, to: &str) -> Res<Vec<Entry>> {
        between(&self.conn(), from, to, false)
    }

    pub fn entries_on(&self, day: &str) -> Res<Vec<Entry>> {
        self.entries_between(day, day)
    }

    /// As [`Self::entries_between`], with the removed ones too: how Money's
    /// reconcile (part 2) sees a deletion. This stands in for "what changed
    /// since a given point": the reconcile compares the whole window each
    /// time.
    pub fn entries_with_removed(&self, from: &str, to: &str) -> Res<Vec<Entry>> {
        between(&self.conn(), from, to, true)
    }

    /// Marks every entry that came from Google removed, whichever calendar
    /// it is in; the app's own stay.
    pub fn remove_google_entries(&self) -> Res<()> {
        db(self
            .conn()
            .execute("UPDATE entries SET removed = 1 WHERE origin = 'google'", []))?;
        Ok(())
    }

    /// A disconnect: Google's entries marked removed and the last sync
    /// cleared in one transaction, so a reconcile never reads the entries
    /// removed while a sync still counts (that would read as deletions).
    pub fn forget_google(&self) -> Res<()> {
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        db(tx.execute("UPDATE entries SET removed = 1 WHERE origin = 'google'", []))?;
        db(tx.execute(
            "INSERT INTO settings (key, value) VALUES ('last_sync', '')
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [],
        ))?;
        db(tx.commit())
    }

    /// A new all-day entry the app made: no calendar, no Google id.
    pub fn create_app_entry(
        &self,
        title: &str,
        first_day: &str,
        last_day: &str,
        plain: bool,
    ) -> Res<Entry> {
        let conn = self.conn();
        db(conn.execute(
            "INSERT INTO entries (calendar_id, google_id, title, all_day, first_day,
               last_day, repeating, origin, plain)
             VALUES ('', NULL, ?1, 1, ?2, ?3, 0, 'app', ?4)",
            params![title, first_day, last_day, plain],
        ))?;
        db(conn.query_row(
            &format!("SELECT {COLUMNS} FROM entries WHERE id = ?1"),
            [conn.last_insert_rowid()],
            entry,
        ))
    }

    /// A new title and new days for an entry the app made; also clears
    /// `removed`.
    pub fn update_app_entry(
        &self,
        id: &str,
        title: &str,
        first_day: &str,
        last_day: &str,
    ) -> Res<()> {
        let conn = self.conn();
        let id = app_entry(&conn, id)?;
        db(conn.execute(
            "UPDATE entries SET title = ?2, first_day = ?3, last_day = ?4, removed = 0
             WHERE id = ?1",
            params![id, title, first_day, last_day],
        ))?;
        Ok(())
    }

    /// Any entry, Google's too; `store_window` never changes it.
    pub fn set_plain(&self, id: &str, plain: bool) -> Res<()> {
        let conn = self.conn();
        let changed = match id.parse::<i64>() {
            Ok(id) => db(conn.execute(
                "UPDATE entries SET plain = ?2 WHERE id = ?1",
                params![id, plain],
            ))?,
            Err(_) => 0,
        };
        if changed == 0 {
            return Err(UNKNOWN.to_owned());
        }
        Ok(())
    }

    /// Marks an entry the app made removed.
    pub fn remove_app_entry(&self, id: &str) -> Res<()> {
        let conn = self.conn();
        let id = app_entry(&conn, id)?;
        db(conn.execute("UPDATE entries SET removed = 1 WHERE id = ?1", [id]))?;
        Ok(())
    }

    /// Every stored entry, removed ones too, by first day, then start, then
    /// id.
    pub fn all_entries(&self) -> Res<Vec<Entry>> {
        let conn = self.conn();
        let mut stmt = db(conn.prepare(&format!(
            "SELECT {COLUMNS} FROM entries ORDER BY first_day, starts_at, id"
        )))?;
        let rows = db(stmt.query_map([], entry))?;
        db(rows.collect())
    }
}
