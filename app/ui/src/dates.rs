//! Calendar days as the apps write them: local `YYYY-MM-DD` text, labelled
//! and shifted without a date library in the browser.

/// "Mon 1 Dec" for `YYYY-MM-DD` (the text itself when it is not a date).
pub fn day_label(date: &str) -> String {
    let parts: Vec<u32> = date.split('-').filter_map(|p| p.parse().ok()).collect();
    let [year, month, day] = parts[..] else {
        return date.to_owned();
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return date.to_owned();
    }
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    format!(
        "{} {day} {}",
        DAYS[weekday(year, month, day)],
        MONTHS[month as usize - 1]
    )
}

/// 0 = Monday (Sakamoto's method).
fn weekday(year: u32, month: u32, day: u32) -> usize {
    const T: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let sunday_zero = (y + y / 4 - y / 100 + y / 400 + T[month as usize - 1] + day) % 7;
    ((sunday_zero + 6) % 7) as usize
}

/// `date` moved by `days` (the same text back when it is not a date).
pub fn shift_day(date: &str, days: i64) -> String {
    let parts: Vec<i64> = date.split('-').filter_map(|p| p.parse().ok()).collect();
    let [y, m, d] = parts[..] else {
        return date.to_owned();
    };
    let (y, m, d) = civil(julian(y, m, d) + days);
    format!("{y:04}-{m:02}-{d:02}")
}

// Days since 1970-01-01 and back (Howard Hinnant's algorithms).
fn julian(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_labelled_and_shifted() {
        assert_eq!(day_label("2026-12-04"), "Fri 4 Dec");
        assert_eq!(day_label("2026-10-11"), "Sun 11 Oct");
        assert_eq!(day_label("soon"), "soon");
        assert_eq!(shift_day("2026-12-01", -1), "2026-11-30");
        assert_eq!(shift_day("2028-02-28", 1), "2028-02-29");
        assert_eq!(shift_day("2026-12-31", 1), "2027-01-01");
    }
}
