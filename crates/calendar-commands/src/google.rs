//! Google Calendar API v3's JSON answers, parsed into the calendar types.
//! Only a title, times and a location are read; the description and the
//! guests are not even named in the structs below.

use calendar_types::Read;
use jiff::{ToSpan, civil::Date};
use serde::Deserialize;

/// One calendar of the owner's calendar list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedCalendar {
    pub id: String,
    pub name: String,
    pub primary: bool,
    pub owned: bool,
}

/// One page of events, and the token of the next page when there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub read: Vec<Read>,
    pub next: Option<String>,
}

#[derive(Deserialize)]
struct CalendarList {
    #[serde(default)]
    items: Vec<CalendarItem>,
}

#[derive(Deserialize)]
struct CalendarItem {
    id: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    primary: bool,
    #[serde(default, rename = "accessRole")]
    access_role: String,
}

#[derive(Deserialize)]
struct Events {
    #[serde(default)]
    items: Vec<Item>,
    #[serde(default, rename = "nextPageToken")]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
    #[serde(default)]
    status: String,
    summary: Option<String>,
    location: Option<String>,
    #[serde(rename = "recurringEventId")]
    recurring_event_id: Option<String>,
    start: Option<When>,
    end: Option<When>,
}

#[derive(Deserialize)]
struct When {
    date: Option<String>,
    #[serde(rename = "dateTime")]
    date_time: Option<String>,
}

/// Reads a calendarList.list answer.
pub fn parse_calendars(json: &str) -> Result<Vec<ListedCalendar>, String> {
    let list: CalendarList =
        serde_json::from_str(json).map_err(|e| format!("calendar list: {e}"))?;
    Ok(list
        .items
        .into_iter()
        .map(|c| ListedCalendar {
            id: c.id,
            name: c.summary,
            primary: c.primary,
            owned: c.access_role == "owner",
        })
        .collect())
}

/// Reads an events.list answer; cancelled events are left out, even those
/// Google sends without times. A non-cancelled event with unusable times
/// fails the whole page with an `Err` that names the event id: skipping it
/// would look like a deletion to the store.
pub fn parse_events(json: &str) -> Result<Page, String> {
    let events: Events = serde_json::from_str(json).map_err(|e| format!("events: {e}"))?;
    let mut read = Vec::new();
    for item in events.items {
        if item.status == "cancelled" {
            continue;
        }
        read.push(to_read(item)?);
    }
    Ok(Page { read, next: events.next_page_token })
}

fn to_read(item: Item) -> Result<Read, String> {
    let bad = |what: &str| format!("event {}: {what}", item.id);
    let (Some(start), Some(end)) = (&item.start, &item.end) else {
        return Err(bad("no start or end"));
    };
    let (all_day, first_day, last_day, starts_at, ends_at) = match (
        &start.date,
        &end.date,
        &start.date_time,
        &end.date_time,
    ) {
        (Some(start), Some(end), _, _) => {
            start.parse::<Date>().map_err(|_| bad("bad start date"))?;
            let end: Date = end.parse().map_err(|_| bad("bad end date"))?;
            let last = end.checked_sub(1.day()).map_err(|_| bad("bad end date"))?;
            (true, start.clone(), last.to_string(), None, None)
        }
        (_, _, Some(start), Some(end)) => {
            let first = day_of(start).ok_or_else(|| bad("bad start time"))?;
            let mut last = day_of(end).ok_or_else(|| bad("bad end time"))?;
            if last.as_str() > first.as_str() && end.get(11..19) == Some("00:00:00") {
                let day: Date = last.parse().map_err(|_| bad("bad end time"))?;
                last = day.checked_sub(1.day()).map_err(|_| bad("bad end time"))?.to_string();
            }
            (false, first, last, Some(start.clone()), Some(end.clone()))
        }
        _ => return Err(bad("no start or end")),
    };
    Ok(Read {
        google_id: item.id,
        title: item.summary.filter(|s| !s.is_empty()).unwrap_or_else(|| "(No title)".into()),
        location: item.location.unwrap_or_default(),
        all_day,
        first_day,
        last_day,
        starts_at,
        ends_at,
        repeating: item.recurring_event_id.is_some(),
    })
}

