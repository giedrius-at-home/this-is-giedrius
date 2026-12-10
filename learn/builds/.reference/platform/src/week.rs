//! Milestone 4, first part: the hour of the week, the one function training
//! and serving share.
//!
//! If the server computed the hour another way than the training job, it
//! would answer with another hour's average and nothing would report an
//! error: training-serving skew (the serving lesson). So both call this.
//!
//! The hour is Amsterdam's: Monday 00:00 to 01:00 is hour 0, Sunday 23:00
//! to 24:00 hour 167. Amsterdam is UTC + 1, and UTC + 2 in summer time,
//! which by Directive 2000/84/EC begins at 01:00 UTC on the last Sunday of
//! March and ends at 01:00 UTC on the last Sunday of October. On the day it
//! begins, the local hour 02:00 does not happen; on the day it ends, it
//! happens twice. The rule is right from 1996 on; do not ask it about
//! earlier years.

use crate::error::Error;
use crate::record::{HOUR_S, HOURS_OF_WEEK, TimeRange};

/// The hour of the week in Amsterdam, 0 to 167 with Monday 00:00 as 0, of
/// an instant given as seconds since 1970-01-01 00:00 UTC.
/// 2026-12-14T07:00:00Z is Monday 08:00 in Amsterdam, hour 8;
/// 2026-03-29T00:30:00Z is hour 145 and 01:30:00Z hour 147.
pub fn hour_of_week(utc: i64) -> u8 {
    let offset = if summer_time(utc) { 7200 } else { 3600 };
    let local = utc + offset;
    let day = local.div_euclid(86_400);
    // 1970-01-01 was a Thursday: day 0 is weekday 3 counting Monday as 0.
    let weekday = (day + 3).rem_euclid(7);
    (weekday * 24 + local.rem_euclid(86_400) / 3600) as u8
}

/// For each hour of the week, the whole hours of `range` that fall on it:
/// the hours that start at `range.from`, `range.from + 3600`, … before
/// `range.to`, each counted at the hour of the week of its start. A week
/// counts every hour once, except the week of the October change, which
/// counts hour 146 twice, and the week of the March change, which counts it
/// not at all. A range whose ends are not whole hours of UTC, or whose end
/// is before its start, is [`Error::Invalid`].
pub fn hours_of_week(range: TimeRange) -> Result<Vec<u64>, Error> {
    if range.from.rem_euclid(HOUR_S) != 0
        || range.to.rem_euclid(HOUR_S) != 0
        || range.to < range.from
    {
        return Err(Error::Invalid(format!(
            "the range {}..{} is not whole hours",
            range.from, range.to
        )));
    }
    let mut hours = vec![0; usize::from(HOURS_OF_WEEK)];
    let mut t = range.from;
    while t < range.to {
        hours[usize::from(hour_of_week(t))] += 1;
        t += HOUR_S;
    }
    Ok(hours)
}

/// Whether EU summer time holds at `utc`.
fn summer_time(utc: i64) -> bool {
    let year = year_of_day(utc.div_euclid(86_400));
    let start = last_sunday(year, 3) * 86_400 + 3600;
    let end = last_sunday(year, 10) * 86_400 + 3600;
    (start..end).contains(&utc)
}

/// Days since 1970-01-01 of a date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The year of a day since 1970-01-01.
fn year_of_day(day: i64) -> i64 {
    // A first guess from the mean year, then step to the right one.
    let mut year = 1970 + day.div_euclid(365);
    while days_from_civil(year, 1, 1) > day {
        year -= 1;
    }
    while days_from_civil(year + 1, 1, 1) <= day {
        year += 1;
    }
    year
}

/// The day, since 1970-01-01, of the last Sunday of `month` (March or
/// October: both have 31 days).
fn last_sunday(year: i64, month: i64) -> i64 {
    let last = days_from_civil(year, month, 31);
    // Weekday with Monday as 0: day 0 was a Thursday, 3.
    let weekday = (last + 3).rem_euclid(7);
    last - (weekday + 1) % 7
}
