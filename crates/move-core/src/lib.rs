//! Move: the owner's gym, food and body log.
//!
//! Its own SQLite file (`move.sqlite3`) next to the ledger, with pictures as
//! files in `move-photos/` beside it. Every method answers the short error
//! text the UI shows.

pub mod coach;
pub mod food;
pub mod forecast;
pub mod hook;
pub mod newsletter;
pub mod nutrition;
pub mod products;
pub mod scan;
pub mod session;
pub mod state;
pub mod tables;
pub mod watch;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use base64::Engine;
use jiff::civil::Date;
use jiff::{ToSpan, Unit};
use move_types::{
    Body, DayGives, Dish, Exercise, ExerciseDay, ExerciseDraft, FOOD_KINDS, Food, FoodDay,
    FoodHistoryDay, FoodTotal, FoodTrend, KINDS, KindPortion, KnownExercise, Load, Measurement,
    MeasurementsDraft, Nutrition, OtherSource, Photo, Picture, Product, QuickSession, Scan,
    SessionAnswers, Set, Settings, Today, Watch, WatchDay, WatchSession, Week, Workout,
};
use rusqlite::{Connection, OptionalExtension, params};
use this_is_giedrius_types::ui::UiLayout;

/// A picture may be this large once decoded.
pub const MAX_PICTURE: usize = 6 << 20;
const MAX_TEXT: usize = 200;
const MAX_SETS: usize = 30;
/// The longest set of an exercise that goes by time, in seconds.
pub(crate) const MAX_SECS: u32 = 12 * 3600;
/// Exercises in one ticked session, at most.
const MAX_SESSION: usize = 40;

pub(crate) type Res<T> = Result<T, String>;

pub(crate) fn db<T>(result: rusqlite::Result<T>) -> Res<T> {
    result.map_err(|e| format!("The Move data could not be read or written ({e})."))
}

/// `date` as a calendar date, or the message for a bad one.
pub fn day(date: &str) -> Res<Date> {
    date.parse::<Date>()
        .map_err(|_| "Enter the date as YYYY-MM-DD.".to_owned())
}

fn text(value: &str, what: &str) -> Res<String> {
    let value = value.trim();
    if value.chars().count() > MAX_TEXT {
        return Err(format!("{what} is too long (200 characters at most)."));
    }
    Ok(value.to_owned())
}

fn named(value: &str, what: &str) -> Res<String> {
    let value = text(value, what)?;
    if value.is_empty() {
        return Err(format!("Enter {}.", what.to_lowercase()));
    }
    Ok(value)
}

fn amount(value: Option<f64>, what: &str, max: f64) -> Res<Option<f64>> {
    match value {
        Some(v) if !v.is_finite() || v < 0.0 || v > max => {
            Err(format!("{what} must be between 0 and {max}."))
        }
        other => Ok(other),
    }
}

fn hundredth(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn row_id(id: &str) -> Res<i64> {
    id.parse()
        .map_err(|_| "That entry no longer exists.".to_owned())
}

/// The Monday of `date`'s week.
fn monday(date: Date) -> Date {
    let back = i64::from(date.weekday().to_monday_zero_offset());
    date.saturating_sub(back.days())
}

fn days_between(from: Date, to: Date) -> i64 {
    from.until((Unit::Day, to))
        .map(|s| i64::from(s.get_days()))
        .unwrap_or(0)
}

/// Days in a row without a gym, and the event that says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GymRest {
    pub event: String,
    pub from: Date,
    /// The last day, included.
    pub to: Date,
}

#[derive(Debug)]
pub struct Service {
    conn: Mutex<Connection>,
    /// Days without a gym, from Money's events; see [`Service::set_gym_rest`].
    gym_rest: Mutex<Vec<GymRest>>,
    /// What the owner can and cannot do for now; see [`Service::set_can_do`].
    can_do: Mutex<String>,
    photos: PathBuf,
}

/// A food whose product has not been looked for yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unmatched {
    pub name: String,
    pub kinds: Vec<String>,
    /// What to search a shop for to find it; empty for what no shop sells.
    pub shop: String,
    /// The shop it was bought at; empty when the entry names none.
    pub store: String,
}

