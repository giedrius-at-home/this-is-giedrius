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
    todo!()
}

/// For each hour of the week, the whole hours of `range` that fall on it:
/// the hours that start at `range.from`, `range.from + 3600`, … before
/// `range.to`, each counted at the hour of the week of its start. A week
/// counts every hour once, except the week of the October change, which
/// counts hour 146 twice, and the week of the March change, which counts it
/// not at all. A range whose ends are not whole hours of UTC, or whose end
/// is before its start, is [`Error::Invalid`].
pub fn hours_of_week(range: TimeRange) -> Result<Vec<u64>, Error> {
    todo!()
}
