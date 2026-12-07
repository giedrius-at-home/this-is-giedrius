//! What the phone sends by itself: the HC Webhook app
//! (github.com/mcnaveen/health-connect-webhook) reads Health Connect, where
//! Samsung Health puts the watch's data, and posts what is new as JSON.
//! This reads that body into records for [`crate::watch::store`].
//!
//! The body is one object with an array per kind of data (`steps`,
//! `sleep`, `weight`…), each record with ISO-8601 times and, when the app
//! sends raw records, a `metadata` object naming the writing app and
//! Health Connect's id. Kinds this does not keep (heart rate samples,
//! nutrition) are passed over; a record that does not read is skipped, not
//! an error, so one odd record never loses a delivery.

use jiff::tz::TimeZone;
use move_types::WatchSession;
use serde_json::Value;

use crate::watch::{self, Batch, Record};

/// A delivery may hold this many records of the kinds kept; more is not a
/// phone's two days.
const MAX_RECORDS: usize = 200_000;

fn millis(value: Option<&Value>) -> Option<i64> {
    value?
        .as_str()?
        .parse::<jiff::Timestamp>()
        .ok()
        .map(|t| t.as_millisecond())
}

fn date_of(millis: i64, zone: &TimeZone) -> Option<String> {
    let stamp = jiff::Timestamp::from_millisecond(millis).ok()?;
    Some(stamp.to_zoned(zone.clone()).date().to_string())
}

/// "EXERCISE_TYPE_STRENGTH_TRAINING" → "Strength training"; a bare number
/// stays "Exercise (type 70)".
fn session_name(kind: &str) -> String {
    let kind = kind.trim();
    if kind.is_empty() {
        return "Exercise".into();
    }
    if kind.chars().all(|c| c.is_ascii_digit()) {
        return format!("Exercise (type {kind})");
    }
    let words = kind
        .trim_start_matches("EXERCISE_TYPE_")
        .replace('_', " ")
        .to_lowercase();
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).take(60).collect(),
        None => "Exercise".into(),
    }
}