impl Service {
    /// Open (and create) the Move data at `path`; pictures go beside it.
    pub fn open(path: &Path) -> Res<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("No Move data folder: {e}"))?;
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
        if version < 2 {
            // The kinds of food in an entry (a JSON array of keys; NULL
            // until sorted). The calorie and macro columns of version 1
            // stay, unused.
            db(conn.execute_batch(
                "BEGIN; ALTER TABLE foods ADD COLUMN kinds TEXT; PRAGMA user_version = 2; COMMIT;",
            ))?;
        }
        if version < 3 {
            Self::keep_every_source(&conn)?;
        }
        if version < 4 {
            // When an entry was written down (UTC), for the day's pace;
            // NULL for what was logged before.
            db(conn.execute_batch(
                "BEGIN; ALTER TABLE foods ADD COLUMN logged_at TEXT; PRAGMA user_version = 4; COMMIT;",
            ))?;
        }
        if version < 5 {
            // `parted`: the model has looked at the entry for several
            // things in one line (0 for all that was logged before, so
            // those are looked at too). `typed`: the whole line a part
            // was split from, so a split never loses what was written.
            db(conn.execute_batch(
                "BEGIN; ALTER TABLE foods ADD COLUMN parted INTEGER NOT NULL DEFAULT 0;
                 ALTER TABLE foods ADD COLUMN typed TEXT; PRAGMA user_version = 5; COMMIT;",
            ))?;
        }
        if version < 6 {
            Self::foods_with_amounts(&conn)?;
        }
        if version < 7 {
            // `english`: the food's name (and its dish's) is English. 0
            // for all that was logged before, in whatever language it was
            // typed, so those are renamed once
            // ([`Self::english_waiting_foods`]).
            db(conn.execute_batch(
                "BEGIN; ALTER TABLE foods ADD COLUMN english INTEGER NOT NULL DEFAULT 0;
                 PRAGMA user_version = 7; COMMIT;",
            ))?;
        }
        if version < 8 {
            // `store`: the shop a food was bought at, when the entry says
            // ("from Lidl"); its product is then looked for among what
            // that shop sells. `p_pack_g`: what a product's whole pack
            // weighs, for a ready meal eaten whole.
            db(conn.execute_batch(
                "BEGIN; ALTER TABLE foods ADD COLUMN store TEXT NOT NULL DEFAULT '';
                 ALTER TABLE products ADD COLUMN p_pack_g REAL;
                 PRAGMA user_version = 8; COMMIT;",
            ))?;
        }
        if version < 9 {
            // `weighed`: the model has been asked what an entry without a
            // weight usually weighs (0 for all that was logged before, so
            // those are asked about once: [`Self::weigh_waiting_foods`]).
            // A teaspoon was read as a tablespoon until now: an entry
            // whose line says teaspoon, and no tablespoon, is put right,
            // and its weight, a tablespoon's, is worked out afresh.
            //
            // Two more that were saved wrong. The size of a jar or a
            // bottle taken for what was eaten of it (300 ml of mustard) is
            // no amount. And a food cut from a line was looked up on the
            // web with the whole line beside it, so one of them could get
            // the figures of the whole plate ("Vegetables" those of the
            // chicken, the potatoes and the vegetables): those are looked
            // up again, each on its own. Only the web's figures: what the
            // owner picked is never one of them.
            db(conn.execute_batch(
                "BEGIN; ALTER TABLE foods ADD COLUMN weighed INTEGER NOT NULL DEFAULT 0;
                 UPDATE foods SET unit = 'teaspoon', grams = NULL
                  WHERE unit = 'spoon' AND typed IS NOT NULL
                    AND (typed LIKE '%teaspoon%' OR typed LIKE '%theelepel%'
                         OR ' ' || typed || ' ' LIKE '% tsp %' OR ' ' || typed || ' ' LIKE '% tl %')
                    AND typed NOT LIKE '%tablespoon%' AND typed NOT LIKE '%eetlepel%'
                    AND ' ' || typed || ' ' NOT LIKE '% tbsp %'
                    AND ' ' || typed || ' ' NOT LIKE '% el %';
                 UPDATE foods SET amount = NULL, unit = '', grams = NULL
                  WHERE unit IN ('g', 'ml')
                    AND ((kinds = '[\"sauces\"]' AND amount > 250)
                      OR (kinds = '[\"oils\"]' AND amount > 100));
                 UPDATE foods SET grams = CASE WHEN amount IS NULL THEN NULL ELSE grams END,
                        product_source = NULL, product_code = NULL, product_checked = 1
                  WHERE product_source = 'web' AND product_code IN
                    (SELECT product_code FROM foods
                      WHERE product_source = 'web' AND line IS NOT NULL);
                 PRAGMA user_version = 9; COMMIT;",
            ))?;
        }
        let photos = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("move-photos");
        Ok(Self {
            conn: Mutex::new(conn),
            gym_rest: Mutex::default(),
            can_do: Mutex::default(),
            photos,
        })
    }

    /// Version 6. A food entry is one food with its amount (`amount` of
    /// `unit`, weighing `grams`, a column that was there unused), the
    /// foods of one plate share a `dish`, and those cut from one typed
    /// line share its `line`. Every entry is looked at again (`parted =
    /// 0`), so what was logged before is cut the same way at the next
    /// sort; what was typed stays in `typed`. The watch: a day's
    /// distance, energy, heart rate variability and sleep stages, a
    /// session's distance and heart rate, and the sessions that came as a
    /// bare number ("Exercise (type 79)") get their names. And `products`:
    /// what was looked up in a food database, with what 100 g of it gives,
    /// which a food entry points at. `shop` is what to search a shop for to
    /// find the food (NULL: never asked, the name will do; empty: nothing a
    /// shop sells), and `product_checked` that its product was looked for
    /// or is the owner's own choice, so it is not looked for again.
    /// `p_search` is what a product is found by (its names, lower case),
    /// and `measures` what a piece, a slice or a spoon of a NEVO food
    /// weighs ([`tables`]).
    fn foods_with_amounts(conn: &Connection) -> Res<()> {
        db(conn.execute_batch(
            "BEGIN;
             ALTER TABLE foods ADD COLUMN amount REAL;
             ALTER TABLE foods ADD COLUMN unit TEXT NOT NULL DEFAULT '';
             ALTER TABLE foods ADD COLUMN dish TEXT NOT NULL DEFAULT '';
             ALTER TABLE foods ADD COLUMN line INTEGER;
             ALTER TABLE foods ADD COLUMN product_source TEXT;
             ALTER TABLE foods ADD COLUMN product_code TEXT;
             ALTER TABLE foods ADD COLUMN shop TEXT;
             ALTER TABLE foods ADD COLUMN product_checked INTEGER NOT NULL DEFAULT 0;
             CREATE TABLE products (
               p_source TEXT NOT NULL, p_code TEXT NOT NULL, p_name TEXT NOT NULL,
               p_brand TEXT NOT NULL DEFAULT '', p_kcal REAL, p_protein REAL, p_carbs REAL,
               p_fat REAL, p_fibre REAL, p_serving_g REAL, p_seen TEXT NOT NULL,
               p_search TEXT NOT NULL DEFAULT '',
               PRIMARY KEY (p_source, p_code));
             CREATE TABLE measures (
               m_code TEXT NOT NULL, m_measure TEXT NOT NULL, m_grams REAL NOT NULL,
               PRIMARY KEY (m_code, m_measure));
             UPDATE foods SET parted = 0;
             ALTER TABLE watch_days ADD COLUMN distance_m REAL;
             ALTER TABLE watch_days ADD COLUMN total_kcal REAL;
             ALTER TABLE watch_days ADD COLUMN hrv_ms REAL;
             ALTER TABLE watch_days ADD COLUMN deep_minutes INTEGER;
             ALTER TABLE watch_days ADD COLUMN rem_minutes INTEGER;
             ALTER TABLE watch_days ADD COLUMN light_minutes INTEGER;
             ALTER TABLE watch_days ADD COLUMN awake_minutes INTEGER;
             ALTER TABLE watch_sessions ADD COLUMN distance_m REAL;
             ALTER TABLE watch_sessions ADD COLUMN avg_hr INTEGER;
             ALTER TABLE watch_sessions ADD COLUMN max_hr INTEGER;",
        ))?;
        for (number, _) in hook::EXERCISE_TYPES {
            db(conn.execute(
                "UPDATE watch_sessions SET kind = ?1 WHERE kind = ?2",
                params![
                    hook::session_name(&number.to_string()),
                    format!("Exercise (type {number})")
                ],
            ))?;
        }
        db(conn.execute_batch("PRAGMA user_version = 6; COMMIT;"))
    }

    /// Version 3. A day's measurement of a kind is kept once per source
    /// (by hand, a scan, the watch) where the last one written used to
    /// replace the others, and what the watch recorded is kept record by
    /// record (`watch`). The day totals and watch weights already here
    /// become one record each, and every scan fills its day again, since
    /// a later watch import may have taken its place.
    fn keep_every_source(conn: &Connection) -> Res<()> {
        db(conn.execute_batch(
            "BEGIN;
             CREATE TABLE measurements_by_source (
                 id INTEGER PRIMARY KEY,
                 date TEXT NOT NULL,
                 kind TEXT NOT NULL COLLATE NOCASE,
                 value REAL NOT NULL,
                 unit TEXT NOT NULL,
                 source TEXT NOT NULL DEFAULT 'manual',
                 UNIQUE (date, kind, source)
             );
             INSERT INTO measurements_by_source SELECT id, date, kind, value, unit, source FROM measurements;
             DROP TABLE measurements;
             ALTER TABLE measurements_by_source RENAME TO measurements;
             CREATE TABLE watch_records (
                 kind TEXT NOT NULL,
                 start_ms INTEGER NOT NULL,
                 origin TEXT NOT NULL,
                 date TEXT NOT NULL,
                 value REAL NOT NULL,
                 hc_id TEXT,
                 PRIMARY KEY (kind, start_ms, origin)
             );
             CREATE INDEX watch_records_by_date ON watch_records(date, kind);
             CREATE INDEX watch_records_by_id ON watch_records(hc_id);
             INSERT INTO watch_records (kind, start_ms, origin, date, value)
               SELECT 'steps', CAST(strftime('%s', date) AS INTEGER) * 1000, 'earlier import', date, steps
                 FROM watch_days WHERE steps IS NOT NULL
               UNION ALL SELECT 'active_kcal', CAST(strftime('%s', date) AS INTEGER) * 1000, 'earlier import', date, active_kcal
                 FROM watch_days WHERE active_kcal IS NOT NULL
               UNION ALL SELECT 'sleep', CAST(strftime('%s', date) AS INTEGER) * 1000, 'earlier import', date, sleep_minutes
                 FROM watch_days WHERE sleep_minutes IS NOT NULL
               UNION ALL SELECT 'resting_hr', CAST(strftime('%s', date) AS INTEGER) * 1000, 'earlier import', date, resting_hr
                 FROM watch_days WHERE resting_hr IS NOT NULL
               UNION ALL SELECT 'weight', CAST(strftime('%s', date) AS INTEGER) * 1000, 'earlier import', date, value
                 FROM measurements WHERE source = 'watch' AND kind = 'Weight';",
        ))?;
        let dates: Vec<String> = {
            let mut statement = db(conn.prepare("SELECT DISTINCT date FROM scans"))?;
            db(db(statement.query_map([], |r| r.get(0)))?.collect())?
        };
        for date in dates {
            Self::scan_measurements(conn, &date)?;
        }
        db(conn.execute_batch("PRAGMA user_version = 3; COMMIT;"))
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---- settings -------------------------------------------------------

    fn kv(conn: &Connection, key: &str) -> Res<Option<String>> {
        db(conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional())
    }

    fn set_kv(conn: &Connection, key: &str, value: &str) -> Res<()> {
        db(conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        ))
        .map(|_| ())
    }

    fn settings_in(conn: &Connection) -> Res<Settings> {
        Ok(Self::kv(conn, "settings")?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default())
    }

    pub fn settings(&self) -> Res<Settings> {
        Self::settings_in(&self.conn())
    }

    pub fn save_settings(&self, mut settings: Settings) -> Res<Settings> {
        settings.timezone = settings.timezone.trim().to_owned();
        jiff::tz::TimeZone::get(&settings.timezone)
            .map_err(|_| "That time zone is not known (for example Europe/Amsterdam).")?;
        if !(1..=14).contains(&settings.sessions_per_week) {
            return Err("Plan 1 to 14 sessions a week.".into());
        }
        settings.gym_days.retain(|d| (1..=7).contains(d));
        settings.gym_days.sort_unstable();
        settings.gym_days.dedup();
        settings.drinks_limit = amount(settings.drinks_limit, "The drinks limit", 200.0)?;
        if !(1..=60).contains(&settings.reminder_after_days) {
            return Err("Remind after 1 to 60 days.".into());
        }
        if settings.reminder_hour > 23 {
            return Err("The reminder hour is 0 to 23.".into());
        }
        if !(1..=7).contains(&settings.newsletter_day) {
            return Err("The week's overview goes out on a day from Monday to Sunday.".into());
        }
        if settings.newsletter_hour > 23 {
            return Err("The hour of the week's overview is 0 to 23.".into());
        }
        if !(1..=7).contains(&settings.measure_day) {
            return Err("The measuring day is a day from Monday to Sunday.".into());
        }
        if settings.measure_hour > 23 {
            return Err("The measuring hour is 0 to 23.".into());
        }
        if !(1..=52).contains(&settings.scan_every_weeks) {
            return Err("A body scan is due every 1 to 52 weeks.".into());
        }
        settings.scan_model = named(&settings.scan_model, "The scan model")?;
        settings.text_model = named(&settings.text_model, "The text model")?;
        if settings
            .birth_year
            .is_some_and(|y| !(1900..=2100).contains(&y))
        {
            return Err("Enter the year you were born in, like 1990.".into());
        }
        if settings
            .height_cm
            .is_some_and(|h| !h.is_finite() || !(100.0..=250.0).contains(&h))
        {
            return Err("Your height must be between 100 and 250 cm.".into());
        }
        let stored = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
        Self::set_kv(&self.conn(), "settings", &stored)?;
        Ok(settings)
    }

    // ---- layout ---------------------------------------------------------

    /// How the owner arranged Move's tabs and panels.
    pub fn layout(&self) -> Res<UiLayout> {
        let stored = Self::kv(&self.conn(), "layout")?;
        Ok(UiLayout::from_stored(stored.as_deref()))
    }

    pub fn save_layout(&self, layout: UiLayout) -> Res<UiLayout> {
        Self::set_kv(&self.conn(), "layout", &layout.to_stored()?)?;
        Ok(layout)
    }

    // ---- gym ------------------------------------------------------------

    fn checked_exercise(mut exercise: Exercise) -> Res<Exercise> {
        exercise.name = named(&exercise.name, "The exercise")?;
        exercise.note = text(&exercise.note, "The note")?;
        if exercise.sets.is_empty() || exercise.sets.len() > MAX_SETS {
            return Err("Add 1 to 30 sets.".into());
        }
        for set in &mut exercise.sets {
            if exercise.load == Load::Time {
                set.reps = 0;
                if set.secs == 0 || set.secs > MAX_SECS {
                    return Err("Each set needs a time, 12 hours at most.".into());
                }
            } else {
                set.secs = 0;
            }
            if exercise.load != Load::Time && (set.reps == 0 || set.reps > 1000) {
                return Err("Each set needs 1 to 1000 repetitions.".into());
            }
            if exercise.load == Load::Body {
                set.kg = 0.0;
            }
            if !set.kg.is_finite() || set.kg < 0.0 || set.kg > 1000.0 {
                return Err("The weight must be between 0 and 1000 kg.".into());
            }
        }
        Ok(exercise)
    }

    fn exercises_of(conn: &Connection, workout: i64) -> Res<Vec<Exercise>> {
        let mut statement = db(conn.prepare(
            "SELECT id, name, load, sets, note FROM exercises
             WHERE workout_id = ?1 ORDER BY position, id",
        ))?;
        let rows = db(statement.query_map([workout], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        }))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, name, load, sets, note) = db(row)?;
            out.push(Exercise {
                id: id.to_string(),
                name,
                load: Load::from_id(&load).unwrap_or_default(),
                sets: serde_json::from_str(&sets).unwrap_or_default(),
                note,
            });
        }
        Ok(out)
    }

    fn workouts_where(
        conn: &Connection,
        clause: &str,
        args: &[&dyn rusqlite::ToSql],
    ) -> Res<Vec<Workout>> {
        let mut statement = db(conn.prepare(&format!(
            "SELECT id, date, title, note FROM workouts {clause}"
        )))?;
        let rows = db(statement.query_map(args, |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        }))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, date, title, note) = db(row)?;
            out.push(Workout {
                id: id.to_string(),
                date,
                title,
                note,
                exercises: Self::exercises_of(conn, id)?,
            });
        }
        Ok(out)
    }

    /// The latest workouts, newest first.
    pub fn workouts(&self, limit: u32) -> Res<Vec<Workout>> {
        Self::workouts_where(
            &self.conn(),
            "ORDER BY date DESC LIMIT ?1",
            &[&limit.clamp(1, 500)],
        )
    }

    /// Add an exercise to the day's workout, or save a changed one.
    pub fn save_exercise(&self, draft: ExerciseDraft) -> Res<Workout> {
        let date = day(&draft.date)?.to_string();
        let exercise = Self::checked_exercise(draft.exercise)?;
        let kind = text(&draft.kind, "The kind of session")?;
        let sets = serde_json::to_string(&exercise.sets).map_err(|e| e.to_string())?;
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        let workout = if exercise.id.is_empty() {
            db(tx.execute(
                "INSERT INTO workouts (date) VALUES (?1) ON CONFLICT (date) DO NOTHING",
                [&date],
            ))?;
            let workout: i64 = db(tx.query_row(
                "SELECT id FROM workouts WHERE date = ?1",
                [&date],
                |r| r.get(0),
            ))?;
            db(tx.execute(
                "INSERT INTO exercises (workout_id, position, name, load, sets, note)
                 VALUES (?1, (SELECT COALESCE(MAX(position), 0) + 1 FROM exercises WHERE workout_id = ?1), ?2, ?3, ?4, ?5)",
                params![workout, exercise.name, exercise.load.id(), sets, exercise.note],
            ))?;
            workout
        } else {
            let id = row_id(&exercise.id)?;
            let workout: Option<i64> = db(tx
                .query_row(
                    "SELECT workout_id FROM exercises WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .optional())?;
            let workout = workout.ok_or("That exercise no longer exists.")?;
            db(tx.execute(
                "UPDATE exercises SET name = ?2, load = ?3, sets = ?4, note = ?5 WHERE id = ?1",
                params![id, exercise.name, exercise.load.id(), sets, exercise.note],
            ))?;
            workout
        };
        if !kind.is_empty() {
            db(tx.execute(
                "UPDATE workouts SET title = ?2 WHERE id = ?1 AND title = ''",
                params![workout, kind],
            ))?;
        }
        let saved = Self::workouts_where(&tx, "WHERE id = ?1", &[&workout])?;
        db(tx.commit())?;
        saved
            .into_iter()
            .next()
            .ok_or_else(|| "The workout was not saved.".into())
    }

    /// Remove an exercise; a workout left without any goes too.
    pub fn delete_exercise(&self, id: &str) -> Res<()> {
        let id = row_id(id)?;
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        let workout: Option<i64> = db(tx
            .query_row(
                "SELECT workout_id FROM exercises WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional())?;
        db(tx.execute("DELETE FROM exercises WHERE id = ?1", [id]))?;
        if let Some(workout) = workout {
            db(tx.execute(
                "DELETE FROM workouts WHERE id = ?1 AND title = '' AND note = ''
                 AND NOT EXISTS (SELECT 1 FROM exercises WHERE workout_id = ?1)",
                [workout],
            ))?;
        }
        db(tx.commit())
    }

    /// Name the day's workout or note how it went. A day without exercises
    /// still counts as a gym visit once it has a title or a note.
    pub fn save_workout(&self, date: &str, title: &str, note: &str) -> Res<Workout> {
        let date = day(date)?.to_string();
        let (title, note) = (text(title, "The title")?, text(note, "The note")?);
        let conn = self.conn();
        db(conn.execute(
            "INSERT INTO workouts (date, title, note) VALUES (?1, ?2, ?3)
             ON CONFLICT (date) DO UPDATE SET title = excluded.title, note = excluded.note",
            [&date, &title, &note],
        ))?;
        Self::workouts_where(&conn, "WHERE date = ?1", &[&date])?
            .into_iter()
            .next()
            .ok_or_else(|| "The workout was not saved.".into())
    }

    /// Log a session from the owner's answers: `ask(model, prompt)` has
    /// the model read what was done into exercises, which are added to the
    /// day's workout; the kind names it, and how it went (with anything
    /// that has no sets) joins its note. Nothing is saved unless all of it
    /// can be.
    pub fn log_session(
        &self,
        answers: &SessionAnswers,
        ask: impl FnOnce(&str, &str) -> Res<String>,
    ) -> Res<Workout> {
        let date = day(&answers.date)?.to_string();
        let kind = text(&answers.kind, "The kind of session")?;
        let went = text(&answers.went, "How it went")?;
        let did = answers.did.trim();
        if did.chars().count() > session::MAX_DID {
            return Err("What you did is too long (2000 characters at most).".into());
        }
        let reading = if did.is_empty() {
            if kind.is_empty() && went.is_empty() {
                return Err("Say what you did.".into());
            }
            session::Reading::default()
        } else {
            let known = self.known_exercises()?;
            let answer = ask(&self.settings()?.text_model, &session::prompt(did, &known))?;
            session::parse(&answer, &known)?
        };
        self.add_session(&date, &kind, &went, &reading.other, reading.exercises)
    }

    /// Log a session whose exercises and sets are already known (ticked
    /// from last time): the same as [`Self::log_session`], with nothing to
    /// read.
    pub fn save_session(&self, session: QuickSession) -> Res<Workout> {
        let date = day(&session.date)?.to_string();
        let kind = text(&session.kind, "The kind of session")?;
        let went = text(&session.went, "How it went")?;
        if session.exercises.is_empty() && kind.is_empty() && went.is_empty() {
            return Err("Tick what you did.".into());
        }
        if session.exercises.len() > MAX_SESSION {
            return Err("That is too many exercises for one session.".into());
        }
        let exercises = session
            .exercises
            .into_iter()
            .map(|e| Exercise {
                id: String::new(),
                ..e
            })
            .collect();
        self.add_session(&date, &kind, &went, "", exercises)
    }

    /// Add `exercises` to the day's workout; `kind` names it, and how it
    /// went (with `other`, what has no sets) joins its note. Nothing is
    /// saved unless every exercise can be.
    fn add_session(
        &self,
        date: &str,
        kind: &str,
        went: &str,
        other: &str,
        exercises: Vec<Exercise>,
    ) -> Res<Workout> {
        let exercises = exercises
            .into_iter()
            .map(Self::checked_exercise)
            .collect::<Res<Vec<_>>>()?;
        for exercise in exercises {
            self.save_exercise(ExerciseDraft {
                date: date.to_owned(),
                exercise,
                kind: String::new(),
            })?;
        }
        let before = Self::workouts_where(&self.conn(), "WHERE date = ?1", &[&date])?
            .into_iter()
            .next()
            .unwrap_or_default();
        let note: String = [before.note.as_str(), went, other]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("; ")
            .chars()
            .take(MAX_TEXT)
            .collect();
        let title = if kind.is_empty() { &before.title } else { kind };
        self.save_workout(date, title, &note)
    }

    pub fn delete_workout(&self, id: &str) -> Res<()> {
        db(self
            .conn()
            .execute("DELETE FROM workouts WHERE id = ?1", [row_id(id)?]))
        .map(|_| ())
    }

    /// Every exercise done before, most often first, with the last sets.
    pub fn known_exercises(&self) -> Res<Vec<KnownExercise>> {
        let conn = self.conn();
        let mut statement = db(conn.prepare(
            "SELECT e.name, e.load, e.sets, w.date FROM exercises e
             JOIN workouts w ON w.id = e.workout_id ORDER BY w.date DESC, e.id DESC",
        ))?;
        let rows = db(statement.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        }))?;
        let mut known: Vec<KnownExercise> = Vec::new();
        for row in rows {
            let (name, load, sets, date) = db(row)?;
            match known
                .iter_mut()
                .find(|k| k.name.eq_ignore_ascii_case(&name))
            {
                Some(k) => k.times += 1,
                None => known.push(KnownExercise {
                    name,
                    load: Load::from_id(&load).unwrap_or_default(),
                    last_date: date,
                    last_sets: serde_json::from_str(&sets).unwrap_or_default(),
                    times: 1,
                }),
            }
        }
        known.sort_by(|a, b| b.times.cmp(&a.times).then(b.last_date.cmp(&a.last_date)));
        Ok(known)
    }

    /// Each day `name` was done, oldest first.
    pub fn exercise_history(&self, name: &str) -> Res<Vec<ExerciseDay>> {
        let conn = self.conn();
        let mut statement = db(conn.prepare(
            "SELECT w.date, e.load, e.sets FROM exercises e
             JOIN workouts w ON w.id = e.workout_id
             WHERE e.name = ?1 COLLATE NOCASE ORDER BY w.date, e.id",
        ))?;
        let rows = db(statement.query_map([name.trim()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }))?;
        let mut out = Vec::new();
        for row in rows {
            let (date, load, sets) = db(row)?;
            let load = Load::from_id(&load).unwrap_or_default();
            let sets: Vec<Set> = serde_json::from_str(&sets).unwrap_or_default();
            let kgs = sets.iter().map(|s| s.kg);
            // With help, the best set is the one with the least of it.
            let best_kg = match load {
                Load::Assist => kgs.fold(f64::INFINITY, f64::min),
                _ => kgs.fold(0.0, f64::max),
            };
            out.push(ExerciseDay {
                date,
                load,
                reps: sets.iter().map(|s| s.reps).sum(),
                best_secs: sets.iter().map(|s| s.secs).max().unwrap_or_default(),
                best_kg: if best_kg.is_finite() { best_kg } else { 0.0 },
                sets,
            });
        }
        Ok(out)
    }

    /// The days trained on, oldest first: a logged workout, or a session
    /// the watch recorded of twenty minutes or more that is not a walk. A
    /// session that was done but never written down still counts, so one
    /// missed log does not lower the targets or bring the reminder.
    fn gym_dates(conn: &Connection) -> Res<Vec<Date>> {
        let mut statement = db(conn.prepare(
            "SELECT date FROM workouts
             UNION
             SELECT date FROM watch_sessions
              WHERE minutes >= 20 AND kind NOT LIKE '%walk%' AND kind NOT LIKE '%hik%'
             ORDER BY date",
        ))?;
        let rows = db(statement.query_map([], |r| r.get::<_, String>(0)))?;
        let mut out = Vec::new();
        for row in rows {
            if let Ok(date) = db(row)?.parse() {
                out.push(date);
            }
        }
        Ok(out)
    }

    // ---- food -----------------------------------------------------------

    const FOOD_COLUMNS: &'static str = "id, date, meal, name, drinks, kinds, amount, unit, grams, dish,
         p_source, p_code, p_name, p_brand, p_kcal, p_protein, p_carbs, p_fat, p_fibre, p_serving_g, p_pack_g";

    /// The foods with the product each points at. The products' columns
    /// all begin with `p_`, so a clause can name a food's own plainly.
    const FOOD_FROM: &'static str = "foods LEFT JOIN products
         ON p_source = product_source AND p_code = product_code";

    const PRODUCT_COLUMNS: &'static str = "p_source, p_code, p_name, p_brand, p_kcal, p_protein, p_carbs, p_fat, p_fibre, p_serving_g, p_pack_g";

    /// The column after [`Self::FOOD_COLUMNS`] in a query that adds one.
    const FOOD_NEXT: usize = 21;

    /// The product in a row whose product columns begin at `at`.
    fn product_row(r: &rusqlite::Row<'_>, at: usize) -> rusqlite::Result<Option<Product>> {
        let Some(source) = r.get::<_, Option<String>>(at)? else {
            return Ok(None);
        };
        Ok(Some(Product {
            source,
            code: r.get(at + 1)?,
            name: r.get(at + 2)?,
            brand: r.get(at + 3)?,
            kcal: r.get(at + 4)?,
            protein: r.get(at + 5)?,
            carbs: r.get(at + 6)?,
            fat: r.get(at + 7)?,
            fibre: r.get(at + 8)?,
            serving_g: r.get(at + 9)?,
            pack_g: r.get(at + 10)?,
            shops: String::new(),
        }))
    }

    fn food_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Food> {
        Ok(Self::counted(Food {
            id: r.get::<_, i64>(0)?.to_string(),
            date: r.get(1)?,
            meal: r.get(2)?,
            name: r.get(3)?,
            drinks: r.get(4)?,
            kinds: r
                .get::<_, Option<String>>(5)?
                .and_then(|k| serde_json::from_str(&k).ok()),
            amount: r.get(6)?,
            unit: r.get(7)?,
            grams: r.get(8)?,
            dish: r.get(9)?,
            portions: 0.0,
            product: Self::product_row(r, 10)?,
            kcal: None,
            kcal_about: None,
            gives: None,
        }))
    }

    /// `food` with the portions it counts as and its kilocalories: by its
    /// product, or once sorted, about what its kinds give.
    fn day_gives(eaten: &nutrition::Eaten) -> DayGives {
        let tenth = |v: f64| (v * 10.0).round() / 10.0;
        DayGives {
            kcal: eaten.kcal().round(),
            protein: tenth(eaten.protein),
            carbs: tenth(eaten.carbs),
            fat: tenth(eaten.fat),
            fibre: tenth(eaten.fibre),
        }
    }

    fn counted(mut food: Food) -> Food {
        food.gives = food
            .kinds
            .is_some()
            .then(|| Self::day_gives(&nutrition::of(&food)));
        // Without an amount the weight is a usual portion's: an estimate.
        food.kcal = nutrition::kcal_by_pack(&food).filter(|_| food.amount.is_some());
        food.kcal_about = match (food.kcal, &food.kinds) {
            (None, Some(_)) => Some(nutrition::of(&food).kcal().round()),
            _ => None,
        };
        food.portions = hundredth(
            nutrition::portions(&food)
                .iter()
                .fold(0.0, |sum, (_, n)| sum + n),
        );
        food
    }

    fn foods_where(
        conn: &Connection,
        clause: &str,
        args: &[&dyn rusqlite::ToSql],
    ) -> Res<Vec<Food>> {
        let mut statement = db(conn.prepare(&format!(
            "SELECT {} FROM {} {clause}",
            Self::FOOD_COLUMNS,
            Self::FOOD_FROM
        )))?;
        let rows = db(statement.query_map(args, Self::food_row))?;
        db(rows.collect())
    }

    fn drinks(entries: &[Food]) -> f64 {
        // From 0.0: an empty sum of floats is -0.0, which would show as "-0".
        entries
            .iter()
            .filter_map(|f| f.drinks)
            .fold(0.0, |a, b| a + b)
    }

    /// The kinds among `entries`, in [`FOOD_KINDS`] order.
    fn kinds_of<'a>(entries: impl Iterator<Item = &'a Food> + Clone) -> Vec<String> {
        FOOD_KINDS
            .iter()
            .filter(|(key, _, _)| {
                entries
                    .clone()
                    .any(|f| f.kinds.iter().flatten().any(|k| k == key))
            })
            .map(|(key, _, _)| (*key).to_owned())
            .collect()
    }

    /// Only known kinds, each once, in [`FOOD_KINDS`] order.
    pub fn checked_kinds(kinds: &[String]) -> Vec<String> {
        FOOD_KINDS
            .iter()
            .filter(|(key, _, _)| kinds.iter().any(|k| k == key))
            .map(|(key, _, _)| (*key).to_owned())
            .collect()
    }

    /// The foods of the plate the entry `id` is part of: the same dish,
    /// cut from the same line on the same day.
    fn dish_of(conn: &Connection, id: i64) -> Res<Vec<Food>> {
        Self::foods_where(
            conn,
            "WHERE dish <> '' AND (dish, date, COALESCE(line, -1)) =
                   (SELECT dish, date, COALESCE(line, -1) FROM foods WHERE id = ?1)
             ORDER BY id",
            &[&id],
        )
    }

    /// The sources of the foods' figures, each named as it asks: the
    /// Dutch tables when they are loaded, and Open Food Facts once a pack
    /// of its is kept.
    fn credits(conn: &Connection) -> Res<Vec<String>> {
        let mut credits: Vec<String> = Self::kv(conn, "food_credits")?
            .and_then(|c| serde_json::from_str(&c).ok())
            .unwrap_or_default();
        let packs: bool = db(conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM products WHERE p_source = 'off')",
            [],
            |r| r.get(0),
        ))?;
        if packs {
            credits.push(
                "Open Food Facts (openfoodfacts.org), under the Open Database License".to_owned(),
            );
        }
        Ok(credits)
    }

    /// Every dish as it was last eaten, newest first.
    fn dishes(conn: &Connection) -> Res<Vec<Dish>> {
        let newest: Vec<i64> = {
            let mut statement = db(conn.prepare(
                "SELECT MAX(id) FROM foods WHERE dish <> '' AND kinds IS NOT NULL
                 GROUP BY dish COLLATE NOCASE ORDER BY MAX(id) DESC LIMIT 30",
            ))?;
            db(db(statement.query_map([], |r| r.get(0)))?.collect())?
        };
        let mut dishes = Vec::new();
        for id in newest {
            let items = Self::dish_of(conn, id)?;
            if let Some(first) = items.first() {
                dishes.push(Dish {
                    name: first.dish.clone(),
                    items,
                });
            }
        }
        Ok(dishes)
    }

    pub fn food_day(&self, date: &str) -> Res<FoodDay> {
        let today = day(date)?;
        // What a day is scored against: the targets as they stand on it.
        let needs = self.nutrition(date)?;
        let aims = needs
            .energy
            .as_ref()
            .and_then(|energy| nutrition::DayAims::of(energy, &needs.nutrients));
        let conn = self.conn();
        // In the order typed: the foods of a line stay where the line was.
        let entries = Self::foods_where(
            &conn,
            "WHERE date = ?1 ORDER BY COALESCE(line, id), id",
            &[&today.to_string()],
        )?;
        // The newest entry of each name, to log it again.
        let known = Self::foods_where(
            &conn,
            "WHERE id IN (SELECT MAX(id) FROM foods GROUP BY name COLLATE NOCASE)
             ORDER BY id DESC LIMIT 200",
            &[],
        )?;
        let first = today.saturating_sub(13.days());
        let earlier = first.saturating_sub(14.days());
        let recent = Self::foods_where(
            &conn,
            "WHERE date BETWEEN ?1 AND ?2 ORDER BY date, id",
            &[&earlier.to_string(), &today.to_string()],
        )?;
        let days = |from: Date| -> Vec<FoodHistoryDay> {
            (0..14)
                .map(|i| {
                    let date = from.saturating_add(i64::from(i).days()).to_string();
                    let of_day = recent.iter().filter(|f| f.date == date);
                    let kinds = Self::kinds_of(of_day.clone());
                    FoodHistoryDay {
                        logged: of_day.clone().next().is_some(),
                        portions: kinds
                            .iter()
                            .map(|k| hundredth(nutrition::portions_of(of_day.clone(), k)))
                            .collect(),
                        score: nutrition::day_score(of_day.clone(), aims).map(|s| s.score),
                        gives: of_day.clone().any(|f| f.kinds.is_some()).then(|| {
                            Self::day_gives(&nutrition::eaten(of_day.filter(|f| f.kinds.is_some())))
                        }),
                        kinds,
                        date,
                    }
                })
                .collect()
        };
        let (history, before) = (days(first), days(earlier));
        let on = |days: &[FoodHistoryDay], key: &str| {
            days.iter()
                .filter(|d| d.kinds.iter().any(|k| k == key))
                .count() as u32
        };
        let trends = FOOD_KINDS
            .iter()
            .map(|(key, _, _)| FoodTrend {
                kind: (*key).to_owned(),
                days: on(&history, key),
                before: on(&before, key),
            })
            .filter(|t| t.days + t.before > 0)
            .collect();
        // Each food of the fourteen days, under its newest spelling.
        let mut foods: Vec<FoodTotal> = Vec::new();
        let since = first.to_string();
        for food in recent
            .iter()
            .filter(|f| f.date >= since && f.kinds.is_some())
        {
            let at = foods
                .iter()
                .position(|t| t.name.to_lowercase() == food.name.to_lowercase());
            let total = match at {
                Some(at) => &mut foods[at],
                None => {
                    foods.push(FoodTotal::default());
                    foods.last_mut().expect("just pushed")
                }
            };
            total.name.clone_from(&food.name);
            total.kinds = food.kinds.clone().unwrap_or_default();
            total.times += 1;
            total.portions = hundredth(total.portions + food.portions);
            if let Some(grams) = food.grams {
                total.grams = Some(total.grams.unwrap_or(0.0) + grams);
            }
        }
        foods.sort_by(|a, b| {
            b.times
                .cmp(&a.times)
                .then(b.portions.total_cmp(&a.portions))
        });
        foods.truncate(15);
        let unsorted = db(conn.query_row(
            "SELECT COUNT(*) FROM foods WHERE kinds IS NULL OR parted = 0",
            [],
            |r| r.get(0),
        ))?;
        Ok(FoodDay {
            date: today.to_string(),
            drinks: Self::drinks(&entries),
            score: nutrition::day_score(&entries, aims),
            mix: FOOD_KINDS
                .iter()
                .map(|(key, _, _)| KindPortion {
                    kind: (*key).to_owned(),
                    portions: hundredth(nutrition::portions_of(&entries, key)),
                })
                .filter(|k| k.portions > 0.0)
                .collect(),
            shares: nutrition::shares(&nutrition::eaten(&entries)),
            entries,
            known,
            dishes: Self::dishes(&conn)?,
            credits: Self::credits(&conn)?,
            logged_before: before.iter().filter(|d| d.logged).count() as u32,
            history,
            trends,
            unsorted,
            foods,
        })
    }

    /// Add what was eaten, or save a changed entry.
    ///
    /// With `kinds` given they are the owner's own. Without, an entry keeps
    /// the kinds it had while its name stays; otherwise it takes those of
    /// the last sorted entry of the same name, or waits to be cut and
    /// sorted. A new entry with no amount takes the amount of last time,
    /// and with no product the product of last time. A product is kept
    /// with its figures as they were when it was picked.
    pub fn save_food(&self, mut food: Food) -> Res<Food> {
        food.product = food.product.take().map(products::checked).transpose()?;
        food.date = day(&food.date)?.to_string();
        food.name = named(&food.name, "The food")?;
        food.meal = text(&food.meal, "The meal")?;
        food.dish = text(&food.dish, "The dish")?;
        food.drinks = amount(food.drinks, "The drinks", 100.0)?;
        food.amount = amount(food.amount, "The amount", 10_000.0)?.filter(|a| *a > 0.0);
        if food.amount.is_none() {
            food.unit.clear();
        } else if food.unit.is_empty() {
            food.unit = "piece".into();
        } else if !move_types::FOOD_UNITS
            .iter()
            .any(|(key, _, _)| *key == food.unit)
        {
            return Err("Choose a unit for the amount.".into());
        }
        let conn = self.conn();
        food.product = food
            .product
            .take()
            .map(|p| Self::as_kept(&conn, p))
            .transpose()?;
        let id = (!food.id.is_empty())
            .then(|| row_id(&food.id))
            .transpose()?;
        // The same food as it was last sorted: this entry before the
        // change, else the newest of that name.
        let like = Self::foods_where(
            &conn,
            "WHERE name = ?1 COLLATE NOCASE AND kinds IS NOT NULL
             ORDER BY id = ?2 DESC, id DESC LIMIT 1",
            &[&food.name, &id.unwrap_or(-1)],
        )?
        .pop();
        // A new entry typed as a food was typed before ("kaas") is that
        // food under its English name ("Cheese"), with nothing to ask.
        let like = match like {
            None if food.id.is_empty() && food.kinds.is_none() => {
                // A line that names a shop is only the food it was when it
                // was that shop's: one sorted before shops were kept, or
                // matched to another shop's pack, is looked up afresh.
                let store = products::shop_said(&food.name).map_or("", |shop| shop.name);
                let typed = Self::foods_where(
                    &conn,
                    "WHERE typed = ?1 COLLATE NOCASE AND line IS NULL AND english = 1
                       AND kinds IS NOT NULL AND (?2 = '' OR store = ?2 COLLATE NOCASE)
                     ORDER BY id DESC LIMIT 1",
                    &[&food.name, &store],
                )?
                .pop();
                if let Some(typed) = &typed {
                    food.name.clone_from(&typed.name);
                }
                typed
            }
            like => like,
        };
        if let Some(like) = &like
            && food.id.is_empty()
        {
            if food.drinks.is_none() {
                food.drinks = like.drinks;
            }
            if food.amount.is_none() {
                food.amount = like.amount;
                food.unit.clone_from(&like.unit);
            }
            if food.product.is_none() {
                food.product.clone_from(&like.product);
            }
        }
        // What the amount weighs: itself in grams or millilitres; by the
        // product, what the Dutch portion sizes or the pack's serving say;
        // otherwise what a piece of this food weighed before.
        food.grams = match (food.amount, food.unit.as_str()) {
            // No amount, now as last time: the usual portion it weighed then.
            (None, _) => like
                .as_ref()
                .filter(|l| l.amount.is_none())
                .and_then(|l| l.grams),
            (Some(amount), "g" | "ml") => Some(amount),
            (Some(amount), unit) => {
                let before = like
                    .as_ref()
                    .filter(|l| l.unit == unit)
                    .and_then(|l| Some(l.grams? / l.amount.filter(|a| *a > 0.0)?));
                let by_product = match &food.product {
                    Some(product) => Self::each(&conn, product, unit, before)?,
                    None => None,
                };
                by_product.or(before).map(|each| (each * amount).round())
            }
        };
        if let Some(product) = &food.product {
            Self::keep_product(&conn, product)?;
        }
        let (source, code) = match &food.product {
            Some(p) => (Some(p.source.clone()), Some(p.code.clone())),
            None => (None, None),
        };
        food.kinds = match food.kinds.take() {
            Some(kinds) => Some(Self::checked_kinds(&kinds)),
            None => like.and_then(|l| l.kinds),
        };
        let kinds = food
            .kinds
            .as_ref()
            .map(|k| serde_json::to_string(k).map_err(|e| e.to_string()))
            .transpose()?;
        match id {
            None => {
                db(conn.execute(
                    "INSERT INTO foods (date, meal, name, drinks, kinds, logged_at, parted,
                                        amount, unit, grams, dish, product_source, product_code,
                                        product_checked, english)
                     VALUES (?1, ?2, ?3, ?4, ?5, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'),
                             ?5 IS NOT NULL, ?6, ?7, ?8, ?9, ?10, ?11,
                             CASE WHEN ?10 IS NOT NULL THEN 1
                                  ELSE COALESCE((SELECT MAX(product_checked) FROM foods
                                                  WHERE name = ?3 COLLATE NOCASE), 0) END,
                             EXISTS (SELECT 1 FROM foods
                               WHERE name = ?3 COLLATE NOCASE AND english = 1))",
                    params![
                        food.date,
                        food.meal,
                        food.name,
                        food.drinks,
                        kinds,
                        food.amount,
                        food.unit,
                        food.grams,
                        food.dish,
                        source,
                        code
                    ],
                ))?;
                food.id = conn.last_insert_rowid().to_string();
            }
            Some(id) => {
                let changed = db(conn.execute(
                    "UPDATE foods SET date = ?1, meal = ?2, name = ?3, drinks = ?4, kinds = ?5,
                       parted = ?5 IS NOT NULL, amount = ?7, unit = ?8, grams = ?9, dish = ?10,
                       product_checked = CASE WHEN ?11 IS NOT NULL THEN 1
                                              WHEN product_source IS NOT NULL THEN 2
                                              ELSE product_checked END,
                       product_source = ?11, product_code = ?12
                     WHERE id = ?6",
                    params![
                        food.date,
                        food.meal,
                        food.name,
                        food.drinks,
                        kinds,
                        id,
                        food.amount,
                        food.unit,
                        food.grams,
                        food.dish,
                        source,
                        code
                    ],
                ))?;
                if changed == 0 {
                    return Err("That entry no longer exists.".into());
                }
            }
        }
        Ok(Self::counted(food))
    }

    /// The names of entries the model has not looked at yet (not sorted,
    /// or sorted before lines were cut into foods), newest first, each once.
    pub fn unsorted_foods(&self, limit: u32) -> Res<Vec<String>> {
        let conn = self.conn();
        let mut statement = db(conn.prepare(
            "SELECT name FROM foods WHERE kinds IS NULL OR parted = 0
             GROUP BY name COLLATE NOCASE ORDER BY MAX(id) DESC LIMIT ?1",
        ))?;
        let rows = db(statement.query_map([limit], |r| r.get(0)))?;
        db(rows.collect())
    }

    /// [`Self::unsorted_foods`] as the model is to read each: its name, and
    /// the amount the owner gave it in a field of its own ("Bread, 2
    /// slices") where nothing says yet what that weighs.
    fn waiting_lines(&self, limit: u32) -> Res<Vec<(String, String)>> {
        let names = self.unsorted_foods(limit)?;
        let conn = self.conn();
        names
            .into_iter()
            .map(|name| {
                let written: Option<(f64, String)> = db(conn
                    .query_row(
                        "SELECT amount, unit FROM foods
                          WHERE name = ?1 COLLATE NOCASE AND (kinds IS NULL OR parted = 0)
                            AND amount IS NOT NULL AND grams IS NULL
                          ORDER BY id DESC LIMIT 1",
                        [&name],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional())?;
                let line = match written
                    .and_then(|(amount, unit)| move_types::amount_text(Some(amount), &unit))
                {
                    Some(amount) => format!("{name}, {}", amount.replace('×', " piece")),
                    None => name.clone(),
                };
                Ok((name, line))
            })
            .collect()
    }

    /// Cut and sort every waiting entry called `name`. One food: the
    /// entry takes its plain name, its amount and its kinds, keeping an
    /// amount, kinds or drinks it already has (the owner's own, or from
    /// before). Several: the entry is replaced by an entry per food, of
    /// the same day and meal. Either way what was typed is remembered.
    pub fn sort_food(&self, name: &str, sorted: &food::Sorted) -> Res<()> {
        let json = |kinds: &[String]| {
            serde_json::to_string(&Self::checked_kinds(kinds)).map_err(|e| e.to_string())
        };
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        if let [one] = sorted.items.as_slice() {
            db(tx.execute(
                "UPDATE foods SET
                   typed = CASE WHEN ?2 <> '' AND ?2 <> name THEN COALESCE(typed, name) ELSE typed END,
                   name = CASE WHEN ?2 <> '' THEN ?2 ELSE name END,
                   amount = COALESCE(amount, ?3),
                   unit = CASE WHEN amount IS NULL THEN ?4 ELSE unit END,
                   grams = CASE WHEN amount IS NULL THEN ?5
                                WHEN grams IS NULL AND unit = ?4 AND ?3 > 0
                                  THEN ROUND(?5 / ?3 * amount)
                                ELSE grams END,
                   kinds = COALESCE(kinds, ?6), drinks = COALESCE(drinks, ?7), parted = 1,
                   shop = ?8, store = ?9, english = (?2 <> '')
                 WHERE name = ?1 COLLATE NOCASE AND (kinds IS NULL OR parted = 0)",
                params![
                    name,
                    one.name,
                    one.amount,
                    one.unit,
                    one.grams,
                    json(&one.kinds)?,
                    one.drinks,
                    one.shop.clone().unwrap_or_default(),
                    one.store.clone().unwrap_or_default()
                ],
            ))?;
            return db(tx.commit());
        }
        let waiting: Vec<(i64, Option<f64>)> = {
            let mut statement = db(tx.prepare(
                "SELECT id, drinks FROM foods
                 WHERE name = ?1 COLLATE NOCASE AND (kinds IS NULL OR parted = 0)",
            ))?;
            db(db(statement.query_map([name], |r| Ok((r.get(0)?, r.get(1)?))))?.collect())?
        };
        // Drinks the owner counted themself go to the food with the
        // alcohol in it, in place of the model's guess.
        let with_alcohol = sorted
            .items
            .iter()
            .position(|p| p.kinds.iter().any(|k| k == "alcohol"));
        for (id, own_drinks) in waiting {
            for (i, item) in sorted.items.iter().enumerate() {
                let drinks = match (own_drinks, with_alcohol) {
                    (Some(own), Some(at)) if at == i => Some(own),
                    (Some(own), None) if i == 0 => Some(own),
                    (Some(_), Some(_)) => None,
                    _ => item.drinks,
                };
                db(tx.execute(
                    "INSERT INTO foods (date, meal, name, drinks, kinds, logged_at, parted, typed,
                                        amount, unit, grams, dish, line, shop, english, store)
                     SELECT date, meal, ?2, ?3, ?4, logged_at, 1, COALESCE(typed, name),
                            ?5, ?6, ?7, ?8, COALESCE(line, id), ?9, 1, ?10
                       FROM foods WHERE id = ?1",
                    params![
                        id,
                        item.name,
                        drinks,
                        json(&item.kinds)?,
                        item.amount,
                        item.unit,
                        item.grams,
                        item.dish,
                        item.shop.clone().unwrap_or_default(),
                        item.store.clone().unwrap_or_default()
                    ],
                ))?;
            }
            db(tx.execute("DELETE FROM foods WHERE id = ?1", [id]))?;
        }
        db(tx.commit())
    }

    /// Sort the entries that wait (the newest [`food::BATCH`] names) with
    /// one call of the model: `ask(model, prompt)` answers its text. How
    /// many names were sorted.
    pub fn sort_waiting_foods(&self, ask: impl FnOnce(&str, &str) -> Res<String>) -> Res<u32> {
        let (names, lines): (Vec<String>, Vec<String>) =
            self.waiting_lines(food::BATCH as u32)?.into_iter().unzip();
        if names.is_empty() {
            return Ok(0);
        }
        let answer = ask(&self.settings()?.text_model, &food::prompt(&lines))?;
        let mut done = 0;
        for (name, sorted) in names.iter().zip(food::parse(&answer, names.len())?) {
            if let Some(sorted) = sorted {
                self.sort_food(name, &sorted)?;
                done += 1;
            }
        }
        Ok(done)
    }

    /// Give the foods logged before names were English (the newest
    /// [`food::BATCH`] names, with the dishes they are part of) their
    /// English names with one call of the model: `ask(model, prompt)`
    /// answers its text. What was typed stays in `typed`. A name the model
    /// gives nothing for stays as it is and is not asked again, so every
    /// answered call gets through its names. How many names were looked
    /// at; 0 when none wait.
    pub fn english_waiting_foods(&self, ask: impl FnOnce(&str, &str) -> Res<String>) -> Res<u32> {
        const WAITING: &str = "english = 0 AND kinds IS NOT NULL AND parted = 1";
        let (names, dishes) = {
            let conn = self.conn();
            let list = |sql: &str| -> Res<Vec<String>> {
                let mut statement = db(conn.prepare(sql))?;
                db(db(statement.query_map([food::BATCH as u32], |r| r.get(0)))?.collect())
            };
            let names = list(&format!(
                "SELECT name FROM foods WHERE {WAITING}
                 GROUP BY name COLLATE NOCASE ORDER BY MAX(id) DESC LIMIT ?1"
            ))?;
            // The dishes of exactly those foods, so none is left behind.
            let dishes = list(&format!(
                "SELECT dish FROM foods WHERE dish <> '' AND name COLLATE NOCASE IN
                   (SELECT name FROM foods WHERE {WAITING}
                    GROUP BY name COLLATE NOCASE ORDER BY MAX(id) DESC LIMIT ?1)
                 GROUP BY dish COLLATE NOCASE"
            ))?;
            (names, dishes)
        };
        if names.is_empty() {
            return Ok(0);
        }
        let all: Vec<String> = names.iter().chain(&dishes).cloned().collect();
        let answer = ask(&self.settings()?.text_model, &food::english_prompt(&all))?;
        let english = food::parse_english(&answer, all.len())?;
        let (of_names, of_dishes) = english.split_at(names.len());
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        for (dish, english) in dishes.iter().zip(of_dishes) {
            if let Some(english) = english {
                db(tx.execute(
                    "UPDATE foods SET dish = ?2 WHERE dish = ?1 COLLATE NOCASE",
                    params![dish, english],
                ))?;
            }
        }
        let mut done = 0;
        for (name, english) in names.iter().zip(of_names) {
            db(tx.execute(
                &format!(
                    "UPDATE foods SET
                       typed = CASE WHEN ?2 <> name THEN COALESCE(typed, name) ELSE typed END,
                       name = ?2, english = 1
                     WHERE name = ?1 COLLATE NOCASE AND {WAITING}"
                ),
                params![name, english.as_ref().unwrap_or(name)],
            ))?;
            done += 1;
        }
        db(tx.commit())?;
        Ok(done)
    }

    /// Ask once what the sorted foods without a weight (the newest
    /// [`food::BATCH`]) usually weigh, with one call of the model:
    /// `ask(model, prompt)` answers its text. Only a weight that is
    /// missing is filled in: names, amounts, kinds and products stay as
    /// they are. How many entries were asked about; 0 when none wait.
    pub fn weigh_waiting_foods(&self, ask: impl FnOnce(&str, &str) -> Res<String>) -> Res<u32> {
        struct Waits {
            id: i64,
            amount: Option<f64>,
            unit: String,
            line: food::Unweighed,
        }
        let waiting: Vec<Waits> = {
            let conn = self.conn();
            let mut statement = db(conn.prepare(
                "SELECT id, amount, unit, name, dish, COALESCE(typed, '') FROM foods
                  WHERE kinds IS NOT NULL AND parted = 1 AND grams IS NULL AND weighed = 0
                  ORDER BY id DESC LIMIT ?1",
            ))?;
            let rows = db(statement.query_map([food::BATCH as i64], |r| {
                let (amount, unit): (Option<f64>, String) = (r.get(1)?, r.get(2)?);
                Ok(Waits {
                    id: r.get(0)?,
                    line: food::Unweighed {
                        name: r.get(3)?,
                        amount: move_types::amount_text(amount, &unit).unwrap_or_default(),
                        dish: r.get(4)?,
                        typed: r.get(5)?,
                    },
                    amount,
                    unit,
                })
            }))?;
            db(rows.collect())?
        };
        if waiting.is_empty() {
            return Ok(0);
        }
        let (waiting, lines): (Vec<_>, Vec<food::Unweighed>) = waiting
            .into_iter()
            .map(|w| ((w.id, w.amount, w.unit), w.line))
            .unzip();
        let answer = ask(&self.settings()?.text_model, &food::weigh_prompt(&lines))?;
        let weights = food::parse_weights(&answer, lines.len())?;
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        for ((id, amount, unit), guess) in waiting.iter().zip(weights) {
            let product = Self::foods_where(&tx, "WHERE id = ?1", &[id])?
                .pop()
                .and_then(|f| f.product);
            // A counted food of a known product weighs what its table or
            // pack says of that measure; the model's weight otherwise.
            let grams = match (product, amount) {
                (Some(p), Some(amount)) => {
                    Self::each(&tx, &p, unit, guess.map(|g| g / amount))?.map(|each| each * amount)
                }
                (Some(p), None) if p.source == "web" => p.serving_g,
                _ => None,
            }
            .or(guess)
            .map(f64::round);
            db(tx.execute(
                "UPDATE foods SET weighed = 1, grams = COALESCE(grams, ?2) WHERE id = ?1",
                params![id, grams],
            ))?;
        }
        db(tx.commit())?;
        Ok(lines.len() as u32)
    }

    /// Log the dish called `name` again on `date`, every food of it as it
    /// was last eaten; under `meal`, or the meal it was when that is
    /// empty. How many foods were logged.
    pub fn log_dish(&self, name: &str, date: &str, meal: &str) -> Res<u32> {
        let date = day(date)?.to_string();
        let meal = text(meal, "The meal")?;
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        let newest: Option<i64> = db(tx.query_row(
            "SELECT MAX(id) FROM foods WHERE dish = ?1 COLLATE NOCASE AND kinds IS NOT NULL",
            [name.trim()],
            |r| r.get(0),
        ))?;
        let items = match newest {
            Some(id) => Self::dish_of(&tx, id)?,
            None => Vec::new(),
        };
        if items.is_empty() {
            return Err("That dish is not in the log any more.".into());
        }
        let mut line = None;
        for item in &items {
            db(tx.execute(
                "INSERT INTO foods (date, meal, name, drinks, kinds, logged_at, parted,
                                    amount, unit, grams, dish, line, product_source, product_code,
                                    shop, product_checked, english, store)
                 SELECT ?2, CASE WHEN ?3 = '' THEN meal ELSE ?3 END, name, drinks, kinds,
                        strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), 1, amount, unit, grams, dish, ?4,
                        product_source, product_code, shop, product_checked, english, store
                   FROM foods WHERE id = ?1",
                params![row_id(&item.id)?, date, meal, line],
            ))?;
            // The plate's own line: its first food.
            if line.is_none() {
                line = Some(tx.last_insert_rowid());
                db(tx.execute("UPDATE foods SET line = id WHERE id = ?1", [line]))?;
            }
        }
        db(tx.commit())?;
        Ok(items.len() as u32)
    }

    /// The products kept here that `query` finds: the foods of the Dutch
    /// table and the packs picked before, [`products::KNOWN`] at most.
    /// The products that have the most of the query's words, the best
    /// fit first ([`products::fit`]: a word of the name, of the other
    /// names, the start of a word), a plural found as its singular. Among
    /// equals: the name that is the query, a pack picked before, the
    /// table's average of a food, then the plainer (shorter) name.
    pub fn known_products(&self, query: &str) -> Res<Vec<Product>> {
        let searched: Vec<Vec<String>> = products::words(query)
            .into_iter()
            .filter(|w| w.chars().count() >= 2)
            .take(6)
            .map(|w| products::forms(&w))
            .collect();
        if searched.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn();
        // Anything that has the letters of a word; how well it answers is
        // weighed below, word by word.
        let all: Vec<&String> = searched.iter().flatten().collect();
        let clause: Vec<String> = (1..=all.len())
            .map(|i| format!("instr(p_search, ?{i}) > 0"))
            .collect();
        let mut statement = db(conn.prepare(&format!(
            "SELECT {}, p_search FROM products WHERE p_source <> 'web' AND ({})",
            Self::PRODUCT_COLUMNS,
            clause.join(" OR ")
        )))?;
        let rows = db(statement.query_map(rusqlite::params_from_iter(&all), |r| {
            Ok((Self::product_row(r, 0)?, r.get::<_, String>(11)?))
        }))?;
        let mut found: Vec<(Product, usize, u32)> = db(rows.collect::<Result<Vec<_>, _>>())?
            .into_iter()
            .filter_map(|(product, other)| {
                let product = product?;
                let (hit, score) = products::fit(&searched, &product.name, &other);
                (hit > 0).then_some((product, hit, score))
            })
            .collect();
        // Products that have every word, when there are any.
        let most = found.iter().map(|f| f.1).max().unwrap_or(0);
        found.retain(|f| f.1 == most);
        let plain: Vec<&str> = searched.iter().map(|forms| forms[0].as_str()).collect();
        let plain = plain.join(" ");
        found.sort_by_cached_key(|(p, _, score)| {
            let name = products::words(&p.name);
            (
                std::cmp::Reverse(*score),
                p.name.to_lowercase() != plain,
                // A pack the owner picked before, then the table's average
                // of a food ("Ei kippen- gekookt gem") before its sorts.
                p.source == "nevo",
                !name.iter().any(|w| w == "gem"),
                !name.first().is_some_and(|w| searched[0].contains(w)),
                name.len(),
                p.name.chars().count(),
                p.name.clone(),
            )
        });
        Ok(found
            .into_iter()
            .map(|(product, ..)| product)
            .take(products::KNOWN)
            .collect())
    }

    /// Read the Dutch food tables from `dir` when they are there and have
    /// changed since they were last read: `NEVO*.csv` (the table itself,
    /// not its `_Details` and the like), every `portie-maten-*.csv`, and
    /// `portie-version.txt`. Foods that were looked for before the table
    /// was there are looked for again. What is loaded now: (foods,
    /// measures); `None` when nothing changed or no table is there.
    pub fn load_food_tables(&self, dir: &Path) -> Res<Option<(usize, usize)>> {
        let Ok(listing) = std::fs::read_dir(dir) else {
            return Ok(None);
        };
        let mut files: Vec<(String, PathBuf, u64, u64)> = listing
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                // "NEVO2025_v9.0.csv", not "NEVO2025_v9.0_Details.csv".
                let table = name.starts_with("NEVO")
                    && name.ends_with(".csv")
                    && name.matches('_').count() == 1;
                let portie = name.starts_with("portie-")
                    && (name.ends_with(".csv") || name.ends_with(".txt"));
                let meta = entry.metadata().ok()?;
                let changed = meta
                    .modified()
                    .ok()?
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()?
                    .as_secs();
                (table || portie).then(|| (name, entry.path(), meta.len(), changed))
            })
            .collect();
        files.sort();
        let Some(table) = files.iter().rev().find(|f| f.0.starts_with("NEVO")) else {
            return Ok(None);
        };
        let mark: Vec<String> = files
            .iter()
            .map(|(name, _, size, changed)| format!("{name}:{size}:{changed}"))
            .collect();
        // With how they are read, so a newer reading reads them again.
        let mark = format!("{}|{}", tables::READING, mark.join("|"));
        let read = |path: &Path| {
            std::fs::read_to_string(path)
                .map_err(|e| format!("{} could not be read: {e}", path.display()))
        };
        let mut conn = self.conn();
        if Self::kv(&conn, "food_tables")?.as_deref() == Some(mark.as_str()) {
            return Ok(None);
        }
        let (version, foods) = tables::nevo(&read(&table.1)?)?;
        let mut lists = Vec::new();
        let mut portie = String::new();
        for (name, path, _, _) in &files {
            if name.starts_with("portie-maten-") {
                lists.push(read(path)?);
            } else if name == "portie-version.txt" {
                portie = read(path)?;
            }
        }
        let measures = tables::measures(lists.iter().map(String::as_str))?;
        let tx = db(conn.transaction())?;
        db(tx.execute("DELETE FROM products WHERE p_source = 'nevo'", []))?;
        db(tx.execute("DELETE FROM measures", []))?;
        for food in &foods {
            let p = &food.product;
            db(tx.execute(
                &format!(
                    "INSERT OR REPLACE INTO products ({}, p_seen, p_search)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, '', ?12)",
                    Self::PRODUCT_COLUMNS
                ),
                params![
                    p.source,
                    p.code,
                    p.name,
                    p.brand,
                    p.kcal,
                    p.protein,
                    p.carbs,
                    p.fat,
                    p.fibre,
                    p.serving_g,
                    p.pack_g,
                    food.search
                ],
            ))?;
        }
        for m in &measures {
            db(tx.execute(
                "INSERT OR IGNORE INTO measures (m_code, m_measure, m_grams) VALUES (?1, ?2, ?3)",
                params![m.code, m.measure, m.grams],
            ))?;
        }
        db(tx.execute(
            "UPDATE foods SET product_checked = 0 WHERE product_source IS NULL",
            [],
        ))?;
        let mut credits = vec![tables::nevo_credit(&version)];
        if !measures.is_empty() {
            credits.push(tables::portie_credit(&portie));
        }
        Self::set_kv(
            &tx,
            "food_credits",
            &serde_json::to_string(&credits).map_err(|e| e.to_string())?,
        )?;
        Self::set_kv(&tx, "food_tables", &mark)?;
        db(tx.commit())?;
        Ok(Some((foods.len(), measures.len())))
    }

    /// The foods whose product has not been looked for yet: sorted, with
    /// no product, newest first, each name once with its kinds and what
    /// to search a shop for (empty for what no shop sells), and the
    /// shop it was bought at (empty when the entry names none).
    pub fn unmatched_foods(&self, limit: usize) -> Res<Vec<Unmatched>> {
        let conn = self.conn();
        let mut statement = db(conn.prepare(
            "SELECT name, kinds, COALESCE(shop, name), store FROM foods
              WHERE id IN (SELECT MAX(id) FROM foods
                            WHERE kinds IS NOT NULL AND parted = 1 AND product_source IS NULL
                              AND product_checked = 0
                            GROUP BY name COLLATE NOCASE)
              ORDER BY id DESC LIMIT ?1",
        ))?;
        let rows = db(statement.query_map([limit as i64], |r| {
            Ok(Unmatched {
                name: r.get(0)?,
                kinds: serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or_default(),
                shop: r.get(2)?,
                store: r.get(3)?,
            })
        }))?;
        db(rows.collect())
    }

    /// What one `unit` of `product` weighs in grams: for a food of the
    /// Dutch table what Portie-online says of that measure
    /// ([`tables::weight_of`], with `guess` as what one was estimated to
    /// weigh), for a pack a portion or a piece as its serving, and a
    /// whole pack as the pack (or, when the database does not say what
    /// that weighs, its serving). `None` when neither says.
    fn each(
        conn: &Connection,
        product: &Product,
        unit: &str,
        guess: Option<f64>,
    ) -> Res<Option<f64>> {
        if product.source == "nevo" {
            let mut statement =
                db(conn.prepare("SELECT m_measure, m_grams FROM measures WHERE m_code = ?1"))?;
            let rows = db(statement.query_map([&product.code], |r| Ok((r.get(0)?, r.get(1)?))))?;
            let measures: Vec<(String, f64)> = db(rows.collect())?;
            return Ok(tables::weight_of(unit, &measures, guess));
        }
        Ok(match unit {
            // Without the pack's weight on the label, what such a pack
            // was estimated to weigh says more than one serving of it.
            "pack" => product.pack_g.or(guess).or(product.serving_g),
            // A looked up estimate says what one is, unless that is far
            // from what this one was said to be (a nugget, not six).
            "portion" | "piece" if product.source == "web" => {
                match (product.serving_g, guess.filter(|g| *g > 0.0)) {
                    (Some(one), Some(guess)) if (one / guess).max(guess / one) > 3.0 => Some(guess),
                    (one, guess) => one.or(guess),
                }
            }
            "portion" | "piece" => product.serving_g,
            _ => None,
        })
    }

    /// `product` as it is kept: a food of the Dutch table is the table's
    /// own, name and figures, whatever was sent; a pack is as it was sent.
    fn as_kept(conn: &Connection, product: Product) -> Res<Product> {
        if product.source != "nevo" {
            return Ok(product);
        }
        let mut statement = db(conn.prepare(&format!(
            "SELECT {} FROM products WHERE p_source = 'nevo' AND p_code = ?1",
            Self::PRODUCT_COLUMNS
        )))?;
        let kept = db(statement
            .query_row([&product.code], |r| Self::product_row(r, 0))
            .optional())?;
        kept.flatten()
            .ok_or_else(|| "That food is not in the Dutch food table that is loaded.".to_owned())
    }

    /// Keep `product` with its figures as they are now. A food of the
    /// Dutch table is only ever written by [`Self::load_food_tables`].
    fn keep_product(conn: &Connection, p: &Product) -> Res<()> {
        if p.source == "nevo" {
            return Ok(());
        }
        db(conn.execute(
            &format!(
                "INSERT OR REPLACE INTO products ({}, p_seen, p_search)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
                         strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), ?12)",
                Self::PRODUCT_COLUMNS
            ),
            params![
                p.source,
                p.code,
                p.name,
                p.brand,
                p.kcal,
                p.protein,
                p.carbs,
                p.fat,
                p.fibre,
                p.serving_g,
                p.pack_g,
                format!("{} {}", p.name, p.brand).to_lowercase()
            ],
        ))
        .map(|_| ())
    }

    /// The outcome of looking for the product of the foods called `name`:
    /// `product`, or none. Only foods without a product of their own take
    /// it. A count (two pieces, a slice) of a food of the Dutch table
    /// then weighs what Portie-online says, in place of an estimate; of a
    /// pack, its serving where there was no weight. Either way the foods
    /// A whole pack weighs what the product's pack does. Either way the
    /// foods are not looked for again.
    pub fn match_food(&self, name: &str, product: Option<&Product>) -> Res<()> {
        self.give_product(name, product, 0)
    }

    /// The outcome of looking on the web for what the foods called `name`
    /// give, after no database had them: `estimate`, or none. They are
    /// not looked up again. A food with no weight weighs the estimate's
    /// portion.
    pub fn estimate_food(&self, name: &str, estimate: Option<&Product>) -> Res<()> {
        self.give_product(name, estimate, 1)
    }

    /// Give the foods called `name` that are at step `from` of the search
    /// (0: not looked for, 1: in no database) `product`, or nothing, and
    /// move them a step on.
    fn give_product(&self, name: &str, product: Option<&Product>, from: i64) -> Res<()> {
        let conn = self.conn();
        let Some(product) = product else {
            return db(conn.execute(
                "UPDATE foods SET product_checked = ?2 + 1
                  WHERE name = ?1 COLLATE NOCASE AND product_source IS NULL
                    AND product_checked <= ?2",
                params![name, from],
            ))
            .map(|_| ());
        };
        let p = Self::as_kept(&conn, products::checked(product.clone())?)?;
        Self::keep_product(&conn, &p)?;
        // Its id, amount, unit and grams, and whether it was cut from a line.
        type Waiting = (i64, Option<f64>, String, Option<f64>, bool);
        let waiting: Vec<Waiting> = {
            let mut statement = db(conn.prepare(
                "SELECT id, amount, unit, grams, line IS NOT NULL FROM foods
                  WHERE name = ?1 COLLATE NOCASE AND product_source IS NULL
                    AND product_checked = ?2",
            ))?;
            let rows = db(statement.query_map(params![name, from], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            }))?;
            db(rows.collect())?
        };
        for (id, amount, unit, grams, cut) in waiting {
            let weighed = match amount {
                Some(amount) if !matches!(unit.as_str(), "g" | "ml" | "") => {
                    Self::each(&conn, &p, &unit, grams.map(|g| g / amount))?
                        // A pack's own weight is its label's; any other
                        // count of a pack keeps a weight it already has.
                        .filter(|_| {
                            matches!(p.source.as_str(), "nevo" | "web")
                                || grams.is_none()
                                || unit == "pack"
                        })
                        .map(|each| (each * amount).round())
                }
                // Written without an amount: an estimate looked up for
                // this very food says what a portion weighs, unless it was
                // weighed as a part of its plate; a pack and the Dutch
                // table only where nothing was estimated.
                None if p.source == "web" && !(cut && grams.is_some()) => p.serving_g,
                None if grams.is_some() => None,
                None if p.source == "nevo" => Self::each(&conn, &p, "portion", None)?
                    .or(Self::each(&conn, &p, "piece", None)?),
                None => p.serving_g,
                _ => None,
            };
            db(conn.execute(
                "UPDATE foods SET product_source = ?2, product_code = ?3, product_checked = ?5 + 1,
                   grams = COALESCE(?4, grams)
                  WHERE id = ?1",
                params![id, p.source, p.code, weighed, from],
            ))?;
        }
        Ok(())
    }

    /// Look for the product of the foods that have not been looked up
    /// (the newest [`products::MATCH`] names). `find(query)` answers a
    /// search of the food database, `ask(model, prompt)` the model, which
    /// picks among what was found for each food, or nothing. A food
    /// bought at a named shop is searched for among what that shop sells
    /// first ([`products::off_shop_query`]). `visited` are the shops the
    /// owner goes to, the most visited first: among equal packs theirs
    /// are taken. A food no shop sells, or that nothing was found for, is
    /// settled without the model. How many foods got a product.
    pub fn match_waiting_products(
        &self,
        visited: &[&str],
        find: impl Fn(&str) -> Res<Vec<Product>>,
        ask: impl FnOnce(&str, &str) -> Res<String>,
    ) -> Res<u32> {
        let mut asked = Vec::new();
        for food in self.unmatched_foods(products::MATCH)? {
            let Unmatched {
                name,
                kinds,
                shop,
                store,
            } = food;
            let mut found: Vec<Product> = Vec::new();
            let mut add = |more: Vec<Product>| {
                for product in more {
                    if !found
                        .iter()
                        .any(|f| f.source == product.source && f.code == product.code)
                    {
                        found.push(product);
                    }
                }
            };
            if let Some(query) = products::off_query(&shop) {
                // The shop's own first, so they are among those shown.
                if let Some(query) = products::shop_named(&store)
                    .and_then(|store| products::off_shop_query(&shop, store))
                {
                    add(find(&query)?);
                }
                add(self.known_products(&shop)?);
                add(self.known_products(&name)?);
                add(find(&query)?);
            } else if store.is_empty() {
                // No shop sells it as it is, but the Dutch table has many
                // a cooked dish. A restaurant's own is looked up as that.
                add(self.known_products(&name)?);
            }
            // Bought at a shop, it is never another shop's own pack.
            if let Some(shop) = products::shop_named(&store) {
                found.retain(|product| !products::of_another_shop(product, shop));
            }
            found.truncate(products::SHOWN);
            if found.is_empty() {
                self.match_food(&name, None)?;
            } else {
                asked.push(products::Asked {
                    name,
                    kinds,
                    store,
                    found,
                });
            }
        }
        if asked.is_empty() {
            return Ok(0);
        }
        let answer = ask(
            &self.settings()?.text_model,
            &products::pick_prompt(&asked, visited),
        )?;
        let counts: Vec<usize> = asked.iter().map(|food| food.found.len()).collect();
        let mut matched = 0;
        for (food, pick) in asked.iter().zip(products::parse_picks(&answer, &counts)?) {
            self.match_food(&food.name, pick.map(|at| &food.found[at]))?;
            matched += u32::from(pick.is_some());
        }
        Ok(matched)
    }

    /// The foods no database had (the newest `limit` names), each once:
    /// sorted, looked for, without a product, and not yet looked up on
    /// the web.
    pub fn unfound_foods(&self, limit: usize) -> Res<Vec<products::Unfound>> {
        let conn = self.conn();
        let mut statement = db(conn.prepare(
            // The line a food was cut from names the other foods too, and
            // the figures would be of them all: only its own name is told.
            "SELECT name, CASE WHEN line IS NULL THEN COALESCE(typed, '') ELSE '' END,
                    COALESCE(shop, ''), store FROM foods
              WHERE id IN (SELECT MAX(id) FROM foods
                            WHERE kinds IS NOT NULL AND parted = 1 AND product_source IS NULL
                              AND product_checked = 1
                            GROUP BY name COLLATE NOCASE)
              ORDER BY id DESC LIMIT ?1",
        ))?;
        let rows = db(statement.query_map([limit as i64], |r| {
            Ok(products::Unfound {
                name: r.get(0)?,
                typed: r.get(1)?,
                shop: r.get(2)?,
                store: r.get(3)?,
            })
        }))?;
        db(rows.collect())
    }

    /// Look up on the web what the foods no database had give (the newest
    /// [`products::ESTIMATE`] names) with one call of the model:
    /// `ask(model, prompt)` answers its text, from a model that can
    /// search the web or, failing that, one that estimates. Each gets
    /// the figures as a product of source "web", or stays without when
    /// the model gave none; either way it is not asked about again. How
    /// many foods got figures; 0 when none wait.
    pub fn estimate_waiting_foods(&self, ask: impl FnOnce(&str, &str) -> Res<String>) -> Res<u32> {
        let foods = self.unfound_foods(products::ESTIMATE)?;
        if foods.is_empty() {
            return Ok(0);
        }
        let answer = ask(
            &self.settings()?.text_model,
            &products::estimate_prompt(&foods),
        )?;
        let mut done = 0;
        for (food, estimate) in foods
            .iter()
            .zip(products::parse_estimates(&answer, &foods)?)
        {
            self.estimate_food(&food.name, estimate.as_ref())?;
            done += u32::from(estimate.is_some());
        }
        Ok(done)
    }

    pub fn delete_food(&self, id: &str) -> Res<()> {
        db(self
            .conn()
            .execute("DELETE FROM foods WHERE id = ?1", [row_id(id)?]))
        .map(|_| ())
    }

    // ---- what to eat ---------------------------------------------------

    /// What the owner should eat for their goal, and how the food of the
    /// 14 days up to `date` compares. See [`nutrition`] for the method.
    pub fn nutrition(&self, date: &str) -> Res<Nutrition> {
        let today = day(date)?;
        let conn = self.conn();
        let settings = Self::settings_in(&conn)?;
        let until = today.to_string();
        let month = today.saturating_sub(27.days());
        let weights: Vec<Measurement> = Self::measurements_in(&conn)?
            .into_iter()
            .filter(|m| m.kind.eq_ignore_ascii_case("weight") && m.date <= until)
            .collect();
        // The fat-free mass of the newest scan of the last year that has
        // it, or its weight less its fat.
        let year_ago = today.saturating_sub(365.days()).to_string();
        let mut statement = db(conn.prepare(
            "SELECT figures FROM scans WHERE date BETWEEN ?1 AND ?2 ORDER BY date DESC, id DESC",
        ))?;
        let scans: Vec<String> =
            db(db(statement.query_map([&year_ago, &until], |r| r.get(0)))?.collect())?;
        let fat_free_kg = scans.iter().find_map(|figures| {
            let figures: BTreeMap<String, f64> = serde_json::from_str(figures).ok()?;
            let of = |key: &str| figures.get(key).copied().filter(|v| *v > 0.0);
            of("fat_free")
                .or_else(|| Some(of("weight")? * (1.0 - of("fat_percent")? / 100.0)))
                .filter(|kg| (20.0..=150.0).contains(kg))
        });
        let gym = Self::gym_dates(&conn)?;
        let logged_gym = gym.iter().any(|d| *d <= today);
        let recent_gym = gym.iter().filter(|d| (month..=today).contains(d)).count();
        let window = today.saturating_sub(i64::from(nutrition::WINDOW_DAYS - 1).days());
        let mut statement = db(
            conn.prepare("SELECT steps, active_kcal FROM watch_days WHERE date BETWEEN ?1 AND ?2")
        )?;
        let watched: Vec<(Option<f64>, Option<f64>)> = db(db(statement
            .query_map([&window.to_string(), &until], |r| {
                Ok((r.get(0)?, r.get(1)?))
            }))?
        .collect())?;
        // An average of the watch needs five days to mean anything.
        let mean = |values: Vec<f64>| {
            (values.len() >= 5).then(|| {
                (
                    values.iter().sum::<f64>() / values.len() as f64,
                    values.len() as u32,
                )
            })
        };
        let profile = nutrition::Profile {
            goal: settings.goal,
            // The middle of the week's weighings, not the last one: a
            // single heavy or light morning does not move the targets.
            weight: weights.first().map(|latest| {
                let week = day(&latest.date)
                    .map(|d| d.saturating_sub(6.days()).to_string())
                    .unwrap_or_default();
                let mut values: Vec<f64> = weights
                    .iter()
                    .filter(|m| m.date >= week)
                    .map(|m| m.value)
                    .collect();
                (nutrition::median(&mut values), latest.date.clone())
            }),
            fat_free_kg,
            sex: settings.sex,
            age: settings
                .birth_year
                .and_then(|born| u32::try_from(i64::from(today.year()) - i64::from(born)).ok()),
            height_cm: settings.height_cm,
            sessions: if logged_gym {
                recent_gym as f64 / 4.0
            } else {
                f64::from(settings.sessions_per_week)
            },
            sessions_logged: logged_gym,
            active_kcal: mean(watched.iter().filter_map(|(_, kcal)| *kcal).collect()),
            steps: mean(watched.iter().filter_map(|(steps, _)| *steps).collect()).map(|m| m.0),
        };
        let sorted = Self::foods_where(
            &conn,
            "WHERE date BETWEEN ?1 AND ?2 AND kinds IS NOT NULL ORDER BY date",
            &[&window.to_string(), &until],
        )?;
        let mut days: Vec<&str> = sorted.iter().map(|f| f.date.as_str()).collect();
        days.dedup();
        let logged_days = days.len() as u32;
        let enough = logged_days >= nutrition::NEEDED_DAYS;
        let (energy, missing) = match nutrition::energy(&profile) {
            Ok(energy) => (Some(energy), Vec::new()),
            Err(missing) => (None, missing),
        };
        let mut nutrients = energy
            .as_ref()
            .map(|e| nutrition::nutrients(&profile, e))
            .unwrap_or_default();
        // The advice waits for enough days; the nutrients show as an
        // estimate from the first one.
        let unjudged = nutrients.clone();
        if logged_days > 0 {
            nutrition::compare(&mut nutrients, &nutrition::eaten(&sorted));
        }
        let kinds = if enough {
            nutrition::kinds(
                settings.goal,
                logged_days,
                |kind| {
                    days.iter()
                        .filter(|day| {
                            let of_day = sorted.iter().filter(|f| f.date == **day);
                            nutrition::portions_of(of_day, kind) >= nutrition::COUNTS
                        })
                        .count() as u32
                },
                nutrition::drinks(&sorted),
                settings.drinks_limit,
            )
        } else {
            Vec::new()
        };
        let weighings: Vec<(f64, f64)> = weights
            .iter()
            .filter_map(|m| {
                let on = day(&m.date).ok().filter(|d| *d >= month)?;
                Some((days_between(month, on) as f64, m.value))
            })
            .collect();
        let weight = nutrition::weight(settings.goal, &weighings);
        let balance = energy
            .as_ref()
            .zip(weight.as_ref())
            .map(|(e, w)| nutrition::balance(e, w));
        let (score, score_parts) = nutrition::score(&kinds, &nutrients, weight.as_ref())
            .map_or((None, Vec::new()), |(score, parts)| (Some(score), parts));
        Ok(Nutrition {
            date: until,
            goal: settings.goal,
            missing,
            advice: nutrition::advice(
                settings.goal,
                weight.as_ref(),
                balance.as_ref(),
                if enough { &nutrients } else { &unjudged },
                &kinds,
            ),
            balance,
            forecast: if settings.forecast {
                Self::kv(&conn, "weight_forecast")?
                    .and_then(|f| serde_json::from_str::<move_types::WeightForecast>(&f).ok())
                    .filter(|f| {
                        day(&f.made_on)
                            .is_ok_and(|made| (0..=7).contains(&days_between(made, today)))
                    })
            } else {
                None
            },
            energy,
            nutrients,
            logged_days,
            needed_days: nutrition::NEEDED_DAYS,
            score,
            score_parts,
            kinds,
            weight,
        })
    }

    /// How the food of `date` is going at local `hour` (24: the day is
    /// over), against the owner's usual day of the 14 before it.
    pub fn day_pace(&self, date: &str, hour: u8) -> Res<move_types::DayPace> {
        let today = day(date)?;
        let hour = hour.min(24);
        let needs = self.nutrition(date)?;
        let balance = needs.balance;
        let conn = self.conn();
        let zone = jiff::tz::TimeZone::get(&Self::settings_in(&conn)?.timezone)
            .unwrap_or(jiff::tz::TimeZone::UTC);
        let from = today.saturating_sub(i64::from(nutrition::WINDOW_DAYS).days());
        let mut statement = db(conn.prepare(&format!(
            "SELECT {}, logged_at FROM {}
             WHERE date BETWEEN ?1 AND ?2 AND kinds IS NOT NULL ORDER BY date, id",
            Self::FOOD_COLUMNS,
            Self::FOOD_FROM
        )))?;
        // Each sorted entry with the local hour it was written down at,
        // when that was on its own day (not filled in afterwards).
        let rows: Vec<(Food, Option<String>)> = db(db(statement.query_map(
            [from.to_string(), today.to_string()],
            |r| {
                Ok((
                    Self::food_row(r)?,
                    r.get::<_, Option<String>>(Self::FOOD_NEXT)?,
                ))
            },
        ))?
        .collect())?;
        let rows: Vec<(Food, Option<u8>)> = rows
            .into_iter()
            .map(|(food, at)| {
                let at = at
                    .and_then(|at| at.parse::<jiff::Timestamp>().ok())
                    .map(|at| at.to_zoned(zone.clone()))
                    .filter(|at| at.date().to_string() == food.date)
                    .map(|at| at.hour() as u8);
                (food, at)
            })
            .collect();
        let kcal = |entries: &[&Food]| nutrition::eaten(entries.iter().copied()).kcal();
        let (now, before): (Vec<_>, Vec<_>) = rows.iter().partition(|(f, _)| f.date == date);
        let todays: Vec<Food> = now.iter().map(|(f, _)| f.clone()).collect();
        let mut days: Vec<&str> = before.iter().map(|(f, _)| f.date.as_str()).collect();
        days.dedup();
        let mean = |values: Vec<f64>, least: usize| {
            (values.len() >= least).then(|| values.iter().sum::<f64>() / values.len() as f64)
        };
        let usual_day = mean(
            days.iter()
                .map(|d| {
                    kcal(
                        &before
                            .iter()
                            .filter(|(f, _)| f.date == *d)
                            .map(|(f, _)| f)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect(),
            nutrition::NEEDED_DAYS as usize,
        );
        // What was still logged from this hour on, on the days that were
        // logged as they went (every entry with its hour). Three at least.
        let usual_rest = if hour >= 24 {
            Some(0.0)
        } else {
            mean(
                days.iter()
                    .filter(|d| {
                        before
                            .iter()
                            .filter(|(f, _)| f.date == **d)
                            .all(|(_, at)| at.is_some())
                    })
                    .map(|d| {
                        kcal(
                            &before
                                .iter()
                                .filter(|(f, at)| f.date == *d && at.is_some_and(|h| h >= hour))
                                .map(|(f, _)| f)
                                .collect::<Vec<_>>(),
                        )
                    })
                    .collect(),
                3,
            )
        };
        let so_far_kcal = kcal(&todays.iter().collect::<Vec<_>>());
        let (so_far, ends, ends_kcal, verdict) =
            nutrition::pace(so_far_kcal, usual_rest, usual_day, balance.as_ref());
        let over = ends_kcal
            .zip(balance.as_ref())
            .map(|(kcal, b)| kcal > b.target)
            .or(ends.map(|e| e > 100.0));
        Ok(move_types::DayPace {
            date: today.to_string(),
            hour,
            entries: todays.len() as u32,
            so_far,
            ends,
            ends_kcal,
            target: balance.as_ref().map(|b| b.target),
            verdict,
            changes: nutrition::day_changes(&todays, over),
            met: needs
                .energy
                .as_ref()
                .map(|energy| nutrition::met(&nutrition::eaten(&todays), energy, &needs.nutrients))
                .unwrap_or_default(),
        })
    }

    /// Make today's weight forecast when forecasts are on and none was
    /// made today: `model(series, horizon)` is the time-series model. What
    /// is missing for one is kept too, so it is not asked again all day.
    /// `None`: nothing to do.
    pub fn forecast_weight(
        &self,
        now: jiff::Timestamp,
        model_name: &str,
        model: forecast::Model<'_>,
    ) -> Res<Option<Result<move_types::WeightForecast, String>>> {
        let settings = self.settings()?;
        if !settings.forecast {
            return Ok(None);
        }
        let zone = jiff::tz::TimeZone::get(&settings.timezone).map_err(|e| e.to_string())?;
        let today = now.to_zoned(zone).date();
        let weighings: Vec<(Date, f64)> = {
            let conn = self.conn();
            if Self::kv(&conn, "weight_forecast_tried")?.as_deref() == Some(&today.to_string()) {
                return Ok(None);
            }
            Self::measurements_in(&conn)?
                .into_iter()
                .filter(|m| m.kind.eq_ignore_ascii_case("weight"))
                .filter_map(|m| Some((day(&m.date).ok()?, m.value)))
                .collect()
        };
        // The model takes seconds: the data is not held while it runs.
        let made = forecast::weight(&weighings, today, model_name, model);
        let conn = self.conn();
        Self::set_kv(&conn, "weight_forecast_tried", &today.to_string())?;
        if let Ok(forecast) = &made {
            let stored = serde_json::to_string(forecast).map_err(|e| e.to_string())?;
            Self::set_kv(&conn, "weight_forecast", &stored)?;
        }
        Ok(Some(made))
    }

    // ---- body -----------------------------------------------------------

    /// Newest first, one a day and kind: the value of the most trusted
    /// source that has one ([`SOURCES`]), with the other sources' beside it.
    fn measurements_in(conn: &Connection) -> Res<Vec<Measurement>> {
        let mut statement = db(conn.prepare(
            "SELECT id, date, kind, value, unit, source FROM measurements
             ORDER BY date DESC, kind,
               CASE source WHEN 'manual' THEN 0 WHEN 'scan' THEN 1 WHEN 'watch' THEN 2 ELSE 3 END,
               id DESC",
        ))?;
        let rows = db(statement.query_map([], |r| {
            Ok(Measurement {
                id: r.get::<_, i64>(0)?.to_string(),
                date: r.get(1)?,
                kind: r.get(2)?,
                value: r.get(3)?,
                unit: r.get(4)?,
                source: r.get(5)?,
                also: Vec::new(),
            })
        }))?;
        let mut out: Vec<Measurement> = Vec::new();
        for row in rows {
            let row = db(row)?;
            match out.last_mut() {
                Some(first)
                    if first.date == row.date && first.kind.eq_ignore_ascii_case(&row.kind) =>
                {
                    first.also.push(OtherSource {
                        source: row.source,
                        value: row.value,
                    });
                }
                _ => out.push(row),
            }
        }
        Ok(out)
    }

    /// Each source keeps its own value of a day and kind; writing it again
    /// replaces only that source's.
    pub(crate) fn put_measurement(
        conn: &Connection,
        date: &str,
        kind: &str,
        unit: &str,
        value: f64,
        source: &str,
    ) -> Res<()> {
        db(conn.execute(
            "INSERT INTO measurements (date, kind, value, unit, source) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (date, kind, source) DO UPDATE SET value = excluded.value, unit = excluded.unit",
            params![date, kind, value, unit, source],
        ))
        .map(|_| ())
    }

    /// What the scans of `date` say that day's weight and body fat are:
    /// the newest scan's, or nothing once the day has no scan.
    fn scan_measurements(conn: &Connection, date: &str) -> Res<()> {
        db(conn.execute(
            "DELETE FROM measurements WHERE date = ?1 AND source = 'scan'",
            [date],
        ))?;
        let figures: Option<String> = db(conn
            .query_row(
                "SELECT figures FROM scans WHERE date = ?1 ORDER BY id DESC LIMIT 1",
                [date],
                |r| r.get(0),
            )
            .optional())?;
        let values: BTreeMap<String, f64> = figures
            .and_then(|f| serde_json::from_str(&f).ok())
            .unwrap_or_default();
        for (key, kind, unit) in [("weight", "Weight", "kg"), ("fat_percent", "Body fat", "%")] {
            if let Some(value) = values.get(key).filter(|v| **v > 0.0) {
                Self::put_measurement(conn, date, kind, unit, *value, "scan")?;
            }
        }
        Ok(())
    }

    pub fn body(&self) -> Res<Body> {
        let conn = self.conn();
        let measurements = Self::measurements_in(&conn)?;
        let mut kinds: Vec<(String, String)> = KINDS
            .iter()
            .map(|(k, u)| ((*k).to_owned(), (*u).to_owned()))
            .collect();
        for m in &measurements {
            if !kinds.iter().any(|(k, _)| k.eq_ignore_ascii_case(&m.kind)) {
                kinds.push((m.kind.clone(), m.unit.clone()));
            }
        }
        let mut statement = db(conn.prepare(
            "SELECT id, date, pose FROM photos WHERE pose <> 'Scan' ORDER BY date DESC, id DESC",
        ))?;
        let photos = db(db(statement.query_map([], |r| {
            Ok(Photo {
                id: r.get::<_, i64>(0)?.to_string(),
                date: r.get(1)?,
                pose: r.get(2)?,
            })
        }))?
        .collect())?;
        let mut statement = db(conn.prepare(
            "SELECT id, date, device, figures, photo_id FROM scans ORDER BY date DESC, id DESC",
        ))?;
        let scans = db(db(statement.query_map([], |r| {
            Ok(Scan {
                id: r.get::<_, i64>(0)?.to_string(),
                date: r.get(1)?,
                device: r.get(2)?,
                values: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
                photo_id: r.get::<_, Option<i64>>(4)?.map(|id| id.to_string()),
            })
        }))?
        .collect())?;
        Ok(Body {
            measurements,
            kinds,
            photos,
            scans,
        })
    }

    pub fn save_measurements(&self, draft: MeasurementsDraft) -> Res<()> {
        let date = day(&draft.date)?.to_string();
        if draft.values.is_empty() {
            return Err("Enter at least one measurement.".into());
        }
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        for (kind, unit, value) in draft.values {
            let kind = named(&kind, "The measurement")?;
            let unit = text(&unit, "The unit")?;
            if !value.is_finite() || value <= 0.0 || value > 1000.0 {
                return Err(format!("{kind} must be between 0 and 1000."));
            }
            Self::put_measurement(&tx, &date, &kind, &unit, value, "manual")?;
        }
        db(tx.commit())
    }

    pub fn delete_measurement(&self, id: &str) -> Res<()> {
        db(self
            .conn()
            .execute("DELETE FROM measurements WHERE id = ?1", [row_id(id)?]))
        .map(|_| ())
    }

    /// The picture's bytes and file extension, when it is a JPEG, PNG or
    /// WebP of an allowed size.
    pub fn decode(picture: &Picture) -> Res<(Vec<u8>, &'static str)> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(picture.data.trim())
            .map_err(|_| "The picture could not be read.")?;
        if bytes.len() > MAX_PICTURE {
            return Err("The picture is too large (6 MB at most).".into());
        }
        let kind = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "jpg"
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            "webp"
        } else {
            return Err("Use a JPEG, PNG or WebP picture.".into());
        };
        Ok((bytes, kind))
    }

    fn mime(extension: &str) -> &'static str {
        match extension {
            "png" => "image/png",
            "webp" => "image/webp",
            _ => "image/jpeg",
        }
    }

    pub fn add_photo(&self, date: &str, pose: &str, picture: &Picture) -> Res<Photo> {
        let date = day(date)?.to_string();
        let pose = named(pose, "The pose")?;
        let (bytes, extension) = Self::decode(picture)?;
        std::fs::create_dir_all(&self.photos).map_err(|e| format!("No picture folder: {e}"))?;
        let conn = self.conn();
        db(conn.execute(
            "INSERT INTO photos (date, pose, mime, file) VALUES (?1, ?2, ?3, '')",
            params![date, pose, Self::mime(extension)],
        ))?;
        let id = conn.last_insert_rowid();
        let file = format!("{id}.{extension}");
        let written = std::fs::write(self.photos.join(&file), &bytes);
        if let Err(e) = written {
            let _ = conn.execute("DELETE FROM photos WHERE id = ?1", [id]);
            return Err(format!("The picture could not be stored: {e}"));
        }
        db(conn.execute(
            "UPDATE photos SET file = ?2 WHERE id = ?1",
            params![id, file],
        ))?;
        Ok(Photo {
            id: id.to_string(),
            date,
            pose,
        })
    }

    /// A stored picture, as the UI shows it (base64).
    pub fn photo(&self, id: &str) -> Res<Picture> {
        let found: Option<(String, String)> = db(self
            .conn()
            .query_row(
                "SELECT mime, file FROM photos WHERE id = ?1",
                [row_id(id)?],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let (mime, file) = found.ok_or("That picture no longer exists.")?;
        let bytes =
            std::fs::read(self.photos.join(file)).map_err(|_| "That picture's file is missing.")?;
        Ok(Picture {
            mime,
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        })
    }

    pub fn delete_photo(&self, id: &str) -> Res<()> {
        let id = row_id(id)?;
        let conn = self.conn();
        let file: Option<String> = db(conn
            .query_row("SELECT file FROM photos WHERE id = ?1", [id], |r| r.get(0))
            .optional())?;
        db(conn.execute("DELETE FROM photos WHERE id = ?1", [id]))?;
        if let Some(file) = file.filter(|f| !f.is_empty()) {
            let _ = std::fs::remove_file(self.photos.join(file));
        }
        Ok(())
    }

    /// Save a scan the owner checked. Its weight, body fat and waist-free
    /// figures also fill that day's measurements. `sheet` keeps the picture.
    pub fn save_scan(&self, mut scan: Scan, sheet: Option<&Picture>) -> Res<Scan> {
        scan.date = day(&scan.date)?.to_string();
        scan.device = text(&scan.device, "The device")?;
        scan.values.retain(|key, value| {
            move_types::SCAN_FIELDS.iter().any(|(k, _, _)| k == key) && value.is_finite()
        });
        if scan.values.is_empty() {
            return Err("Enter at least one figure of the scan.".into());
        }
        if scan.values.values().any(|v| *v < 0.0 || *v > 100_000.0) {
            return Err("A figure of the scan is out of range.".into());
        }
        if let Some(sheet) = sheet {
            scan.photo_id = Some(self.add_photo(&scan.date, "Scan", sheet)?.id);
        }
        let figures = serde_json::to_string(&scan.values).map_err(|e| e.to_string())?;
        let photo = scan.photo_id.as_deref().map(row_id).transpose()?;
        let conn = self.conn();
        if scan.id.is_empty() {
            db(conn.execute(
                "INSERT INTO scans (date, device, figures, photo_id) VALUES (?1, ?2, ?3, ?4)",
                params![scan.date, scan.device, figures, photo],
            ))?;
            scan.id = conn.last_insert_rowid().to_string();
        } else {
            let id = row_id(&scan.id)?;
            // A corrected date takes the figures off the day it was on.
            let before: Option<String> = db(conn
                .query_row("SELECT date FROM scans WHERE id = ?1", [id], |r| r.get(0))
                .optional())?;
            db(conn.execute(
                "UPDATE scans SET date = ?2, device = ?3, figures = ?4 WHERE id = ?1",
                params![id, scan.date, scan.device, figures],
            ))?;
            if let Some(before) = before.filter(|b| *b != scan.date) {
                Self::scan_measurements(&conn, &before)?;
            }
        }
        Self::scan_measurements(&conn, &scan.date)?;
        Ok(scan)
    }

    pub fn delete_scan(&self, id: &str) -> Res<()> {
        let id = row_id(id)?;
        let found: Option<(Option<i64>, String)> = db(self
            .conn()
            .query_row(
                "SELECT photo_id, date FROM scans WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let (photo, date) = found.unzip();
        let photo = photo.flatten();
        {
            let conn = self.conn();
            db(conn.execute("DELETE FROM scans WHERE id = ?1", [id]))?;
            // Its weight and body fat go with it.
            if let Some(date) = date {
                Self::scan_measurements(&conn, &date)?;
            }
        }
        if let Some(photo) = photo {
            self.delete_photo(&photo.to_string())?;
        }
        Ok(())
    }

    // ---- watch ----------------------------------------------------------

    const WATCH_DAY: &'static str = "date, steps, active_kcal, sleep_minutes, resting_hr,
        distance_m, total_kcal, hrv_ms, deep_minutes, rem_minutes, light_minutes, awake_minutes";

    const WATCH_SESSION: &'static str = "date, kind, minutes, distance_m, avg_hr, max_hr";

    /// The watch's last `days` days with data, and its sessions of the
    /// twelve weeks up to `date`, also week by week.
    pub fn watch(&self, days: u32, date: &str) -> Res<Watch> {
        let today = day(date)?;
        let conn = self.conn();
        let mut statement = db(conn.prepare(&format!(
            "SELECT {} FROM watch_days WHERE date <= ?2 ORDER BY date DESC LIMIT ?1",
            Self::WATCH_DAY
        )))?;
        let listed = db(db(statement.query_map(
            params![days.clamp(1, 366), today.to_string()],
            Self::watch_row,
        ))?
        .collect())?;
        let this_week = monday(today);
        let first_week = this_week.saturating_sub((7 * 11).days());
        let mut statement = db(conn.prepare(&format!(
            "SELECT {} FROM watch_sessions WHERE date BETWEEN ?1 AND ?2
             ORDER BY start_ms DESC LIMIT 2000",
            Self::WATCH_SESSION
        )))?;
        let sessions: Vec<WatchSession> = db(db(statement.query_map(
            [first_week.to_string(), today.to_string()],
            Self::session_row,
        ))?
        .collect())?;
        let weeks = (0..12)
            .map(|i| {
                let start = first_week.saturating_add((7 * i64::from(i)).days());
                let end = start.saturating_add(6.days()).to_string();
                let start = start.to_string();
                let mut kinds: Vec<(String, u32)> = Vec::new();
                let mut count = 0;
                for s in sessions.iter().filter(|s| s.date >= start && s.date <= end) {
                    count += 1;
                    match kinds.iter_mut().find(|(kind, _)| *kind == s.kind) {
                        Some((_, minutes)) => *minutes += s.minutes,
                        None => kinds.push((s.kind.clone(), s.minutes)),
                    }
                }
                kinds.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                move_types::WatchWeek {
                    start,
                    sessions: count,
                    kinds,
                }
            })
            .collect();
        Ok(Watch {
            days: listed,
            sessions,
            weeks,
            received_at: Self::kv(&conn, "watch_received_at")?,
            received_records: Self::kv(&conn, "watch_received_records")?
                .and_then(|n| n.parse().ok())
                .unwrap_or(0),
        })
    }

    fn watch_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<WatchDay> {
        let km = |metres: Option<f64>| metres.map(|m| (m / 10.0).round() / 100.0);
        Ok(WatchDay {
            date: r.get(0)?,
            steps: r.get(1)?,
            active_kcal: r.get(2)?,
            sleep_minutes: r.get(3)?,
            resting_hr: r.get(4)?,
            distance_km: km(r.get(5)?),
            total_kcal: r.get(6)?,
            hrv_ms: r.get(7)?,
            deep_minutes: r.get(8)?,
            rem_minutes: r.get(9)?,
            light_minutes: r.get(10)?,
            awake_minutes: r.get(11)?,
        })
    }

    fn session_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<WatchSession> {
        Ok(WatchSession {
            date: r.get(0)?,
            kind: r.get(1)?,
            minutes: r.get(2)?,
            distance_km: r
                .get::<_, Option<f64>>(3)?
                .map(|m| (m / 10.0).round() / 100.0),
            avg_hr: r.get(4)?,
            max_hr: r.get(5)?,
        })
    }

    /// Keep what the phone sent by itself (`hook`), a few records at a
    /// time. Sending one again changes nothing.
    pub fn receive_health(&self, body: &[u8], now: jiff::Timestamp) -> Res<move_types::HookReport> {
        let zone =
            jiff::tz::TimeZone::get(&self.settings()?.timezone).unwrap_or(jiff::tz::TimeZone::UTC);
        let batch = hook::read(body, &zone)?;
        let mut conn = self.conn();
        let tx = db(conn.transaction())?;
        let stored = watch::store(&tx, &batch)?;
        let stamp = now.to_zoned(zone).strftime("%Y-%m-%d %H:%M").to_string();
        Self::set_kv(&tx, "watch_received_at", &stamp)?;
        Self::set_kv(
            &tx,
            "watch_received_records",
            &(stored.records + stored.sessions).to_string(),
        )?;
        db(tx.commit())?;
        Ok(move_types::HookReport {
            records: stored.records,
            sessions: stored.sessions,
            deleted: stored.deleted,
            days: stored.days,
        })
    }

    // ---- days without a gym ---------------------------------------------

    /// The days without a gym, as Money's events have them now. The app
    /// hands them over before Move is asked anything, so nothing is kept
    /// here that could go stale. The plan, the streak, the reminder, the
    /// newsletter and the brief's lines all follow them.
    pub fn set_gym_rest(&self, days: Vec<GymRest>) {
        *self
            .gym_rest
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = days;
    }

    /// What the owner says they can and cannot do, as a model is told it
    /// (empty: nothing said). Handed over as [`Service::set_gym_rest`] is.
    pub fn set_can_do(&self, told: String) {
        *self
            .can_do
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = told;
    }

    fn can_do(&self) -> String {
        self.can_do
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The event that leaves `date` without a gym.
    fn gym_rest_on(&self, date: Date) -> Option<String> {
        self.gym_rest
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|r| r.from <= date && date <= r.to)
            .map(|r| r.event.clone())
    }

    /// The sessions the week from `monday` asks for: `target` over the days
    /// that had a gym, rounded up.
    fn sessions_asked(&self, monday: Date, target: u32) -> u32 {
        let open = (0..7)
            .filter(|i| {
                self.gym_rest_on(monday.saturating_add(i64::from(*i).days()))
                    .is_none()
            })
            .count() as u32;
        (target * open).div_ceil(7)
    }

    // ---- today and the reminder -----------------------------------------

    pub fn today(&self, date: &str) -> Res<Today> {
        let today = day(date)?;
        let conn = self.conn();
        let settings = Self::settings_in(&conn)?;
        let gym = Self::gym_dates(&conn)?;
        let last = gym.iter().rev().find(|d| **d <= today).copied();
        let this_week = monday(today);
        let mut per_week: BTreeMap<Date, u32> = BTreeMap::new();
        for date in &gym {
            *per_week.entry(monday(*date)).or_default() += 1;
        }
        let weeks: Vec<Week> = (0..12)
            .rev()
            .map(|back| {
                let start = this_week.saturating_sub((7 * i64::from(back)).days());
                Week {
                    start: start.to_string(),
                    sessions: per_week.get(&start).copied().unwrap_or(0),
                }
            })
            .collect();
        let mut streak = 0;
        let mut week = this_week.saturating_sub(7.days());
        // The events' days are few, so weeks passed over come to an end;
        // before the first session there is nothing to count.
        let first = gym.first().copied().map(monday);
        while first.is_some_and(|first| week >= first) {
            let asked = self.sessions_asked(week, settings.sessions_per_week);
            let had = per_week.get(&week).copied().unwrap_or(0);
            if had < asked {
                break;
            }
            // A whole week without a gym neither counts nor breaks it.
            if asked > 0 || had > 0 {
                streak += 1;
            }
            week = week.saturating_sub(7.days());
        }
        let eaten = Self::foods_where(&conn, "WHERE date = ?1", &[&today.to_string()])?;
        let drinks_week = Self::drinks(&Self::foods_where(
            &conn,
            "WHERE date BETWEEN ?1 AND ?2",
            &[&this_week.to_string(), &today.to_string()],
        )?);
        let weights: Vec<Measurement> = Self::measurements_in(&conn)?
            .into_iter()
            .filter(|m| m.kind.eq_ignore_ascii_case("weight") && m.date <= today.to_string())
            .collect();
        let weight = weights.first().cloned();
        let weight_before = weight.as_ref().and_then(|latest| {
            let cut = day(&latest.date)
                .ok()?
                .saturating_sub(21.days())
                .to_string();
            weights.iter().find(|m| m.date <= cut).cloned()
        });
        let workout = Self::workouts_where(&conn, "WHERE date = ?1", &[&today.to_string()])?
            .into_iter()
            .next();
        let watch = db(conn
            .query_row(
                &format!("SELECT {} FROM watch_days WHERE date = ?1", Self::WATCH_DAY),
                [today.to_string()],
                Self::watch_row,
            )
            .optional())?;
        let has_workout = workout.is_some();
        let gym_rest = self.gym_rest_on(today);
        let measure_due = Self::measure_due(&conn, today, settings.scan_every_weeks)?;
        Ok(Today {
            date: today.to_string(),
            days_since_gym: last.map(|l| u32::try_from(days_between(l, today)).unwrap_or(0)),
            last_gym: last.map(|l| l.to_string()),
            week_sessions: per_week.get(&this_week).copied().unwrap_or(0),
            week_target: settings.sessions_per_week,
            planned_today: gym_rest.is_none()
                && settings
                    .gym_days
                    .contains(&(today.weekday().to_monday_one_offset() as u8)),
            gym_rest,
            streak_weeks: streak,
            weeks,
            food_entries: eaten.len() as u32,
            food_kinds: Self::kinds_of(eaten.iter()),
            drinks_today: Self::drinks(&eaten),
            drinks_week,
            drinks_limit: settings.drinks_limit,
            weight,
            weight_before,
            workout,
            watch,
            measure_today: !measure_due.is_empty()
                && today.weekday().to_monday_one_offset() as u8 == settings.measure_day,
            measure_due,
            unlogged: if has_workout {
                None
            } else {
                db(conn
                    .query_row(
                        &format!(
                            "SELECT {} FROM watch_sessions
                              WHERE date = ?1 AND minutes >= 20
                                AND kind NOT LIKE '%walk%' AND kind NOT LIKE '%hik%'
                              ORDER BY minutes DESC LIMIT 1",
                            Self::WATCH_SESSION
                        ),
                        [today.to_string()],
                        Self::session_row,
                    )
                    .optional())?
            },
        })
    }

    /// What is due to be measured on `today`: the weight and body
    /// composition and the waist when the last is a week old (six days,
    /// so that measuring every Saturday is never late), a body scan when
    /// the last is `scan_weeks` old. Each only once it has been measured
    /// at all or the day comes: nothing measured yet is due too.
    fn measure_due(conn: &Connection, today: Date, scan_weeks: u32) -> Res<Vec<String>> {
        let week_ago = today.saturating_sub(6.days()).to_string();
        let today_text = today.to_string();
        let recent = |kinds: &str| -> Res<bool> {
            db(conn.query_row(
                &format!(
                    "SELECT EXISTS (SELECT 1 FROM measurements
                       WHERE kind IN ({kinds}) AND date > ?1 AND date <= ?2)"
                ),
                params![week_ago, today_text],
                |r| r.get(0),
            ))
        };
        let mut due = Vec::new();
        if !recent("'Weight', 'Body fat'")? {
            due.push("Weight and body composition on the watch, before you eat".to_owned());
        }
        if !recent("'Waist'")? {
            due.push("Waist".to_owned());
        }
        let last_scan: Option<String> = db(conn.query_row(
            "SELECT MAX(date) FROM scans WHERE date <= ?1",
            [&today_text],
            |r| r.get(0),
        ))?;
        let scan_due = match last_scan.as_deref().map(day) {
            Some(Ok(last)) => days_between(last, today) >= 7 * i64::from(scan_weeks),
            _ => true,
        };
        if scan_due {
            due.push(match last_scan {
                Some(last) => format!("A body scan (the last was on {last})"),
                None => "A body scan".to_owned(),
            });
        }
        Ok(due)
    }

    /// The measuring reminder that is due at `now`: (title, body). On the
    /// measuring day only, once, from its hour until noon (measuring is a
    /// morning thing), and only when something is due.
    /// [`Self::measure_reminder_sent`] records that it went out.
    pub fn measure_reminder_due(&self, now: jiff::Timestamp) -> Res<Option<(String, String)>> {
        let settings = self.settings()?;
        if !settings.measure_reminder {
            return Ok(None);
        }
        let zone = jiff::tz::TimeZone::get(&settings.timezone).map_err(|e| e.to_string())?;
        let local = now.to_zoned(zone);
        let hour = local.hour() as u8;
        if local.weekday().to_monday_one_offset() as u8 != settings.measure_day
            || hour < settings.measure_hour
            || hour > settings.measure_hour.max(11)
        {
            return Ok(None);
        }
        let conn = self.conn();
        if Self::kv(&conn, "measure_reminded_on")?.as_deref() == Some(&local.date().to_string()) {
            return Ok(None);
        }
        let due = Self::measure_due(&conn, local.date(), settings.scan_every_weeks)?;
        Ok(measure_text(&due))
    }

    pub fn measure_reminder_sent(&self, now: jiff::Timestamp) -> Res<()> {
        let zone =
            jiff::tz::TimeZone::get(&self.settings()?.timezone).map_err(|e| e.to_string())?;
        Self::set_kv(
            &self.conn(),
            "measure_reminded_on",
            &now.to_zoned(zone).date().to_string(),
        )
    }

    /// The gym reminder that is due at `now`: (title, body). At most one a
    /// day, from the reminder hour until 22:00, and never on a day with a
    /// workout. [`Self::reminder_sent`] records that it went out.
    pub fn reminder_due(&self, now: jiff::Timestamp) -> Res<Option<(String, String)>> {
        let settings = self.settings()?;
        if !settings.reminder {
            return Ok(None);
        }
        let zone = jiff::tz::TimeZone::get(&settings.timezone).map_err(|e| e.to_string())?;
        let local = now.to_zoned(zone);
        let hour = local.hour() as u8;
        if hour < settings.reminder_hour || hour >= 22 {
            return Ok(None);
        }
        let date = local.date().to_string();
        if Self::kv(&self.conn(), "reminded_on")?.as_deref() == Some(&date) {
            return Ok(None);
        }
        Ok(reminder_text(
            &self.today(&date)?,
            settings.reminder_after_days,
        ))
    }

    pub fn reminder_sent(&self, now: jiff::Timestamp) -> Res<()> {
        let zone =
            jiff::tz::TimeZone::get(&self.settings()?.timezone).map_err(|e| e.to_string())?;
        Self::set_kv(
            &self.conn(),
            "reminded_on",
            &now.to_zoned(zone).date().to_string(),
        )
    }
}

/// What the measuring reminder says for what is `due`.
pub fn measure_text(due: &[String]) -> Option<(String, String)> {
    if due.is_empty() {
        return None;
    }
    Some((
        "Measuring day".into(),
        format!("Due today: {}.", due.join("; ").to_lowercase()),
    ))
}

/// What the reminder says for `today`, when it has something to say.
pub fn reminder_text(today: &Today, after_days: u32) -> Option<(String, String)> {
    // Logged, or seen by the watch: either way the day is done. Without a
    // gym there is nothing to remind of.
    if today.gym_rest.is_some() || today.workout.is_some() || today.days_since_gym == Some(0) {
        return None;
    }
    let week = format!(
        "{} of {} this week.",
        today.week_sessions, today.week_target
    );
    match today.days_since_gym {
        Some(days) if days >= after_days => Some((
            format!("{days} days off the gym"),
            format!("You have been {days} days off the gym. Do you want to go today? {week}"),
        )),
        _ if today.planned_today => Some((
            "Gym day".into(),
            format!("Today is a planned gym day. Are you going? {week}"),
        )),
        None if today.week_target > 0 => Some((
            "Start at the gym".into(),
            "No workout logged yet. Do you want to go to the gym today?".into(),
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
