//! What the phone sends by itself: the HC Webhook app
//! (github.com/mcnaveen/health-connect-webhook) reads Health Connect, where
//! Samsung Health puts the watch's data, and posts what is new as JSON.
//! This reads that body into records for [`crate::watch::store`].
//!
//! The body is one object with an array per kind of data (`steps`,
//! `sleep`, `weight`…), each record with ISO-8601 times and, when the app
//! sends raw records, a `metadata` object naming the writing app and
//! Health Connect's id. Kinds this does not keep (heart rate samples,
//! nutrition) are passed over. An exercise session's type comes as Health
//! Connect's number ("79"), named here ([`EXERCISE_TYPES`]); a record that does not read is skipped, not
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

/// Health Connect's exercise types by number (`ExerciseSessionRecord`'s
/// `EXERCISE_TYPE_…` constants): the phone sends the number, not the name.
pub const EXERCISE_TYPES: [(u32, &str); 61] = [
    (0, "OTHER_WORKOUT"),
    (2, "BADMINTON"),
    (4, "BASEBALL"),
    (5, "BASKETBALL"),
    (8, "BIKING"),
    (9, "BIKING_STATIONARY"),
    (10, "BOOT_CAMP"),
    (11, "BOXING"),
    (13, "CALISTHENICS"),
    (14, "CRICKET"),
    (16, "DANCING"),
    (25, "ELLIPTICAL"),
    (26, "EXERCISE_CLASS"),
    (27, "FENCING"),
    (28, "FOOTBALL_AMERICAN"),
    (29, "FOOTBALL_AUSTRALIAN"),
    (31, "FRISBEE_DISC"),
    (32, "GOLF"),
    (33, "GUIDED_BREATHING"),
    (34, "GYMNASTICS"),
    (35, "HANDBALL"),
    (36, "HIGH_INTENSITY_INTERVAL_TRAINING"),
    (37, "HIKING"),
    (38, "ICE_HOCKEY"),
    (39, "ICE_SKATING"),
    (44, "MARTIAL_ARTS"),
    (46, "PADDLING"),
    (47, "PARAGLIDING"),
    (48, "PILATES"),
    (50, "RACQUETBALL"),
    (51, "ROCK_CLIMBING"),
    (52, "ROLLER_HOCKEY"),
    (53, "ROWING"),
    (54, "ROWING_MACHINE"),
    (55, "RUGBY"),
    (56, "RUNNING"),
    (57, "RUNNING_TREADMILL"),
    (58, "SAILING"),
    (59, "SCUBA_DIVING"),
    (60, "SKATING"),
    (61, "SKIING"),
    (62, "SNOWBOARDING"),
    (63, "SNOWSHOEING"),
    (64, "SOCCER"),
    (65, "SOFTBALL"),
    (66, "SQUASH"),
    (68, "STAIR_CLIMBING"),
    (69, "STAIR_CLIMBING_MACHINE"),
    (70, "STRENGTH_TRAINING"),
    (71, "STRETCHING"),
    (72, "SURFING"),
    (73, "SWIMMING_OPEN_WATER"),
    (74, "SWIMMING_POOL"),
    (75, "TABLE_TENNIS"),
    (76, "TENNIS"),
    (78, "VOLLEYBALL"),
    (79, "WALKING"),
    (80, "WATER_POLO"),
    (81, "WEIGHTLIFTING"),
    (82, "WHEELCHAIR"),
    (83, "YOGA"),
];

/// "EXERCISE_TYPE_STRENGTH_TRAINING" → "Strength training", and the same
/// from its number ("70"); a number Health Connect has no name for stays
/// "Exercise (type 12)".
pub fn session_name(kind: &str) -> String {
    let kind = kind.trim();
    if kind.is_empty() {
        return "Exercise".into();
    }
    let named = match kind.parse::<u32>() {
        Ok(number) => match EXERCISE_TYPES.iter().find(|(n, _)| *n == number) {
            Some((0, _)) => return "Workout".into(),
            Some((_, name)) => name,
            None => return format!("Exercise (type {kind})"),
        },
        Err(_) if kind.chars().all(|c| c.is_ascii_digit()) => {
            return "Exercise".into();
        }
        Err(_) => kind,
    };
    let words = named
        .trim_start_matches("EXERCISE_TYPE_")
        .replace('_', " ")
        .to_lowercase();
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).take(60).collect(),
        None => "Exercise".into(),
    }
}

