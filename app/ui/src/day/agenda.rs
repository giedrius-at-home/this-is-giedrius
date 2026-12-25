//! A day laid out: the calendar's entries that fall on it, in order, with
//! the free time between them. Pure: times come in already on this
//! device's clock.

use calendar_types::Entry;

use crate::dates::shift_day;

const DAY: u32 = 24 * 60;
/// Free time is looked for between these minutes of the day.
const WAKING: (u32, u32) = (8 * 60, 22 * 60);
/// Free time shorter than this is not worth a line.
const SHORTEST_FREE: u32 = 30;

/// A timed entry's part of one day, in minutes since midnight.
#[derive(Clone, Debug, PartialEq)]
pub struct Timed {
    pub entry: Entry,
    pub from: u32,
    /// Never before `from`; [`DAY`] when it goes on past midnight.
    pub to: u32,
    pub since_before: bool,
    pub goes_on: bool,
}

/// A line of the day's schedule.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Entry(Timed),
    Free { from: u32, to: u32 },
}

/// One day of the calendar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agenda {
    pub all_day: Vec<Entry>,
    /// By start, then end.
    pub timed: Vec<Timed>,
}

/// `YYYY-MM-DDTHH:MM` as its day and minutes.
fn split(moment: &str) -> Option<(&str, u32)> {
    let hours: u32 = moment.get(11..13)?.parse().ok()?;
    let minutes: u32 = moment.get(14..16)?.parse().ok()?;
    Some((moment.get(..10)?, hours * 60 + minutes))
}

/// When a timed entry starts and ends on this device's clock, as `local`
/// tells it; `None` for an all-day one or times that cannot be read.
fn times(entry: &Entry, local: &impl Fn(&str) -> String) -> Option<(String, String)> {
    if entry.all_day {
        return None;
    }
    let start = local(entry.starts_at.as_deref()?);
    let end = local(entry.ends_at.as_deref()?);
    split(&start)?;
    split(&end)?;
    Some((start, end))
}

/// The day an entry starts on, on this device's clock.
pub fn starts_on(entry: &Entry, local: &impl Fn(&str) -> String) -> String {
    times(entry, local).map_or_else(
        || entry.first_day.clone(),
        |(start, _)| start.get(..10).unwrap_or(&entry.first_day).to_owned(),
    )
}

impl Agenda {
    /// What of `entries` falls on `day`.
    pub fn on(day: &str, entries: &[Entry], local: impl Fn(&str) -> String) -> Self {
        let mut agenda = Self::default();
        for entry in entries.iter().filter(|e| !e.removed) {
            let Some((start, end)) = times(entry, &local) else {
                if entry.first_day.as_str() <= day && day <= entry.last_day.as_str() {
                    agenda.all_day.push(entry.clone());
                }
                continue;
            };
            let (Some((first, from)), Some((last, to))) = (split(&start), split(&end)) else {
                continue;
            };
            // One that ends at midnight is not on the day that begins then.
            let over = last < day || (last == day && to == 0 && first < day);
            if first > day || over {
                continue;
            }
            let from = if first < day { 0 } else { from };
            agenda.timed.push(Timed {
                entry: entry.clone(),
                from,
                to: if last > day { DAY } else { to.max(from) },
                since_before: first < day,
                goes_on: last > day && !(to == 0 && last == shift_day(day, 1)),
            });
        }
        agenda.timed.sort_by_key(|t| (t.from, t.to));
        agenda
    }

    pub fn count(&self) -> usize {
        self.all_day.len() + self.timed.len()
    }

    /// The timed entries with the free time of the waking day between
    /// them; `now` (today only) leaves out the free time already gone.
    pub fn lines(&self, now: Option<u32>) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut free_from = WAKING.0.max(now.unwrap_or(0));
        let gap = |lines: &mut Vec<Line>, from: u32, to: u32| {
            let to = to.min(WAKING.1);
            if to >= from + SHORTEST_FREE {
                lines.push(Line::Free { from, to });
            }
        };
        for timed in &self.timed {
            gap(&mut lines, free_from, timed.from);
            free_from = free_from.max(timed.to);
            lines.push(Line::Entry(timed.clone()));
        }
        gap(&mut lines, free_from, WAKING.1);
        lines
    }
}

