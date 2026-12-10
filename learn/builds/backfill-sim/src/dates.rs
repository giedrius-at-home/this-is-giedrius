//! GIVEN: seconds since the Unix epoch as a calendar date. You do not
//! write this module.
//!
//! `squeue` prints times as "year-month-dateThour:minute:second" by
//! default (`SLURM_TIME_FORMAT=standard`, the `squeue` page of 26.11).
//! This prints them so, in UTC: Slurm prints them in the controller's
//! local time. The conversion from a day count to a date is Howard
//! Hinnant's `civil_from_days`.

/// `unix` seconds since 1970-01-01T00:00:00 UTC, as `2026-12-10T09:00:00`.
pub fn iso(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

/// The year, month and day of the day `z` days after 1970-01-01.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates() {
        assert_eq!(iso(0), "1970-01-01T00:00:00");
        // 2026-12-10T09:00:00 UTC, by Python's calendar.timegm.
        assert_eq!(iso(1_796_893_200), "2026-12-10T09:00:00");
        // A leap day.
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00");
        assert_eq!(iso(-1), "1969-12-31T23:59:59");
    }
}