/// The stage of a night a record names ("DEEP", "STAGE_TYPE_REM", or
/// Health Connect's number for it); `None` for the ones not kept apart
/// (plain "sleeping", unknown, out of bed).
fn stage_kind(stage: &Value) -> Option<&'static str> {
    let name = match stage {
        Value::String(s) => s.to_lowercase(),
        other => other.to_string(),
    };
    Some(match name.as_str() {
        "5" => watch::DEEP,
        "6" => watch::REM,
        "4" => watch::LIGHT,
        "1" | "7" => watch::AWAKE,
        name if name.contains("deep") => watch::DEEP,
        name if name.contains("rem") => watch::REM,
        name if name.contains("light") => watch::LIGHT,
        name if name.contains("awake") => watch::AWAKE,
        _ => return None,
    })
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
    let kinds: [(&str, &str, &'static str, f64); 11] = [
        ("steps", "count", watch::STEPS, 1.0),
        ("active_calories", "calories", watch::ACTIVE, 1.0),
        ("total_calories", "calories", watch::TOTAL, 1.0),
        ("distance", "meters", watch::DISTANCE, 1.0),
        ("heart_rate_variability", "rmssd_millis", watch::HRV, 1.0),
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
        let start_ms = end - (seconds * 1000.0) as i64;
        let origin = meta(record, "data_origin").unwrap_or_default();
        let id = meta(record, "id");
        // The night's minutes in each stage, as a record of the night's
        // own start: the same night sent again replaces them.
        let stages = record
            .get("stages")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        for kind in [watch::DEEP, watch::REM, watch::LIGHT, watch::AWAKE] {
            let minutes: f64 = stages
                .iter()
                .filter(|s| s.get("stage").and_then(stage_kind) == Some(kind))
                .filter_map(|s| s.get("duration_seconds").and_then(Value::as_f64))
                .filter(|seconds| (0.0..=172_800.0).contains(seconds))
                .sum::<f64>()
                / 60.0;
            if minutes > 0.0 {
                batch.records.push(Record {
                    kind,
                    start_ms,
                    origin: origin.clone(),
                    date: date.clone(),
                    value: minutes.min(2880.0),
                    id: id.as_ref().map(|id| format!("{id}#{kind}")),
                });
            }
        }
        batch.records.push(Record {
            kind: watch::SLEEP,
            start_ms,
            origin,
            date,
            value: seconds / 60.0,
            id,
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
        let pulse = |field: &str| {
            record
                .get(field)
                .and_then(Value::as_f64)
                .filter(|bpm| (25.0..=250.0).contains(bpm))
                .map(|bpm| bpm.round() as u32)
        };
        batch.sessions.push((
            start,
            WatchSession {
                date,
                kind: session_name(&kind.unwrap_or_default()),
                minutes: ((end - start).clamp(0, 172_800_000) / 60_000) as u32,
                distance_km: record
                    .get("distance_meters")
                    .and_then(Value::as_f64)
                    .filter(|m| (0.0..=1_000_000.0).contains(m))
                    .map(|m| m / 1000.0),
                avg_hr: pulse("avg_heart_rate_bpm"),
                max_hr: pulse("max_heart_rate_bpm"),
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
    fn a_session_is_named_from_its_number() {
        assert_eq!(session_name("79"), "Walking");
        assert_eq!(session_name("8"), "Biking");
        assert_eq!(session_name("70"), "Strength training");
        assert_eq!(session_name("36"), "High intensity interval training");
        assert_eq!(session_name("0"), "Workout");
        assert_eq!(session_name("EXERCISE_TYPE_RUNNING"), "Running");
        // Not one of Health Connect's.
        assert_eq!(session_name("12"), "Exercise (type 12)");
        assert_eq!(session_name(""), "Exercise");
    }

    #[test]
    fn a_night_brings_its_stages_and_a_session_its_distance_and_pulse() {
        let batch = read(
            br#"{"sleep": [{"session_end_time": "2026-12-07T07:00:00+01:00", "duration_seconds": 25200,
                    "metadata": {"data_origin": "shealth", "id": "n1"},
                    "stages": [
                      {"stage": "DEEP", "start_time": "2026-12-07T00:30:00+01:00", "end_time": "2026-12-07T01:30:00+01:00", "duration_seconds": 3600},
                      {"stage": "STAGE_TYPE_REM", "duration_seconds": 5400},
                      {"stage": "light", "duration_seconds": 12600},
                      {"stage": "Deep", "duration_seconds": 1800},
                      {"stage": 1, "duration_seconds": 600},
                      {"stage": "SLEEPING", "duration_seconds": 1200}]}],
                "distance": [{"meters": 5230.5, "start_time": "2026-12-07T08:00:00+01:00", "end_time": "2026-12-07T09:00:00+01:00"}],
                "heart_rate_variability": [{"rmssd_millis": 48.0, "time": "2026-12-07T03:00:00+01:00"}],
                "total_calories": [{"calories": 2890, "start_time": "2026-12-07T00:00:00+01:00", "end_time": "2026-12-07T23:59:00+01:00"}],
                "exercise": [{"type": "56", "start_time": "2026-12-07T18:00:00+01:00", "end_time": "2026-12-07T18:42:00+01:00",
                              "distance_meters": 7100, "avg_heart_rate_bpm": 152, "max_heart_rate_bpm": 900}]}"#,
            &zone(),
        )
        .unwrap();
        let of = |kind: &str| -> Vec<&Record> {
            batch.records.iter().filter(|r| r.kind == kind).collect()
        };
        assert_eq!(of(watch::DEEP)[0].value, 90.0);
        assert_eq!(of(watch::DEEP)[0].id.as_deref(), Some("n1#sleep_deep"));
        assert_eq!(of(watch::REM)[0].value, 90.0);
        assert_eq!(of(watch::LIGHT)[0].value, 210.0);
        assert_eq!(of(watch::AWAKE)[0].value, 10.0);
        // The stages start where the night does, and count for its day.
        assert_eq!(of(watch::DEEP)[0].start_ms, of(watch::SLEEP)[0].start_ms);
        assert_eq!(of(watch::DISTANCE)[0].value, 5230.5);
        assert_eq!(of(watch::HRV)[0].value, 48.0);
        assert_eq!(of(watch::TOTAL)[0].value, 2890.0);
        let run = &batch.sessions[0].1;
        assert_eq!((run.kind.as_str(), run.minutes), ("Running", 42));
        // A pulse of 900 is not a heart's.
        assert_eq!(
            (run.distance_km, run.avg_hr, run.max_hr),
            (Some(7.1), Some(152), None)
        );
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