/// The date part of an RFC 3339 time, as written.
fn day_of(time: &str) -> Option<String> {
    let day = time.get(..10)?;
    day.parse::<Date>().ok()?;
    Some(day.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALENDARS: &str = include_str!("fixtures/calendar_list.json");
    const EVENTS: &str = include_str!("fixtures/events_page.json");

    fn read(id: &str) -> calendar_types::Read {
        parse_events(EVENTS).unwrap().read.into_iter().find(|r| r.google_id == id).unwrap()
    }

    #[test]
    fn calendars() {
        let got = parse_calendars(CALENDARS).unwrap();
        let flags: Vec<_> = got.iter().map(|c| (c.primary, c.owned)).collect();
        assert_eq!(flags, vec![(true, true), (false, true), (false, false)]);
        assert_eq!(got[0].id, "owner@example.test");
        assert_eq!(got[1].name, "Side projects");
    }

    #[test]
    fn an_all_day_entry_ends_the_day_before_googles_end() {
        let r = read("allday1");
        assert!(r.all_day);
        assert_eq!((r.first_day.as_str(), r.last_day.as_str()), ("2026-12-22", "2027-01-10"));
        assert_eq!((r.starts_at, r.ends_at), (None, None));
        assert!(!r.repeating);
    }

    #[test]
    fn a_timed_entry_keeps_its_offset() {
        let r = read("timed1");
        assert!(!r.all_day);
        assert_eq!((r.first_day.as_str(), r.last_day.as_str()), ("2026-12-13", "2026-12-13"));
        assert_eq!(r.starts_at.as_deref(), Some("2026-12-13T20:00:00+01:00"));
        assert_eq!(r.ends_at.as_deref(), Some("2026-12-13T23:00:00+01:00"));
        assert_eq!(r.location, "Example Street 1");
    }

    #[test]
    fn over_midnight_is_two_days_and_to_midnight_is_one() {
        let over = read("over1");
        assert_eq!((over.first_day.as_str(), over.last_day.as_str()), ("2026-12-13", "2026-12-14"));
        let to = read("tomid1");
        assert_eq!((to.first_day.as_str(), to.last_day.as_str()), ("2026-12-13", "2026-12-13"));
    }

    #[test]
    fn cancelled_is_left_out_and_an_occurrence_repeats() {
        let page = parse_events(EVENTS).unwrap();
        assert!(page.read.iter().all(|r| r.google_id != "gone1"));
        assert_eq!(page.read.len(), 6);
        assert!(read("rep1_20261216").repeating);
    }

    #[test]
    fn no_title_and_no_location() {
        let r = read("bare1");
        assert_eq!(r.title, "(No title)");
        assert_eq!(r.location, "");
    }

    #[test]
    fn the_next_page() {
        assert_eq!(parse_events(EVENTS).unwrap().next.as_deref(), Some("abc"));
        assert_eq!(parse_events(r#"{"items": []}"#).unwrap().next, None);
    }

    #[test]
    fn a_cancelled_event_without_times_is_left_out() {
        let json = r#"{"items": [{"id": "c1", "status": "cancelled", "recurringEventId": "r"}]}"#;
        assert!(parse_events(json).unwrap().read.is_empty());
    }

    #[test]
    fn unusable_times_fail_the_page_naming_the_event() {
        let none = r#"{"items": [{"id": "x1", "status": "confirmed"}]}"#;
        assert!(parse_events(none).unwrap_err().contains("x1"));
        let bad_end = r#"{"items": [{"id": "x2", "start": {"date": "2026-12-22"}, "end": {"date": "nope"}}]}"#;
        assert!(parse_events(bad_end).unwrap_err().contains("x2"));
        let bad_start = r#"{"items": [{"id": "x3", "start": {"date": "nope"}, "end": {"date": "2026-12-23"}}]}"#;
        assert!(parse_events(bad_start).unwrap_err().contains("x3"));
        let bad_offset = r#"{"items": [{"id": "x4", "start": {"dateTime": "garbage"}, "end": {"dateTime": "2026-12-13T23:00:00+01:00"}}]}"#;
        assert!(parse_events(bad_offset).unwrap_err().contains("x4"));
    }

    #[test]
    fn not_json_is_an_error() {
        assert!(parse_calendars("nope").is_err());
        assert!(parse_events("nope").is_err());
    }
}
