//! What the watch recorded, kept record by record so that it can arrive in
//! pieces and more than once: the phone's deliveries (`hook`) end up here,
//! and a day's figures are worked out again from its records whenever one
//! of them changes.
//!
//! A record is one of its kind per start time and writing app. The same
//! record sent twice replaces itself; the phone and the watch both counting
//! steps are two apps, and a day takes the larger app's total, not the sum.

use std::collections::BTreeSet;

use move_types::WatchSession;
use rusqlite::{Connection, OptionalExtension, params};

use crate::{Res, db};

pub const STEPS: &str = "steps";
pub const ACTIVE: &str = "active_kcal";
/// Minutes asleep, on the day the night ends.
pub const SLEEP: &str = "sleep";
pub const RESTING: &str = "resting_hr";
pub const WEIGHT: &str = "weight";
pub const BODY_FAT: &str = "body_fat";
pub const LEAN: &str = "lean_mass";
pub const BASAL: &str = "basal_kcal";
pub const VO2: &str = "vo2_max";
/// Metres moved.
pub const DISTANCE: &str = "distance";
/// Kilocalories spent in all, resting included.
pub const TOTAL: &str = "total_kcal";
/// Heart rate variability (RMSSD), milliseconds.
pub const HRV: &str = "hrv";
/// A night's minutes in each stage, on the day the night ends.
pub const DEEP: &str = "sleep_deep";
pub const REM: &str = "sleep_rem";
pub const LIGHT: &str = "sleep_light";
pub const AWAKE: &str = "sleep_awake";

/// The kinds that become that day's measurement (the last record of the
/// day): record kind, measurement kind, unit, and the range that is a
/// body's and not a mistake.
pub const MEASURED: [(&str, &str, &str, f64, f64); 5] = [
    (WEIGHT, "Weight", "kg", 20.0, 400.0),
    (BODY_FAT, "Body fat", "%", 2.0, 75.0),
    (LEAN, "Lean mass", "kg", 10.0, 200.0),
    (BASAL, "Resting energy", "kcal", 500.0, 5000.0),
    (VO2, "VO2 max", "ml/kg/min", 10.0, 100.0),
];

/// The origin of the day totals that were here before records were kept.
pub const EARLIER: &str = "earlier import";

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub kind: &'static str,
    pub start_ms: i64,
    /// The app that wrote it (a package name).
    pub origin: String,
    /// The local day it counts for.
    pub date: String,
    pub value: f64,
    /// Health Connect's own id, when the phone sends it. A record worked
    /// out from another (a night's minutes in a stage) has that one's id
    /// with "#" and its own kind after it, and goes when that one goes.
    pub id: Option<String>,
}

#[derive(Debug, Default)]
pub struct Batch {
    pub records: Vec<Record>,
    /// By start time (milliseconds), which tells sessions apart.
    pub sessions: Vec<(i64, WatchSession)>,
    /// Health Connect ids of records that were deleted on the phone.
    pub deleted: Vec<String>,
}

/// What [`store`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    pub records: u32,
    pub sessions: u32,
    pub deleted: u32,
    pub days: u32,
}

/// Keep `batch` and work out again every day it touches.
pub fn store(conn: &Connection, batch: &Batch) -> Res<Stored> {
    let mut stored = Stored::default();
    let mut days: BTreeSet<String> = BTreeSet::new();
    for id in &batch.deleted {
        days.extend(forget(conn, id, None)?);
        stored.deleted += 1;
    }
    for r in &batch.records {
        if !r.value.is_finite() {
            continue;
        }
        // An edited record keeps its id and may have moved in time.
        if let Some(id) = &r.id {
            days.extend(forget(conn, id, Some((r.kind, r.start_ms, &r.origin)))?);
        }
        db(conn.execute(
            "INSERT INTO watch_records (kind, start_ms, origin, date, value, hc_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (kind, start_ms, origin) DO UPDATE SET
               date = excluded.date, value = excluded.value,
               hc_id = COALESCE(excluded.hc_id, hc_id)",
            params![r.kind, r.start_ms, r.origin, r.date, r.value, r.id],
        ))?;
        days.insert(r.date.clone());
        stored.records += 1;
    }
    for (start, s) in &batch.sessions {
        db(conn.execute(
            "INSERT INTO watch_sessions (start_ms, date, kind, minutes, distance_m, avg_hr, max_hr)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (start_ms) DO UPDATE SET kind = excluded.kind, minutes = excluded.minutes,
               distance_m = COALESCE(excluded.distance_m, distance_m),
               avg_hr = COALESCE(excluded.avg_hr, avg_hr),
               max_hr = COALESCE(excluded.max_hr, max_hr)",
            params![
                start,
                s.date,
                s.kind,
                s.minutes,
                s.distance_km.map(|km| km * 1000.0),
                s.avg_hr,
                s.max_hr
            ],
        ))?;
        stored.sessions += 1;
    }
    for date in &days {
        work_out(conn, date)?;
    }
    stored.days = days.len() as u32;
    Ok(stored)
}