/// The delivery as records. An error only when the body is not the
/// phone's JSON at all.
pub fn read(body: &[u8], zone: &TimeZone) -> Result<Batch, String> {
    let document: Value =
        serde_json::from_slice(body).map_err(|_| "The delivery is not JSON.".to_owned())?;
    let Some(root) = document.as_object() else {
        return Err("The delivery is not a JSON object.".into());
    };
    let mut batch = Batch::default();
    // (payload key, value field, kind, by how much the value is multiplied).
    // A basal metabolic rate comes in watts; a day of one watt is 20.65 kcal.
    let kinds: [(&str, &str, &'static str, f64); 8] = [
        ("steps", "count", watch::STEPS, 1.0),
        ("active_calories", "calories", watch::ACTIVE, 1.0),
        ("resting_heart_rate", "bpm", watch::RESTING, 1.0),
        ("weight", "kilograms", watch::WEIGHT, 1.0),
        ("body_fat", "percentage", watch::BODY_FAT, 1.0),
        ("lean_body_mass", "kilograms", watch::LEAN, 1.0),
        (
            "basal_metabolic_rate",
            "watts",
            watch::BASAL,
            86_400.0 / 4184.0,
        ),
        ("vo2_max", "ml_per_kg_per_min", watch::VO2, 1.0),
    ];
    let meta = |record: &Value, field: &str| {
        record
            .get("metadata")
            .and_then(|m| m.get(field))
            .and_then(Value::as_str)
            .map(|s| s.chars().take(200).collect::<String>())
    };
    let list = |key: &str| {
        root.get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
    };
    for (key, field, kind, times) in kinds {
        for record in list(key) {
            let start = millis(record.get("start_time").or_else(|| record.get("time")));
            let value = record.get(field).and_then(Value::as_f64).map(|v| v * times);
            let (Some(start), Some(value)) = (start, value) else {
                continue;
            };
            let measured = watch::MEASURED.iter().any(|m| m.0 == kind);
            let fits = if measured {
                watch::plausible(kind, value).is_some()
            } else {
                (0.0..=1_000_000.0).contains(&value)
            };
            let Some(date) = date_of(start, zone).filter(|_| fits) else {
                continue;
            };
            batch.records.push(Record {
                kind,
                start_ms: start,
                origin: meta(record, "data_origin").unwrap_or_default(),
                date,
                value,
                id: meta(record, "id"),
            });
        }
    }
    // A night has its end and its length; it counts for the day it ends on.
    for record in list("sleep") {
        let end = millis(record.get("session_end_time"));
        let seconds = record.get("duration_seconds").and_then(Value::as_f64);
        let (Some(end), Some(seconds)) = (end, seconds) else {
            continue;
        };
        if !(0.0..=172_800.0).contains(&seconds) {
            continue;
        }
        let Some(date) = date_of(end, zone) else {
            continue;
        };
        batch.records.push(Record {
            kind: watch::SLEEP,
            start_ms: end - (seconds * 1000.0) as i64,
            origin: meta(record, "data_origin").unwrap_or_default(),
            date,
            value: seconds / 60.0,
            id: meta(record, "id"),
        });
    }
    for record in list("exercise") {
        let start = millis(record.get("start_time"));
        let end = millis(record.get("end_time"));
        let (Some(start), Some(end)) = (start, end) else {
            continue;
        };
        let Some(date) = date_of(start, zone) else {
            continue;
        };
        let kind = record.get("type").map(|t| match t {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        });
        batch.sessions.push((
            start,
            WatchSession {
                date,
                kind: session_name(&kind.unwrap_or_default()),
                minutes: ((end - start).clamp(0, 172_800_000) / 60_000) as u32,
            },
        ));
    }
    for gone in list("deleted") {
        if let Some(id) = gone.get("id").and_then(Value::as_str) {
            batch.deleted.push(id.chars().take(200).collect());
        }
    }
    if batch.records.len() + batch.sessions.len() + batch.deleted.len() > MAX_RECORDS {
        return Err("The delivery holds more records than a phone sends.".into());
    }
    Ok(batch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone() -> TimeZone {
        TimeZone::get("Europe/Amsterdam").unwrap()
    }

    #[test]
    fn reads_the_kinds_it_keeps_and_passes_over_the_rest() {
        let batch = read(
            br#"{"timestamp": "2026-12-07T09:00:00+01:00", "app_version": "1.9.30", "timezone": "Europe/Amsterdam",
                "steps": [{"count": 812, "start_time": "2026-12-07T08:00:00+01:00", "end_time": "2026-12-07T08:10:00+01:00",
                           "metadata": {"data_origin": "com.sec.android.app.shealth", "id": "a1"}}],
                "sleep": [{"session_end_time": "2026-12-07T07:10:00+01:00", "duration_seconds": 25200, "stages": []}],
                "weight": [{"kilograms": 103.4, "time": "2026-12-07T07:20:00+01:00"}, {"kilograms": 3.0, "time": "2026-12-07T07:21:00+01:00"}],
                "body_fat": [{"percentage": 24.1, "time": "2026-12-07T07:20:00+01:00"}],
                "basal_metabolic_rate": [{"watts": 96.85, "time": "2026-12-07T07:20:00+01:00"}],
                "heart_rate": [{"bpm": 61, "time": "2026-12-07T07:20:00+01:00"}],
                "exercise": [{"type": "EXERCISE_TYPE_STRENGTH_TRAINING", "start_time": "2026-12-06T18:00:00+01:00",
                              "end_time": "2026-12-06T19:05:00+01:00", "duration_seconds": 3900}],
                "deleted": [{"type": "steps", "id": "gone"}]}"#,
            &zone(),
        )
        .unwrap();
        let of = |kind: &str| -> Vec<&Record> {
            batch.records.iter().filter(|r| r.kind == kind).collect()
        };
        assert_eq!(of(watch::STEPS)[0].origin, "com.sec.android.app.shealth");
        assert_eq!(of(watch::STEPS)[0].id.as_deref(), Some("a1"));
        assert_eq!(of(watch::SLEEP)[0].value, 420.0);
        assert_eq!(of(watch::SLEEP)[0].date, "2026-12-07");
        // The 3 kg is a mistake, not a weight.
        assert_eq!(of(watch::WEIGHT).len(), 1);
        assert_eq!(of(watch::BODY_FAT)[0].value, 24.1);
        assert_eq!(of(watch::BASAL)[0].value.round(), 2000.0);
        assert_eq!(batch.records.len(), 5);
        assert_eq!(batch.sessions[0].1.kind, "Strength training");
        assert_eq!(batch.sessions[0].1.minutes, 65);
        assert_eq!(batch.deleted, ["gone"]);
    }

    #[test]
    fn a_late_night_counts_for_the_local_day() {
        // 23:30 UTC on the 6th is 00:30 on the 7th in Amsterdam.
        let batch = read(
            br#"{"steps": [{"count": 40, "start_time": "2026-12-06T23:30:00Z", "end_time": "2026-12-06T23:40:00Z"}]}"#,
            &zone(),
        )
        .unwrap();
        assert_eq!(batch.records[0].date, "2026-12-07");
    }

    #[test]
    fn only_json_from_the_phone_reads() {
        assert!(read(b"hello", &zone()).is_err());
        assert!(read(b"[1, 2]", &zone()).is_err());
        assert!(read(b"{}", &zone()).unwrap().records.is_empty());
    }
}