/// `HH:MM` of minutes since midnight.
pub fn clock(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

/// "45 min", "2 h", "2 h 30 min".
pub fn length(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// The week of `day`, Monday first.
pub fn week_of(day: &str) -> Vec<String> {
    let label = crate::dates::day_label(day);
    let back = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
        .iter()
        .position(|d| label.starts_with(d))
        .unwrap_or(0) as i64;
    (0..7).map(|i| shift_day(day, i - back)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use calendar_types::Origin;

    fn entry(title: &str, starts: &str, ends: &str) -> Entry {
        let all_day = starts.len() == 10;
        Entry {
            id: title.into(),
            calendar_id: "work".into(),
            google_id: None,
            title: title.into(),
            location: String::new(),
            all_day,
            first_day: starts[..10].into(),
            last_day: ends[..10].into(),
            starts_at: (!all_day).then(|| starts.into()),
            ends_at: (!all_day).then(|| ends.into()),
            repeating: false,
            origin: Origin::Google,
            plain: false,
            removed: false,
        }
    }

    fn on(day: &str, entries: &[Entry]) -> Agenda {
        Agenda::on(day, entries, |at| at[..16].to_owned())
    }

    fn free(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .filter_map(|l| match l {
                Line::Free { from, to } => Some(format!("{}-{}", clock(*from), clock(*to))),
                Line::Entry(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_day_has_its_trip_and_its_meetings_in_order() {
        let entries = [
            entry("Trip", "2026-12-22", "2027-01-10"),
            entry("Dinner", "2026-12-25T20:00", "2026-12-25T23:00"),
            entry("Haircut", "2026-12-25T10:00", "2026-12-25T10:45"),
            entry("Tomorrow", "2026-12-26T10:00", "2026-12-26T11:00"),
        ];
        let day = on("2026-12-25", &entries);
        assert_eq!(day.all_day[0].title, "Trip");
        let titles: Vec<_> = day.timed.iter().map(|t| t.entry.title.as_str()).collect();
        assert_eq!(titles, ["Haircut", "Dinner"]);
        assert_eq!(free(&day.lines(None)), ["08:00-10:00", "10:45-20:00"]);
        assert_eq!(free(&day.lines(Some(12 * 60))), ["12:00-20:00"]);
        assert_eq!(free(&day.lines(Some(19 * 60 + 45))), Vec::<String>::new());
    }

    #[test]
    fn one_inside_another_frees_nothing() {
        let entries = [
            entry("Work", "2026-12-25T09:00", "2026-12-25T17:00"),
            entry("Call", "2026-12-25T11:00", "2026-12-25T11:30"),
        ];
        let lines = on("2026-12-25", &entries).lines(None);
        assert_eq!(free(&lines), ["08:00-09:00", "17:00-22:00"]);
    }

    #[test]
    fn a_night_train_is_on_both_days_and_midnight_ends_a_day() {
        let entries = [
            entry("Train", "2026-12-24T22:00", "2026-12-25T07:30"),
            entry("Party", "2026-12-25T21:00", "2026-12-26T00:00"),
        ];
        let first = on("2026-12-24", &entries);
        assert!(first.timed[0].goes_on && !first.timed[0].since_before);
        let second = on("2026-12-25", &entries);
        assert_eq!((second.timed[0].from, second.timed[0].to), (0, 450));
        assert!(second.timed[0].since_before);
        assert!(!second.timed[1].goes_on);
        assert_eq!(on("2026-12-26", &entries).count(), 0);
    }

    #[test]
    fn the_day_is_the_one_on_this_clock() {
        // A calendar in another zone: here it is already the next day.
        let abroad = entry("Call", "2026-12-24T19:00", "2026-12-24T20:00");
        let local = |at: &str| at.replace("24T19", "25T01").replace("24T20", "25T02");
        assert_eq!(starts_on(&abroad, &local), "2026-12-25");
        let entries = [abroad];
        assert_eq!(Agenda::on("2026-12-24", &entries, local).count(), 0);
        assert_eq!(Agenda::on("2026-12-25", &entries, local).timed[0].from, 60);
    }

    #[test]
    fn a_removed_entry_is_not_shown() {
        let mut gone = entry("Gone", "2026-12-25", "2026-12-25");
        gone.removed = true;
        assert_eq!(on("2026-12-25", &[gone]).count(), 0);
    }

    #[test]
    fn a_week_starts_on_monday() {
        let week = week_of("2026-12-25");
        assert_eq!(
            (week[0].as_str(), week[6].as_str()),
            ("2026-12-21", "2026-12-27")
        );
        assert_eq!(week_of("2026-12-27")[0], "2026-12-21");
    }

    #[test]
    fn lengths_are_said_shortly() {
        assert_eq!(length(45), "45 min");
        assert_eq!(length(120), "2 h");
        assert_eq!(length(150), "2 h 30 min");
    }
}