/// Drop the records with Health Connect id `id`, except the one at `keep`
/// (kind, start, origin). Without `keep` the record is gone from the
/// phone, and what was worked out from it ("id#kind") goes too. The days
/// they counted for.
fn forget(conn: &Connection, id: &str, keep: Option<(&str, i64, &str)>) -> Res<Vec<String>> {
    let derived = if keep.is_none() { 1 } else { 0 };
    let (kind, start, origin) = keep.unwrap_or(("", i64::MIN, ""));
    let mut statement = db(conn.prepare(
        "DELETE FROM watch_records
          WHERE (hc_id = ?1 OR (?5 = 1 AND substr(hc_id, 1, length(?1) + 1) = ?1 || '#'))
            AND NOT (kind = ?2 AND start_ms = ?3 AND origin = ?4)
         RETURNING date",
    ))?;
    let dates = db(statement.query_map(params![id, kind, start, origin, derived], |r| r.get(0)))?;
    db(dates.collect())
}

/// The day's total of `kind`: each app's sum, and the largest of those.
fn total(conn: &Connection, date: &str, kind: &str) -> Res<Option<f64>> {
    db(conn.query_row(
        "SELECT MAX(app) FROM (SELECT SUM(value) AS app FROM watch_records
           WHERE date = ?1 AND kind = ?2 GROUP BY origin)",
        params![date, kind],
        |r| r.get(0),
    ))
}

/// The day's average of `kind` over its records.
fn average(conn: &Connection, date: &str, kind: &str) -> Res<Option<f64>> {
    db(conn.query_row(
        "SELECT AVG(value) FROM watch_records WHERE date = ?1 AND kind = ?2",
        params![date, kind],
        |r| r.get(0),
    ))
}

/// Work the day's figures out from its records: the watch day, and the
/// watch's measurement of each kind (the last one taken that day).
pub fn work_out(conn: &Connection, date: &str) -> Res<()> {
    let whole =
        |kind: &str| -> Res<Option<i64>> { Ok(total(conn, date, kind)?.map(|v| v.round() as i64)) };
    let steps = whole(STEPS)?;
    let active = total(conn, date, ACTIVE)?.map(f64::round);
    let sleep = whole(SLEEP)?;
    let resting = average(conn, date, RESTING)?.map(|v| v.round() as i64);
    let distance = total(conn, date, DISTANCE)?.map(f64::round);
    let spent = total(conn, date, TOTAL)?.map(f64::round);
    let hrv = average(conn, date, HRV)?.map(f64::round);
    let stages = [whole(DEEP)?, whole(REM)?, whole(LIGHT)?, whole(AWAKE)?];
    let nothing = steps.is_none()
        && active.is_none()
        && sleep.is_none()
        && resting.is_none()
        && distance.is_none()
        && spent.is_none()
        && hrv.is_none()
        && stages.iter().all(Option::is_none);
    if nothing {
        db(conn.execute("DELETE FROM watch_days WHERE date = ?1", [date]))?;
    } else {
        db(conn.execute(
            "INSERT INTO watch_days (date, steps, active_kcal, sleep_minutes, resting_hr,
               distance_m, total_kcal, hrv_ms, deep_minutes, rem_minutes, light_minutes, awake_minutes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT (date) DO UPDATE SET steps = excluded.steps,
               active_kcal = excluded.active_kcal, sleep_minutes = excluded.sleep_minutes,
               resting_hr = excluded.resting_hr, distance_m = excluded.distance_m,
               total_kcal = excluded.total_kcal, hrv_ms = excluded.hrv_ms,
               deep_minutes = excluded.deep_minutes, rem_minutes = excluded.rem_minutes,
               light_minutes = excluded.light_minutes, awake_minutes = excluded.awake_minutes",
            params![
                date, steps, active, sleep, resting, distance, spent, hrv, stages[0], stages[1],
                stages[2], stages[3]
            ],
        ))?;
    }
    for (kind, name, unit, _, _) in MEASURED {
        let last: Option<f64> = db(conn
            .query_row(
                "SELECT value FROM watch_records WHERE date = ?1 AND kind = ?2
                 ORDER BY start_ms DESC, origin LIMIT 1",
                params![date, kind],
                |r| r.get(0),
            )
            .optional())?;
        match last {
            Some(value) => {
                let value = (value * 10.0).round() / 10.0;
                crate::Service::put_measurement(conn, date, name, unit, value, "watch")?;
            }
            None => {
                db(conn.execute(
                    "DELETE FROM measurements WHERE date = ?1 AND kind = ?2 AND source = 'watch'",
                    params![date, name],
                ))?;
            }
        }
    }
    Ok(())
}

/// A value of `kind` that is a body's: `None` for a mistake (a weight of
/// 3 kg, a body fat of 0).
pub fn plausible(kind: &str, value: f64) -> Option<f64> {
    let (_, _, _, low, high) = MEASURED.iter().find(|m| m.0 == kind)?;
    (value.is_finite() && (*low..=*high).contains(&value)).then_some(value)
}
