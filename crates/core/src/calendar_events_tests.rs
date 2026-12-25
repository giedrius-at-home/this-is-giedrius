//! The planner against the owner's calendars: Activities (Events), Core
//! (Details, primary) and Holidays in Netherlands (Not read), on
//! 2026-12-15. Every test also applies its plan and plans again: a second
//! run straight after the first plans nothing.

use std::collections::HashMap;

use calendar_types::{CalendarInfo, Entry, Origin, Role};
use jiff::civil::{Date, date};
use rust_decimal::Decimal;
use this_is_giedrius_types::gateway::{
    EventDetails, EventLink, Wish, WishKind, WishSource, WishStatus,
};
use this_is_giedrius_types::report::Currency;
use this_is_giedrius_types::report::events::{Became, SameAs};

use super::*;

const ACTIVITIES: &str = "activities";
const CORE: &str = "core";
const HOLIDAYS: &str = "holidays";

fn today() -> Date {
    date(2026, 12, 15)
}

fn entry(id: &str, calendar: &str, title: &str, first: &str, last: &str) -> Entry {
    Entry {
        id: id.into(),
        calendar_id: calendar.into(),
        google_id: Some(format!("g{id}")),
        title: title.into(),
        location: String::new(),
        all_day: true,
        first_day: first.into(),
        last_day: last.into(),
        starts_at: None,
        ends_at: None,
        repeating: false,
        origin: Origin::Google,
        plain: false,
        removed: false,
    }
}

fn timed(id: &str, calendar: &str, title: &str, starts: &str, ends: &str) -> Entry {
    Entry {
        all_day: false,
        starts_at: Some(starts.into()),
        ends_at: Some(ends.into()),
        ..entry(id, calendar, title, &starts[..10], &ends[..10])
    }
}

fn repeating(id: &str, calendar: &str, title: &str, day: &str) -> Entry {
    Entry {
        repeating: true,
        ..entry(id, calendar, title, day, day)
    }
}

fn app_entry(id: &str, title: &str, first: &str, last: &str) -> Entry {
    Entry {
        calendar_id: String::new(),
        google_id: None,
        origin: Origin::App,
        ..entry(id, "", title, first, last)
    }
}

fn entries() -> Vec<Entry> {
    vec![
        entry("1", ACTIVITIES, "In Lithuania", "2026-12-22", "2027-01-10"),
        entry("2", ACTIVITIES, "Luca", "2026-12-20", "2026-12-20"),
        entry("3", ACTIVITIES, "Sanne", "2026-12-27", "2026-12-27"),
        repeating("4", ACTIVITIES, "Fried Chicken", "2026-12-18"),
        repeating("5", ACTIVITIES, "Fried Chicken", "2027-01-18"),
        repeating("6", ACTIVITIES, "Fried Chicken", "2027-03-18"),
        timed(
            "7",
            ACTIVITIES,
            "Udipta's Defence",
            "2026-12-17T14:00:00+01:00",
            "2026-12-17T16:00:00+01:00",
        ),
        timed(
            "8",
            CORE,
            "Flight to Kaunas (FR 938)",
            "2026-12-22T18:15:00+01:00",
            "2026-12-22T21:30:00+02:00",
        ),
        repeating("9", CORE, "Mum's birthday", "2027-01-05"),
        repeating("10", CORE, "Oscar's birthday", "2027-03-02"),
        timed(
            "11",
            ACTIVITIES,
            "Kaunas dinner",
            "2026-12-28T19:00:00+02:00",
            "2026-12-28T22:00:00+02:00",
        ),
        entry("12", ACTIVITIES, "Old trip", "2026-11-20", "2026-11-23"),
    ]
}

fn calendar(id: &str, name: &str, primary: bool, role: Role) -> CalendarInfo {
    CalendarInfo {
        id: id.into(),
        name: name.into(),
        primary,
        owned: true,
        role,
    }
}

fn calendars() -> Vec<CalendarInfo> {
    vec![
        calendar(ACTIVITIES, "Activities", false, Role::Events),
        calendar(CORE, "Core", true, Role::Details),
        calendar(HOLIDAYS, "Holidays in Netherlands", false, Role::NotRead),
    ]
}

fn state<'a>(entries: &'a [Entry], calendars: &'a [CalendarInfo]) -> CalendarState<'a> {
    CalendarState {
        entries,
        calendars,
        synced: true,
        unread: &[],
    }
}

fn amount(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// A planned event wish, the way the tests need one.
fn event_wish(id: &str, name: &str, starts: &str, ends: &str, link: EventLink) -> Wish {
    Wish {
        wish_id: id.into(),
        parent_id: None,
        name: name.into(),
        amount: Decimal::ZERO,
        currency: Currency::eur(),
        due_on: starts.into(),
        source: WishSource::Card,
        saved: Decimal::ZERO,
        saved_month: None,
        status: WishStatus::Planned,
        bought: None,
        kind: WishKind::OneOff,
        must: false,
        event: Some(EventDetails {
            starts_on: starts.into(),
            ends_on: ends.into(),
            link,
            ..EventDetails::default()
        }),
        created_at: "2026-12-01T08:00:00Z".into(),
    }
}

fn plain_wish(id: &str, name: &str, amount_text: &str) -> Wish {
    Wish {
        amount: amount(amount_text),
        event: None,
        due_on: "2027-01-31".into(),
        ..event_wish(id, name, "2027-01-31", "2027-01-31", EventLink::App)
    }
}

fn details(wish: &mut Wish) -> &mut EventDetails {
    wish.event.as_mut().unwrap()
}

/// The wish that holds an entry.
fn holding<'a>(wishes: &'a [Wish], entry_id: &str) -> &'a Wish {
    wishes
        .iter()
        .find(|w| w.event.as_ref().and_then(|e| e.entry_id.as_deref()) == Some(entry_id))
        .unwrap_or_else(|| panic!("no wish holds entry {entry_id}"))
}

fn holding_mut<'a>(wishes: &'a mut [Wish], entry_id: &str) -> &'a mut Wish {
    wishes
        .iter_mut()
        .find(|w| w.event.as_ref().and_then(|e| e.entry_id.as_deref()) == Some(entry_id))
        .unwrap_or_else(|| panic!("no wish holds entry {entry_id}"))
}

fn ids(prefix: &'static str) -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("{prefix}{n}")
    }
}

/// What the calendar backend does with the plan's entry changes; returns
/// the ids its `CreateApp`s got.
fn apply_entries(entries: &mut Vec<Entry>, plan: &Plan) -> HashMap<String, String> {
    let mut made = HashMap::new();
    for change in &plan.entries {
        match change {
            EntryChange::CreateApp {
                wish_id,
                title,
                first_day,
                last_day,
                plain,
            } => {
                let id = format!("app-{}", entries.len() + 1);
                entries.push(Entry {
                    plain: *plain,
                    ..app_entry(&id, title, first_day, last_day)
                });
                made.insert(wish_id.clone(), id);
            }
            EntryChange::UpdateApp {
                entry_id,
                title,
                first_day,
                last_day,
            } => {
                let e = entries.iter_mut().find(|e| &e.id == entry_id).unwrap();
                e.title = title.clone();
                e.first_day = first_day.clone();
                e.last_day = last_day.clone();
                e.removed = false;
            }
            EntryChange::SetPlain { entry_id, plain } => {
                entries
                    .iter_mut()
                    .find(|e| &e.id == entry_id)
                    .unwrap()
                    .plain = *plain;
            }
            EntryChange::RemoveApp { entry_id } => {
                entries
                    .iter_mut()
                    .find(|e| &e.id == entry_id)
                    .unwrap()
                    .removed = true;
            }
        }
    }
    made
}

/// Applies the plan to both sides, checks that planning again changes
/// nothing, and hands back the wishes and entries after it.
fn settle(
    wishes: &[Wish],
    mut entries: Vec<Entry>,
    calendars: &[CalendarInfo],
    synced: bool,
    on: Date,
) -> (Vec<Wish>, Vec<Entry>) {
    let cal = CalendarState {
        entries: &entries,
        calendars,
        synced,
        unread: &[],
    };
    let plan = super::plan(wishes, &cal, on);
    let made = apply_entries(&mut entries, &plan);
    let after = applied(
        wishes,
        &plan,
        &made,
        &mut ids("new-"),
        "2026-12-15T08:00:00Z",
    );
    let cal = CalendarState {
        entries: &entries,
        calendars,
        synced,
        unread: &[],
    };
    let again = super::plan(&after, &cal, on);
    assert!(again.is_empty(), "planned again: {again:?}");
    assert_eq!(
        super::plan(&after, &cal, on),
        again,
        "same inputs, same plan"
    );
    (after, entries)
}

/// The wishes after a first reconcile of the fixture.
fn first_run() -> Vec<Wish> {
    let (entries, calendars) = (entries(), calendars());
    let plan = super::plan(&[], &state(&entries, &calendars), today());
    applied(
        &[],
        &plan,
        &HashMap::new(),
        &mut ids("w"),
        "2026-12-15T08:00:00Z",
    )
}

fn created(plan: &Plan) -> Vec<(&str, bool)> {
    let mut out: Vec<(&str, bool)> = plan
        .events
        .iter()
        .filter_map(|c| match c {
            EventChange::Create {
                entry_id,
                picked_only,
                ..
            } => Some((entry_id.as_str(), *picked_only)),
            _ => None,
        })
        .collect();
    out.sort_by_key(|(id, _)| id.parse::<u32>().unwrap_or(u32::MAX));
    out
}

#[test]
fn what_owns_days() {
    let all = entries();
    let by = |id: &str| all.iter().find(|e| e.id == id).unwrap().clone();
    assert!(owns_days(&by("1")), "all day");
    assert!(!owns_days(&by("4")), "repeating all day");
    assert!(!owns_days(&by("8")), "2 h 15 over two offsets");
    assert!(!owns_days(&by("7")), "two hours");
    let day_long = timed(
        "x",
        ACTIVITIES,
        "Day long",
        "2026-12-22T10:00:00+01:00",
        "2026-12-23T10:00:00+01:00",
    );
    assert!(owns_days(&day_long), "exactly 24 hours");
    let almost = timed(
        "y",
        ACTIVITIES,
        "Almost",
        "2026-12-22T10:00:00+01:00",
        "2026-12-23T09:59:00+01:00",
    );
    assert!(!owns_days(&almost), "23:59 long");
    let unreadable = timed(
        "z",
        ACTIVITIES,
        "Odd",
        "2026-12-22Tnoon",
        "2026-12-22Tlater",
    );
    assert!(
        owns_days(&unreadable),
        "times that do not parse count as all day"
    );
    let long_repeating = Entry {
        repeating: true,
        ..day_long
    };
    assert!(
        !owns_days(&long_repeating),
        "repeating, whatever its length"
    );
}

#[test]
fn a_first_run_makes_the_events_and_nothing_else() {
    let (entries, calendars) = (entries(), calendars());
    let plan = super::plan(&[], &state(&entries, &calendars), today());
    assert_eq!(
        created(&plan),
        vec![
            ("1", false),
            ("2", false),
            ("3", false),
            ("4", true),
            ("5", true),
            ("7", true)
        ]
    );
    assert_eq!(plan.events.len(), 6, "only creates: {:?}", plan.events);
    assert!(plan.entries.is_empty());
    assert!(plan.events.contains(&EventChange::Create {
        entry_id: "1".into(),
        name: "In Lithuania".into(),
        starts_on: "2026-12-22".into(),
        ends_on: "2027-01-10".into(),
        picked_only: false,
    }));
}

#[test]
fn applied_then_planned_again_is_empty() {
    let (entries, calendars) = (entries(), calendars());
    let (after, _) = settle(&[], entries, &calendars, true, today());
    assert_eq!(after.len(), 6);
    let trip = holding(&after, "1");
    assert_eq!(trip.wish_id, "new-1");
    assert_eq!(trip.name, "In Lithuania");
    assert_eq!(trip.amount, Decimal::ZERO);
    assert_eq!(trip.currency, Currency::eur());
    assert_eq!(trip.due_on, "2026-12-22");
    assert_eq!(trip.source, WishSource::Card);
    assert_eq!(trip.status, WishStatus::Planned);
    assert_eq!(trip.kind, WishKind::OneOff);
    assert!(!trip.must);
    assert_eq!(trip.created_at, "2026-12-15T08:00:00Z");
    let event = trip.event.as_ref().unwrap();
    assert_eq!(
        (event.starts_on.as_str(), event.ends_on.as_str()),
        ("2026-12-22", "2027-01-10")
    );
    assert_eq!(event.link, EventLink::Google);
    assert!(event.unpriced);
    assert!(!event.picked_only);
    assert!(holding(&after, "7").event.as_ref().unwrap().picked_only);
}

#[test]
fn a_rename_and_new_dates_follow_google() {
    let wishes = first_run();
    let mut entries = entries();
    entries[0].title = "In Lithuania and Riga".into();
    entries[0].last_day = "2027-01-12".into();
    let calendars = calendars();
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    assert_eq!(
        plan.events,
        vec![EventChange::Follow {
            wish_id: holding(&wishes, "1").wish_id.clone(),
            name: "In Lithuania and Riga".into(),
            starts_on: "2026-12-22".into(),
            ends_on: "2027-01-12".into(),
            picked_only: false,
        }]
    );
    assert!(plan.entries.is_empty());
    let (after, _) = settle(&wishes, entries, &calendars, true, today());
    let trip = holding(&after, "1");
    assert_eq!(trip.name, "In Lithuania and Riga");
    assert_eq!(trip.due_on, "2026-12-22");
    assert_eq!(trip.event.as_ref().unwrap().ends_on, "2027-01-12");
}

#[test]
fn an_event_with_its_own_name_follows_only_the_dates() {
    let mut wishes = first_run();
    let trip = holding_mut(&mut wishes, "1");
    trip.name = "Parents in NL".into();
    details(trip).own_name = true;
    let wish_id = trip.wish_id.clone();
    let calendars = calendars();
    // Only the title differs: nothing to do.
    let entries_now = entries();
    let plan = super::plan(&wishes, &state(&entries_now, &calendars), today());
    assert!(plan.is_empty(), "{plan:?}");
    let mut entries = entries();
    entries[0].title = "In Lithuania and Riga".into();
    entries[0].last_day = "2027-01-12".into();
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    assert_eq!(
        plan.events,
        vec![EventChange::Follow {
            wish_id,
            name: "Parents in NL".into(),
            starts_on: "2026-12-22".into(),
            ends_on: "2027-01-12".into(),
            picked_only: false,
        }]
    );
    let (after, _) = settle(&wishes, entries, &calendars, true, today());
    let trip = holding(&after, "1");
    assert_eq!(trip.name, "Parents in NL");
    let event = trip.event.as_ref().unwrap();
    assert_eq!(event.ends_on, "2027-01-12");
    assert!(event.own_name);
    // Kept after its entry went, its app entry carries the owner's name.
    let mut kept = after.clone();
    let trip = holding_mut(&mut kept, "1");
    trip.amount = amount("400");
    details(trip).unpriced = false;
    details(trip).link = EventLink::Kept;
    let mut gone = self::entries();
    gone[0].removed = true;
    let plan = super::plan(&kept, &state(&gone, &calendars), today());
    assert!(
        plan.entries.iter().any(|c| matches!(
            c,
            EntryChange::CreateApp { title, .. } if title == "Parents in NL"
        )),
        "{plan:?}"
    );
}

#[test]
fn all_day_to_timed_changes_what_it_owns() {
    let wishes = first_run();
    let mut entries = entries();
    entries[1] = timed(
        "2",
        ACTIVITIES,
        "Luca",
        "2026-12-20T20:00:00+01:00",
        "2026-12-20T23:00:00+01:00",
    );
    let calendars = calendars();
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    assert_eq!(
        plan.events,
        vec![EventChange::Follow {
            wish_id: holding(&wishes, "2").wish_id.clone(),
            name: "Luca".into(),
            starts_on: "2026-12-20".into(),
            ends_on: "2026-12-20".into(),
            picked_only: true,
        }]
    );
    let (after, _) = settle(&wishes, entries, &calendars, true, today());
    assert!(holding(&after, "2").event.as_ref().unwrap().picked_only);
}

#[test]
fn a_timed_entry_inside_a_trip_goes_unless_typed_on() {
    // Made by an earlier run, before "In Lithuania" was in the calendar.
    let mut dinner = event_wish(
        "dinner",
        "Kaunas dinner",
        "2026-12-28",
        "2026-12-28",
        EventLink::Google,
    );
    details(&mut dinner).entry_id = Some("11".into());
    details(&mut dinner).unpriced = true;
    details(&mut dinner).picked_only = true;
    let (entries, calendars) = (entries(), calendars());

    let plan = super::plan(
        std::slice::from_ref(&dinner),
        &state(&entries, &calendars),
        today(),
    );
    assert!(plan.events.contains(&EventChange::Delete {
        wish_id: "dinner".into()
    }));
    let (after, _) = settle(
        std::slice::from_ref(&dinner),
        entries.clone(),
        &calendars,
        true,
        today(),
    );
    assert!(after.iter().all(|w| w.wish_id != "dinner"));

    details(&mut dinner).note = "Booked for six".into();
    let plan = super::plan(
        std::slice::from_ref(&dinner),
        &state(&entries, &calendars),
        today(),
    );
    assert!(
        !plan.events.iter().any(|c| matches!(c,
            EventChange::Delete { wish_id } | EventChange::Follow { wish_id, .. }
            | EventChange::MarkRemoved { wish_id } if wish_id == "dinner")),
        "{plan:?}"
    );
    let (after, _) = settle(&[dinner], entries, &calendars, true, today());
    assert!(after.iter().any(|w| w.wish_id == "dinner"));
}

/// What a trip holds is judged by the trip as Google has it now, in the
/// same run that follows or deletes it.
#[test]
fn a_trip_that_changes_takes_or_releases_its_timed_entries_at_once() {
    let calendars = calendars();
    let defence = |w: &[Wish]| holding(w, "7").wish_id.clone();

    // Moved to start a week earlier: it now holds Udipta's Defence.
    let wishes = first_run();
    let mut earlier = entries();
    earlier[0].first_day = "2026-12-16".into();
    let plan = super::plan(&wishes, &state(&earlier, &calendars), today());
    assert!(plan.events.contains(&EventChange::Delete {
        wish_id: defence(&wishes)
    }));
    let (after, _) = settle(&wishes, earlier, &calendars, true, today());
    assert!(after.iter().all(|w| w.wish_id != defence(&wishes)));

    // Timed now: it holds no days, and Kaunas dinner is an event of its own.
    let mut timed_trip = entries();
    timed_trip[0] = timed(
        "1",
        ACTIVITIES,
        "In Lithuania",
        "2026-12-22T10:00:00+01:00",
        "2026-12-22T12:00:00+01:00",
    );
    let plan = super::plan(&wishes, &state(&timed_trip, &calendars), today());
    assert_eq!(created(&plan), vec![("11", true)]);
    settle(&wishes, timed_trip, &calendars, true, today());

    // Deleted in Google: so is the trip, and the dinner is set free.
    let mut deleted = entries();
    deleted[0].removed = true;
    let plan = super::plan(&wishes, &state(&deleted, &calendars), today());
    assert_eq!(created(&plan), vec![("11", true)]);
    assert!(plan.events.contains(&EventChange::Delete {
        wish_id: holding(&wishes, "1").wish_id.clone()
    }));
    settle(&wishes, deleted, &calendars, true, today());
}

/// The first run's wishes, Sanne given €80 by the owner, with entries 2
/// and 3 deleted in Google.
fn after_deletions() -> (Vec<Wish>, Vec<Entry>) {
    let mut wishes = first_run();
    let sanne = holding_mut(&mut wishes, "3");
    sanne.amount = amount("80");
    details(sanne).unpriced = false;
    let mut entries = entries();
    entries[1].removed = true;
    entries[2].removed = true;
    (wishes, entries)
}

#[test]
fn a_deleted_entry_deletes_an_empty_event_and_flags_a_typed_one() {
    let (wishes, entries) = after_deletions();
    let calendars = calendars();
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    assert_eq!(
        plan.events,
        vec![
            EventChange::Delete {
                wish_id: holding(&wishes, "2").wish_id.clone()
            },
            EventChange::MarkRemoved {
                wish_id: holding(&wishes, "3").wish_id.clone()
            },
        ]
    );
    assert!(plan.entries.is_empty());
    let (after, _) = settle(&wishes, entries, &calendars, true, today());
    assert_eq!(after.len(), 5);
    let sanne = holding(&after, "3");
    assert_eq!(sanne.event.as_ref().unwrap().link, EventLink::Removed);
}

#[test]
fn role_changes_and_disconnects_are_not_deletions() {
    let (wishes, entries) = after_deletions();

    // Disconnected: nothing synced.
    let calendars = calendars();
    let cal = CalendarState {
        synced: false,
        ..state(&entries, &calendars)
    };
    assert!(super::plan(&wishes, &cal, today()).is_empty());
    settle(&wishes, entries.clone(), &calendars, false, today());

    // Activities set to Not read: part 1 marks all its entries removed.
    let mut not_read = calendars.clone();
    not_read[0].role = Role::NotRead;
    let mut all_removed = entries.clone();
    for e in all_removed
        .iter_mut()
        .filter(|e| e.calendar_id == ACTIVITIES)
    {
        e.removed = true;
    }
    assert!(super::plan(&wishes, &state(&all_removed, &not_read), today()).is_empty());
    assert!(super::plan(&wishes, &state(&entries, &not_read), today()).is_empty());
    settle(&wishes, all_removed.clone(), &not_read, true, today());

    // Activities deleted in Google: it is no longer listed.
    let vanished: Vec<CalendarInfo> = calendars[1..].to_vec();
    assert!(super::plan(&wishes, &state(&all_removed, &vanished), today()).is_empty());
    settle(&wishes, all_removed, &vanished, true, today());
}

#[test]
fn a_returning_entry_relinks() {
    let mut wishes = first_run();
    let sanne = holding_mut(&mut wishes, "3");
    sanne.amount = amount("80");
    details(sanne).unpriced = false;
    details(sanne).link = EventLink::Removed;
    let sanne_id = sanne.wish_id.clone();
    let (entries, calendars) = (entries(), calendars());
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    assert_eq!(plan.events, vec![EventChange::Relink { wish_id: sanne_id }]);
    assert!(plan.entries.is_empty());
    let (after, _) = settle(&wishes, entries, &calendars, true, today());
    assert_eq!(
        holding(&after, "3").event.as_ref().unwrap().link,
        EventLink::Google
    );
}

#[test]
fn a_returning_entry_with_new_dates_relinks_and_follows() {
    let mut wishes = first_run();
    let sanne = holding_mut(&mut wishes, "3");
    sanne.amount = amount("80");
    details(sanne).unpriced = false;
    details(sanne).link = EventLink::Removed;
    let mut entries = entries();
    entries[2].first_day = "2026-12-29".into();
    entries[2].last_day = "2026-12-29".into();
    let calendars = calendars();
    let (after, _) = settle(&wishes, entries, &calendars, true, today());
    let sanne = holding(&after, "3");
    assert_eq!(sanne.event.as_ref().unwrap().link, EventLink::Google);
    assert_eq!(sanne.event.as_ref().unwrap().starts_on, "2026-12-29");
}

#[test]
fn a_dropped_event_stays_dropped() {
    let mut wishes = first_run();
    holding_mut(&mut wishes, "2").status = WishStatus::Dropped;
    let (entries, calendars) = (entries(), calendars());
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    assert!(plan.is_empty(), "{plan:?}");
    settle(&wishes, entries, &calendars, true, today());
}

#[test]
fn past_months_are_left_alone() {
    let mut wishes = first_run();
    let mut old = event_wish(
        "old",
        "Old trip",
        "2026-11-20",
        "2026-11-23",
        EventLink::Google,
    );
    details(&mut old).entry_id = Some("12".into());
    details(&mut old).unpriced = true;
    wishes.push(old);
    let calendars = calendars();

    let mut retitled = entries();
    retitled[11].title = "Old trip to Utrecht".into();
    retitled[11].last_day = "2026-11-24".into();
    assert!(super::plan(&wishes, &state(&retitled, &calendars), today()).is_empty());
    settle(&wishes, retitled, &calendars, true, today());

    let mut removed = entries();
    removed[11].removed = true;
    assert!(super::plan(&wishes, &state(&removed, &calendars), today()).is_empty());
    settle(&wishes, removed, &calendars, true, today());
}

#[test]
fn repeating_occurrences_wait_for_eight_weeks() {
    let (entries, calendars) = (entries(), calendars());
    let day_before = super::plan(&[], &state(&entries, &calendars), date(2027, 1, 20));
    assert!(!created(&day_before).contains(&("6", true)));
    let on_the_day = super::plan(&[], &state(&entries, &calendars), date(2027, 1, 21));
    assert!(created(&on_the_day).contains(&("6", true)));
    // December has ended: its entries are no longer read as events.
    assert_eq!(
        created(&on_the_day),
        vec![("1", false), ("5", true), ("6", true)]
    );
    settle(&[], entries, &calendars, true, date(2027, 1, 21));
}

fn parents(amount_text: &str) -> Wish {
    Wish {
        amount: amount(amount_text),
        ..event_wish(
            "parents",
            "Parents in NL",
            "2026-11-30",
            "2026-12-05",
            EventLink::App,
        )
    }
}

#[test]
fn hand_made_events_get_and_follow_an_app_entry() {
    let wishes = first_run();
    let (entries, calendars) = (entries(), calendars());
    let create = |plain| EntryChange::CreateApp {
        wish_id: "parents".into(),
        title: "Parents in NL".into(),
        first_day: "2026-11-30".into(),
        last_day: "2026-12-05".into(),
        plain,
    };

    // No entry yet: one is made, plain only at €0.
    for (amount_text, plain) in [("400", false), ("0", true)] {
        let mut all = wishes.clone();
        all.push(parents(amount_text));
        let plan = super::plan(&all, &state(&entries, &calendars), today());
        assert_eq!(plan.entries, vec![create(plain)]);
        assert!(plan.events.is_empty());
        let (after, stored) = settle(&all, entries.clone(), &calendars, true, today());
        let held = after.iter().find(|w| w.wish_id == "parents").unwrap();
        let id = held.event.as_ref().unwrap().entry_id.clone().unwrap();
        let made = stored.iter().find(|e| e.id == id).unwrap();
        assert_eq!(
            (made.title.as_str(), made.plain, made.origin),
            ("Parents in NL", plain, Origin::App)
        );
    }

    // Its entry was made under an older name: the entry follows the event.
    let mut all = wishes.clone();
    let mut renamed = parents("400");
    details(&mut renamed).entry_id = Some("app-1".into());
    all.push(renamed);
    let mut with_app = entries.clone();
    with_app.push(app_entry("app-1", "Parents", "2026-11-30", "2026-12-05"));
    let plan = super::plan(&all, &state(&with_app, &calendars), today());
    assert_eq!(
        plan.entries,
        vec![EntryChange::UpdateApp {
            entry_id: "app-1".into(),
            title: "Parents in NL".into(),
            first_day: "2026-11-30".into(),
            last_day: "2026-12-05".into(),
        }]
    );
    settle(&all, with_app.clone(), &calendars, true, today());

    // A removed app entry of a planned event comes back.
    with_app.last_mut().unwrap().title = "Parents in NL".into();
    with_app.last_mut().unwrap().removed = true;
    let plan = super::plan(&all, &state(&with_app, &calendars), today());
    assert!(matches!(plan.entries[..], [EntryChange::UpdateApp { .. }]));
    settle(&all, with_app, &calendars, true, today());

    // A Google event set to €0 makes its entry plain, and back.
    let mut zero = wishes.clone();
    let defence = holding_mut(&mut zero, "7");
    details(defence).unpriced = false;
    let plan = super::plan(&zero, &state(&entries, &calendars), today());
    assert_eq!(
        plan.entries,
        vec![EntryChange::SetPlain {
            entry_id: "7".into(),
            plain: true
        }]
    );
    let (_, plain_entries) = settle(&zero, entries.clone(), &calendars, true, today());

    let mut priced = zero.clone();
    holding_mut(&mut priced, "7").amount = amount("30");
    let plan = super::plan(&priced, &state(&plain_entries, &calendars), today());
    assert_eq!(
        plan.entries,
        vec![EntryChange::SetPlain {
            entry_id: "7".into(),
            plain: false
        }]
    );
    settle(&priced, plain_entries, &calendars, true, today());
}

#[test]
fn orphan_and_dropped_app_entries_are_removed() {
    let mut wishes = first_run();
    let mut dropped = parents("400");
    dropped.status = WishStatus::Dropped;
    details(&mut dropped).entry_id = Some("app-2".into());
    wishes.push(dropped);
    let mut entries = entries();
    entries.push(app_entry("app-1", "Ghost", "2026-12-24", "2026-12-24"));
    entries.push(app_entry(
        "app-2",
        "Parents in NL",
        "2026-11-30",
        "2026-12-05",
    ));
    let mut gone = app_entry("app-3", "Long gone", "2026-12-24", "2026-12-24");
    gone.removed = true;
    entries.push(gone);
    let calendars = calendars();
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    assert_eq!(
        plan.entries,
        vec![
            EntryChange::RemoveApp {
                entry_id: "app-1".into()
            },
            EntryChange::RemoveApp {
                entry_id: "app-2".into()
            },
        ]
    );
    assert!(plan.events.is_empty());
    settle(&wishes, entries, &calendars, true, today());
}

#[test]
fn a_kept_event_gets_an_app_entry() {
    let mut wishes = first_run();
    let sanne = holding_mut(&mut wishes, "3");
    sanne.amount = amount("80");
    details(sanne).unpriced = false;
    details(sanne).link = EventLink::Kept;
    let sanne_id = sanne.wish_id.clone();
    let mut entries = entries();
    entries[2].removed = true;
    let calendars = calendars();
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    assert_eq!(
        plan.entries,
        vec![EntryChange::CreateApp {
            wish_id: sanne_id.clone(),
            title: "Sanne".into(),
            first_day: "2026-12-27".into(),
            last_day: "2026-12-27".into(),
            plain: false,
        }]
    );
    assert!(plan.events.is_empty());
    let (after, stored) = settle(&wishes, entries, &calendars, true, today());
    let sanne = after.iter().find(|w| w.wish_id == sanne_id).unwrap();
    let id = sanne.event.as_ref().unwrap().entry_id.clone().unwrap();
    assert_eq!(
        stored.iter().find(|e| e.id == id).unwrap().origin,
        Origin::App
    );
}

fn became<'a>(imports: &'a [CalendarImport], entry_id: &str) -> &'a Became {
    &imports
        .iter()
        .find(|i| i.entry_id == entry_id)
        .unwrap_or_else(|| panic!("entry {entry_id} not listed"))
        .became
}

#[test]
fn details_and_imports() {
    let wishes = first_run();
    let mut entries = entries();
    entries.push(entry(
        "13",
        HOLIDAYS,
        "Kerstmis",
        "2026-12-25",
        "2026-12-25",
    ));
    let calendars = calendars();
    let cal = state(&entries, &calendars);

    let trip = holding(&wishes, "1");
    let lines = details_of(&wishes, &cal);
    let titles: Vec<&str> = lines[&trip.wish_id]
        .iter()
        .map(|l| l.title.as_str())
        .collect();
    assert_eq!(
        titles,
        vec![
            "Flight to Kaunas (FR 938)",
            "Kaunas dinner",
            "Mum's birthday"
        ]
    );
    assert_eq!(lines.len(), 1, "only the trip takes details");
    let flight = &lines[&trip.wish_id][0];
    assert_eq!(flight.entry_id, "8");
    assert_eq!(flight.first_day, "2026-12-22");
    assert_eq!(
        flight.starts_at.as_deref(),
        Some("2026-12-22T18:15:00+01:00")
    );

    let imports = imports(&wishes, &cal, today());
    assert_eq!(
        became(&imports, "1"),
        &Became::Event {
            wish_id: trip.wish_id.clone(),
            name: "In Lithuania".into()
        }
    );
    assert_eq!(
        became(&imports, "8"),
        &Became::Detail {
            wish_id: trip.wish_id.clone(),
            name: "In Lithuania".into()
        }
    );
    assert_eq!(became(&imports, "10"), &Became::Context);
    assert_eq!(
        became(&imports, "6"),
        &Became::Later {
            from: "2027-01-21".into()
        }
    );
    let listed: Vec<&str> = imports.iter().map(|i| i.entry_id.as_str()).collect();
    assert_eq!(
        listed,
        vec!["7", "4", "2", "1", "8", "3", "11", "9", "5", "10", "6"],
        "by first day, then start; nothing before December, nothing Not read"
    );
    assert_eq!(imports[4].calendar, "Core");
    assert_eq!(imports[0].calendar, "Activities");

    // Before any run.
    let none = imports_before_any_run(&entries, &calendars);
    assert_eq!(became(&none, "1"), &Became::Waiting);
    assert_eq!(became(&none, "8"), &Became::Context);
    assert!(
        none.iter()
            .all(|i| i.entry_id != "13" && i.entry_id != "12")
    );

    let mut dropped = first_run();
    holding_mut(&mut dropped, "2").status = WishStatus::Dropped;
    let imports = super::imports(&dropped, &cal, today());
    assert_eq!(
        became(&imports, "2"),
        &Became::Dropped {
            name: "Luca".into()
        }
    );
}

fn imports_before_any_run(entries: &[Entry], calendars: &[CalendarInfo]) -> Vec<CalendarImport> {
    imports(&[], &state(entries, calendars), today())
}

#[test]
fn same_as_a_wish_or_an_app_event() {
    let mut wishes = first_run();
    let sanne_id = holding(&wishes, "3").wish_id.clone();
    wishes.push(plain_wish("wish-sanne", " sanne ", "60"));
    wishes.push(plain_wish("wish-z-sanne", "SANNE", "70"));
    let found = same_as(&wishes);
    assert_eq!(
        found.get(&sanne_id),
        Some(&SameAs {
            wish_id: "wish-sanne".into(),
            name: " sanne ".into(),
            event: false
        })
    );

    // Typed on: the owner already made it theirs.
    details(holding_mut(&mut wishes, "3")).note = "Her new flat".into();
    assert_eq!(same_as(&wishes).get(&sanne_id), None);

    // An app event over the same days.
    let mut wishes = first_run();
    let trip_id = holding(&wishes, "1").wish_id.clone();
    let mut parents = parents("400");
    details(&mut parents).starts_on = "2026-12-22".into();
    details(&mut parents).ends_on = "2027-01-10".into();
    wishes.push(parents);
    assert_eq!(
        same_as(&wishes).get(&trip_id),
        Some(&SameAs {
            wish_id: "parents".into(),
            name: "Parents in NL".into(),
            event: true
        })
    );
    assert_eq!(same_as(&wishes).len(), 1);
}

#[test]
fn a_calendar_not_read_again_yet_deletes_nothing() {
    let wishes = after_deletions().0;
    let calendars = calendars();
    let unread = [ACTIVITIES.to_owned()];
    // Read again as Events after Not read, before a sync read it: every
    // entry still removed.
    let mut all_removed = entries();
    for e in all_removed
        .iter_mut()
        .filter(|e| e.calendar_id == ACTIVITIES)
    {
        e.removed = true;
    }
    let cal = CalendarState {
        unread: &unread,
        ..state(&all_removed, &calendars)
    };
    assert!(super::plan(&wishes, &cal, today()).is_empty());

    // The sync read it: everything back, nothing to do.
    let back = entries();
    assert!(super::plan(&wishes, &state(&back, &calendars), today()).is_empty());

    // The sync read it and one entry is still gone: that is a deletion.
    let mut one_gone = entries();
    one_gone[1].removed = true;
    let plan = super::plan(&wishes, &state(&one_gone, &calendars), today());
    assert_eq!(
        plan.events,
        vec![EventChange::Delete {
            wish_id: holding(&wishes, "2").wish_id.clone()
        }]
    );
    settle(&wishes, one_gone, &calendars, true, today());
}

#[test]
fn a_title_with_a_trailing_space_settles_in_one_run() {
    let mut entries = entries();
    entries[1].title = "Luca ".into();
    let calendars = calendars();
    let (after, _) = settle(&[], entries, &calendars, true, today());
    assert_eq!(holding(&after, "2").name, "Luca ");
}

#[test]
fn a_removed_event_emptied_whose_entry_returns_inside_a_trip_goes_in_one_run() {
    let mut wishes = first_run();
    let mut dinner = event_wish(
        "dinner",
        "Kaunas dinner",
        "2026-12-28",
        "2026-12-28",
        EventLink::Removed,
    );
    details(&mut dinner).entry_id = Some("11".into());
    details(&mut dinner).unpriced = true;
    details(&mut dinner).picked_only = true;
    wishes.push(dinner);
    let (entries, calendars) = (entries(), calendars());
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    assert_eq!(
        plan.events,
        vec![EventChange::Delete {
            wish_id: "dinner".into()
        }]
    );
    let (after, _) = settle(&wishes, entries, &calendars, true, today());
    assert!(after.iter().all(|w| w.wish_id != "dinner"));
}

#[test]
fn a_bought_event_keeps_its_app_entry() {
    let mut wishes = first_run();
    let mut bought = parents("400");
    bought.status = WishStatus::Bought;
    details(&mut bought).entry_id = Some("app-1".into());
    wishes.push(bought);
    let mut entries = entries();
    entries.push(app_entry(
        "app-1",
        "Parents in NL",
        "2026-11-30",
        "2026-12-05",
    ));
    let calendars = calendars();
    assert!(super::plan(&wishes, &state(&entries, &calendars), today()).is_empty());
    settle(&wishes, entries, &calendars, true, today());
}

#[test]
fn a_delete_takes_the_dropped_parts() {
    let (mut wishes, entries) = after_deletions();
    let luca_id = holding(&wishes, "2").wish_id.clone();
    let mut part = plain_wish("cake", "Cake", "20");
    part.parent_id = Some(luca_id.clone());
    part.status = WishStatus::Dropped;
    wishes.push(part);
    let calendars = calendars();
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    assert!(
        plan.events
            .contains(&EventChange::Delete { wish_id: luca_id })
    );
    let (after, _) = settle(&wishes, entries, &calendars, true, today());
    assert!(after.iter().all(|w| w.wish_id != "cake"));
    assert_eq!(after.len(), 5);
}

/// A hand-made event that holds `entry_id`.
fn app_event(id: &str, name: &str, entry_id: &str, link: EventLink) -> Wish {
    let mut wish = event_wish(id, name, "2026-12-24", "2026-12-26", link);
    wish.amount = amount("300");
    details(&mut wish).entry_id = Some(entry_id.into());
    wish
}

/// A Google-made event that holds `entry_id`.
fn google_event(id: &str, name: &str, entry_id: &str, link: EventLink) -> Wish {
    let mut wish = event_wish(id, name, "2026-12-20", "2026-12-20", link);
    details(&mut wish).entry_id = Some(entry_id.into());
    details(&mut wish).unpriced = true;
    wish
}

#[test]
fn a_google_event_whose_id_now_names_an_app_entry_is_not_followed() {
    // A new calendar file: entry 2 is now the app entry of Christmas.
    let calendars = calendars();
    let entries = vec![app_entry("2", "Christmas", "2026-12-24", "2026-12-26")];
    let christmas = app_event("c", "Christmas", "2", EventLink::App);
    for link in [EventLink::Google, EventLink::Removed] {
        let luca = google_event("l", "Luca", "2", link);
        let wishes = vec![luca, christmas.clone()];
        let plan = super::plan(&wishes, &state(&entries, &calendars), today());
        assert!(plan.is_empty(), "{link:?}: {plan:?}");
        let (after, _) = settle(&wishes, entries.clone(), &calendars, true, today());
        let luca = after.iter().find(|w| w.wish_id == "l").unwrap();
        assert_eq!(luca.name, "Luca");
        assert_eq!(luca.event.as_ref().unwrap().starts_on, "2026-12-20");
        assert_eq!(luca.event.as_ref().unwrap().link, link);
    }
    // Removed in the app's file: still not a deletion of Luca.
    let mut gone = entries.clone();
    gone[0].removed = true;
    let wishes = vec![google_event("l", "Luca", "2", EventLink::Google)];
    let plan = super::plan(&wishes, &state(&gone, &calendars), today());
    assert!(plan.events.is_empty(), "{plan:?}");
}

#[test]
fn an_app_event_whose_id_names_a_google_entry_gets_a_fresh_app_entry() {
    let calendars = calendars();
    let entries = entries();
    // Christmas's old app entry id is now "In Lithuania" from Google.
    let christmas = app_event("c", "Christmas", "1", EventLink::App);
    let kept = app_event("k", "Kept", "3", EventLink::Kept);
    let wishes = vec![christmas, kept];
    let plan = super::plan(&wishes, &state(&entries, &calendars), today());
    let made: Vec<&str> = plan
        .entries
        .iter()
        .map(|c| match c {
            EntryChange::CreateApp { wish_id, .. } => wish_id.as_str(),
            other => panic!("only creates: {other:?}"),
        })
        .collect();
    assert_eq!(made, vec!["c", "k"]);
    // The Google entries are untouched and become events of their own.
    let entry_ids: Vec<&str> = created(&plan).into_iter().map(|(id, _)| id).collect();
    assert!(
        entry_ids.contains(&"1") && entry_ids.contains(&"3"),
        "{entry_ids:?}"
    );
    let (after, entries_after) = settle(&wishes, entries.clone(), &calendars, true, today());
    let google: Vec<&Entry> = entries_after
        .iter()
        .filter(|e| e.origin == Origin::Google)
        .collect();
    assert_eq!(google, entries.iter().collect::<Vec<_>>());
    let christmas = after.iter().find(|w| w.wish_id == "c").unwrap();
    assert_eq!(christmas.name, "Christmas");
    assert_eq!(christmas.event.as_ref().unwrap().link, EventLink::App);
    assert_ne!(
        christmas.event.as_ref().unwrap().entry_id.as_deref(),
        Some("1")
    );
}

#[test]
fn an_empty_new_calendar_file_deletes_and_flags_nothing() {
    let calendars = calendars();
    let wishes = vec![
        google_event("g", "Luca", "2", EventLink::Google),
        google_event("r", "Sanne", "3", EventLink::Removed),
        app_event("a", "Christmas", "4", EventLink::App),
        app_event("k", "Kept", "5", EventLink::Kept),
    ];
    let cal = CalendarState {
        synced: false,
        ..state(&[], &calendars)
    };
    let plan = super::plan(&wishes, &cal, today());
    assert!(plan.events.is_empty(), "{plan:?}");
    let made: Vec<&str> = plan
        .entries
        .iter()
        .map(|c| match c {
            EntryChange::CreateApp { wish_id, .. } => wish_id.as_str(),
            other => panic!("only creates: {other:?}"),
        })
        .collect();
    assert_eq!(made, vec!["a", "k"]);
    let (after, app) = settle(&wishes, Vec::new(), &calendars, false, today());
    assert_eq!(after.len(), 4);
    // Then a sync reads Google again; the new ids collide with the app's.
    let mut read: Vec<Entry> = app;
    let first = read.len();
    read.extend(entries().into_iter().enumerate().map(|(n, e)| Entry {
        id: format!("app-{}", first + n + 1),
        ..e
    }));
    let collide = |w: &mut Wish, id: &str| details(w).entry_id = Some(id.into());
    let mut after = after;
    // The Google events' old ids now name the app's entries.
    collide(
        after.iter_mut().find(|w| w.wish_id == "g").unwrap(),
        "app-1",
    );
    collide(
        after.iter_mut().find(|w| w.wish_id == "r").unwrap(),
        "app-2",
    );
    let plan = super::plan(&after, &state(&read, &calendars), today());
    assert!(
        plan.events
            .iter()
            .all(|c| matches!(c, EventChange::Create { .. })),
        "{plan:?}"
    );
    assert!(plan.entries.is_empty(), "{plan:?}");
}

/// The reconcile through the Service: a ledger built from the writes'
/// fixture and a calendar file beside it.
mod service {
    use std::path::PathBuf;
    use std::sync::Arc;

    use calendar_types::{Entry, Origin, Read, Role};
    use jiff::civil::date;
    use rust_decimal::Decimal;
    use this_is_giedrius_types::gateway::{
        EventDetails, EventLink, Wish, WishDraft, WishKind, WishSource, WishStatus,
    };
    use this_is_giedrius_types::report::Currency;
    use this_is_giedrius_types::report::events::Became;

    use crate::service::{Reconciled, Service};

    struct Fixture {
        service: Service,
        calendar: Arc<calendar_core::Service>,
        dir: PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// A ledger and an attached calendar with Activities (Events) and Core
    /// (Details), nothing stored in it yet.
    fn fixture(name: &str) -> Fixture {
        let dir =
            std::env::temp_dir().join(format!("finance-calendar-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("finance.sqlite3");
        let store = this_is_giedrius_storage::Store::open(&path).unwrap();
        store
            .connection()
            .execute_batch(include_str!("writes/test_fixture.sql"))
            .unwrap();
        drop(store);
        let calendar =
            Arc::new(calendar_core::Service::open(&dir.join("calendar.sqlite3")).unwrap());
        let service = Service::new(path);
        service.set_calendar(Some(calendar.clone()));
        // The reconcile after an owner's write runs on the fixture's day.
        service.pin_today(date(TODAY.0, TODAY.1, TODAY.2));
        Fixture {
            service,
            calendar,
            dir,
        }
    }

    fn read(google_id: &str, title: &str, first: &str, last: &str) -> Read {
        Read {
            google_id: google_id.into(),
            title: title.into(),
            location: String::new(),
            all_day: true,
            first_day: first.into(),
            last_day: last.into(),
            starts_at: None,
            ends_at: None,
            repeating: false,
        }
    }

    fn timed_read(google_id: &str, title: &str, starts: &str, ends: &str) -> Read {
        Read {
            all_day: false,
            starts_at: Some(starts.into()),
            ends_at: Some(ends.into()),
            ..read(google_id, title, &starts[..10], &ends[..10])
        }
    }

    /// Entries 1, 2, 3, 7 and 8 of the fixture, read by a sync.
    /// What Activities holds: entries 1, 2, 3 and 7 of the fixture.
    fn activities() -> Vec<Read> {
        vec![
            read("g1", "In Lithuania", "2026-12-22", "2027-01-10"),
            read("g2", "Luca", "2026-12-20", "2026-12-20"),
            read("g3", "Sanne", "2026-12-27", "2026-12-27"),
            timed_read(
                "g7",
                "Udipta's Defence",
                "2026-12-17T14:00:00+01:00",
                "2026-12-17T16:00:00+01:00",
            ),
        ]
    }

    /// A sync that read `activities` in Activities.
    fn sync(f: &Fixture, activities: &[Read]) {
        let cal = &f.calendar;
        cal.set_calendars(&[
            ("activities".into(), "Activities".into(), false, true),
            ("core".into(), "Core".into(), true, true),
        ])
        .unwrap();
        cal.store_window("activities", "2026-12-01", "2027-03-31", activities)
            .unwrap();
        cal.store_window(
            "core",
            "2026-12-01",
            "2027-03-31",
            &[timed_read(
                "g8",
                "Flight to Kaunas (FR 938)",
                "2026-12-22T18:15:00+01:00",
                "2026-12-22T21:30:00+02:00",
            )],
        )
        .unwrap();
        cal.set_setting("last_sync", "2026-12-15T08:00:00Z")
            .unwrap();
    }

    /// Entries 1, 2, 3, 7 and 8 of the fixture, read by a sync.
    fn synced(f: &Fixture) {
        sync(f, &activities());
    }

    const TODAY: (i16, i8, i8) = (2026, 12, 15);

    fn reconcile(f: &Fixture) -> Reconciled {
        f.service
            .reconcile_calendar_on(date(TODAY.0, TODAY.1, TODAY.2))
            .unwrap()
    }

    /// Planning again against the real ledger and calendar plans nothing.
    fn assert_settled(f: &Fixture) {
        let entries = f.calendar.all_entries().unwrap();
        let calendars = f.calendar.calendars().unwrap();
        let unread = f.calendar.unread_calendars().unwrap();
        let cal = crate::calendar_events::CalendarState {
            entries: &entries,
            calendars: &calendars,
            synced: true,
            unread: &unread,
        };
        let again = crate::calendar_events::plan(&wishes(f), &cal, date(TODAY.0, TODAY.1, TODAY.2));
        assert!(again.is_empty(), "planned again: {again:?}");
    }

    fn wishes(f: &Fixture) -> Vec<Wish> {
        f.service
            .read_store(crate::wishes::store::load_wishes)
            .unwrap()
    }

    fn named<'a>(wishes: &'a [Wish], name: &str) -> Vec<&'a Wish> {
        wishes.iter().filter(|w| w.name == name).collect()
    }

    fn app_entries(f: &Fixture) -> Vec<Entry> {
        f.calendar
            .all_entries()
            .unwrap()
            .into_iter()
            .filter(|e| e.origin == Origin::App && !e.removed)
            .collect()
    }

    fn entry_of(wish: &Wish) -> Option<&str> {
        wish.event.as_ref()?.entry_id.as_deref()
    }

    fn parents_draft(amount: &str) -> WishDraft {
        WishDraft {
            wish_id: None,
            parent_id: None,
            name: "Parents in NL".into(),
            amount: amount.parse().unwrap(),
            currency: Currency::eur(),
            due_on: "2026-12-22".into(),
            source: WishSource::Card,
            kind: WishKind::OneOff,
            must: false,
            event: Some(EventDetails {
                starts_on: "2026-12-22".into(),
                ends_on: "2027-01-10".into(),
                ..EventDetails::default()
            }),
            zero_typed: false,
        }
    }

    fn edit(wish: &Wish, amount: Decimal) -> WishDraft {
        WishDraft {
            wish_id: Some(wish.wish_id.clone()),
            parent_id: wish.parent_id.clone(),
            name: wish.name.clone(),
            amount,
            currency: wish.currency.clone(),
            due_on: wish.due_on.clone(),
            source: wish.source.clone(),
            kind: wish.kind.clone(),
            must: wish.must,
            event: wish.event.clone(),
            zero_typed: amount.is_zero(),
        }
    }

    #[test]
    fn a_failing_create_does_not_stop_the_removals() {
        let f = fixture("failing-create");
        let orphan = f
            .calendar
            .create_app_entry("Orphan", "2026-12-20", "2026-12-21", false)
            .unwrap();
        // From now on the calendar file takes no entry for Parents.
        rusqlite::Connection::open(f.dir.join("calendar.sqlite3"))
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER no_parents BEFORE INSERT ON entries
                 WHEN NEW.title = 'Parents in NL'
                 BEGIN SELECT RAISE(ABORT, 'full'); END;",
            )
            .unwrap();
        f.service.save_wish(parents_draft("400")).unwrap();
        let christmas = WishDraft {
            name: "Christmas".into(),
            ..parents_draft("300")
        };
        f.service.save_wish(christmas).unwrap();
        let err = f
            .service
            .reconcile_calendar_on(date(TODAY.0, TODAY.1, TODAY.2))
            .unwrap_err();
        assert!(!err.is_empty());
        // The orphan went all the same; Parents holds no entry it never
        // got, Christmas the one it did.
        let entries = app_entries(&f);
        assert!(entries.iter().all(|e| e.id != orphan.id), "{entries:?}");
        let wishes = wishes(&f);
        assert_eq!(entry_of(named(&wishes, "Parents in NL")[0]), None);
        let christmas = entry_of(named(&wishes, "Christmas")[0]).unwrap();
        assert!(
            entries
                .iter()
                .any(|e| e.id == christmas && e.title == "Christmas")
        );
    }

    #[test]
    fn the_note_reaches_the_service_and_goes_with_the_calendar() {
        let f = fixture("note");
        assert_eq!(f.service.can_do(), "");
        f.calendar
            .save_general_note("Swim", "Run", "2026-12-15")
            .unwrap();
        assert_eq!(f.service.can_do(), "Can do: \"Swim\". Cannot do: \"Run\".");
        f.service.set_calendar(None);
        assert_eq!(f.service.can_do(), "");
    }

    #[test]
    fn a_sync_then_two_reconciles_make_each_event_once() {
        let f = fixture("twice");
        synced(&f);
        let first = f.service.reconcile_calendar_on(date(2026, 12, 15)).unwrap();
        assert_eq!(first.created, 4, "{first:?}");
        let again = f.service.reconcile_calendar_on(date(2026, 12, 15)).unwrap();
        assert!(again.is_nothing(), "{again:?}");
        let wishes = wishes(&f);
        assert_eq!(named(&wishes, "In Lithuania").len(), 1);
        assert!(named(&wishes, "Flight to Kaunas (FR 938)").is_empty());
        let defence = named(&wishes, "Udipta's Defence")[0];
        assert!(defence.event.as_ref().unwrap().picked_only);
        assert!(defence.event.as_ref().unwrap().unpriced);
        assert!(defence.amount.is_zero());
        assert!(app_entries(&f).is_empty());
    }

    #[test]
    fn a_hand_made_event_gets_an_entry_without_google() {
        let f = fixture("hand");
        let saved = f.service.save_wish(parents_draft("400")).unwrap();
        let on_day = f
            .calendar
            .entries_between("2026-12-22", "2026-12-22")
            .unwrap();
        assert_eq!(on_day.len(), 1, "{on_day:?}");
        assert_eq!(on_day[0].origin, Origin::App);
        assert_eq!(on_day[0].title, "Parents in NL");
        assert_eq!(on_day[0].last_day, "2027-01-10");
        assert!(!on_day[0].plain);
        let stored = &named(&wishes(&f), "Parents in NL")[0].clone();
        assert_eq!(entry_of(stored), Some(on_day[0].id.as_str()));

        f.service.save_wish(edit(stored, Decimal::ZERO)).unwrap();
        let on_day = f
            .calendar
            .entries_between("2026-12-22", "2026-12-22")
            .unwrap();
        assert_eq!(on_day.len(), 1, "{on_day:?}");
        assert!(on_day[0].plain);

        assert_settled(&f);
        f.service.drop_wish(&saved.wish_id).unwrap();
        assert!(
            f.calendar
                .entries_between("2026-12-22", "2026-12-22")
                .unwrap()
                .is_empty()
        );
        assert!(f.service.reconcile_calendar().unwrap().is_nothing());
    }

    #[test]
    fn without_a_calendar_nothing_happens() {
        let f = fixture("none");
        f.service.set_calendar(None);
        f.service.save_wish(parents_draft("400")).unwrap();
        assert_eq!(f.service.reconcile_calendar(), Ok(Reconciled::default()));
        assert!(f.calendar.all_entries().unwrap().is_empty());
        assert!(f.service.event_imports().unwrap().is_empty());
        let stored = &named(&wishes(&f), "Parents in NL")[0].clone();
        assert_eq!(entry_of(stored), None);
    }

    #[test]
    fn two_reconciles_at_once_make_one_event_each() {
        let f = fixture("at-once");
        synced(&f);
        f.service.set_calendar(None);
        f.service.save_wish(parents_draft("400")).unwrap();
        f.service.set_calendar(Some(f.calendar.clone()));
        std::thread::scope(|s| {
            for _ in 0..2 {
                s.spawn(|| f.service.reconcile_calendar_on(date(2026, 12, 15)).unwrap());
            }
        });
        let wishes = wishes(&f);
        for entry in f.calendar.all_entries().unwrap() {
            let holders = wishes
                .iter()
                .filter(|w| entry_of(w) == Some(entry.id.as_str()))
                .count();
            let expected = usize::from(entry.title != "Flight to Kaunas (FR 938)");
            assert_eq!(holders, expected, "{entry:?}");
        }
        assert_eq!(named(&wishes, "In Lithuania").len(), 1);
        let apps = app_entries(&f);
        assert_eq!(apps.len(), 1, "{apps:?}");
        assert_eq!(apps[0].title, "Parents in NL");
        assert!(
            f.service
                .reconcile_calendar_on(date(2026, 12, 15))
                .unwrap()
                .is_nothing()
        );
    }

    #[test]
    fn an_orphan_app_entry_is_swept() {
        let f = fixture("orphan");
        // The event was saved, then the entry made for it was left behind
        // by a ledger write that failed.
        f.service.set_calendar(None);
        f.service.save_wish(parents_draft("400")).unwrap();
        f.service.set_calendar(Some(f.calendar.clone()));
        let left = f
            .calendar
            .create_app_entry("Parents in NL", "2026-12-22", "2027-01-10", false)
            .unwrap();
        let ghost = f
            .calendar
            .create_app_entry("Ghost", "2026-12-24", "2026-12-24", false)
            .unwrap();
        let done = f.service.reconcile_calendar_on(date(2026, 12, 15)).unwrap();
        assert_eq!(done.entries, 3, "{done:?}");
        let apps = app_entries(&f);
        assert_eq!(apps.len(), 1, "{apps:?}");
        assert!(apps[0].id != left.id && apps[0].id != ghost.id);
        let stored = &named(&wishes(&f), "Parents in NL")[0].clone();
        assert_eq!(entry_of(stored), Some(apps[0].id.as_str()));
        assert_settled(&f);
        assert!(
            f.service
                .reconcile_calendar_on(date(2026, 12, 15))
                .unwrap()
                .is_nothing()
        );
    }

    #[test]
    fn a_role_flip_then_a_save_then_a_sync_loses_nothing() {
        let f = fixture("flip");
        synced(&f);
        reconcile(&f);
        let before = wishes(&f);
        // Not read marks every Activities entry removed; Events again
        // before the next sync read it.
        f.calendar.set_role("activities", Role::NotRead).unwrap();
        f.calendar.set_role("activities", Role::Events).unwrap();
        f.service.save_wish(parents_draft("400")).unwrap();
        let done = reconcile(&f);
        assert_eq!((done.deleted, done.flagged), (0, 0), "{done:?}");
        synced(&f);
        assert!(reconcile(&f).is_nothing());
        let after = wishes(&f);
        for wish in &before {
            let now = after.iter().find(|w| w.wish_id == wish.wish_id);
            assert_eq!(now, Some(wish), "{}", wish.name);
        }
        assert_settled(&f);
    }

    #[test]
    fn a_rename_new_dates_and_a_timed_entry_turned_all_day_are_followed() {
        let f = fixture("follow");
        synced(&f);
        reconcile(&f);
        let mut moved = activities();
        moved[0] = read("g1", "In Lithuania and Latvia", "2026-12-21", "2027-01-11");
        moved[3] = read("g7", "Udipta's Defence", "2026-12-17", "2026-12-17");
        sync(&f, &moved);
        let done = reconcile(&f);
        assert_eq!(done.followed, 2, "{done:?}");
        assert_settled(&f);
        let wishes = wishes(&f);
        let trip = named(&wishes, "In Lithuania and Latvia")[0];
        let event = trip.event.as_ref().unwrap();
        assert_eq!(
            (
                event.starts_on.as_str(),
                event.ends_on.as_str(),
                trip.due_on.as_str()
            ),
            ("2026-12-21", "2027-01-11", "2026-12-21")
        );
        let defence = named(&wishes, "Udipta's Defence")[0];
        assert!(!defence.event.as_ref().unwrap().picked_only);
    }

    #[test]
    fn deletions_in_google_delete_flag_and_relink() {
        let f = fixture("deletions");
        synced(&f);
        reconcile(&f);
        let luca = named(&wishes(&f), "Luca")[0].clone();
        let part = f
            .service
            .save_wish(WishDraft {
                parent_id: Some(luca.wish_id.clone()),
                name: "Cake".into(),
                amount: "20".parse().unwrap(),
                due_on: "2026-12-20".into(),
                event: None,
                ..parents_draft("20")
            })
            .unwrap();
        f.service.drop_wish(&part.wish_id).unwrap();
        let sanne = named(&wishes(&f), "Sanne")[0].clone();
        f.service
            .save_wish(edit(&sanne, "80".parse().unwrap()))
            .unwrap();

        let without: Vec<Read> = activities()
            .into_iter()
            .filter(|r| r.google_id != "g2" && r.google_id != "g3")
            .collect();
        sync(&f, &without);
        let done = reconcile(&f);
        assert_eq!((done.deleted, done.flagged), (1, 1), "{done:?}");
        assert_settled(&f);
        let after = wishes(&f);
        assert!(named(&after, "Luca").is_empty());
        assert!(named(&after, "Cake").is_empty());
        let flagged = named(&after, "Sanne")[0];
        assert_eq!(flagged.event.as_ref().unwrap().link, EventLink::Removed);

        // Sanne is back in Google.
        let back: Vec<Read> = activities()
            .into_iter()
            .filter(|r| r.google_id != "g2")
            .collect();
        sync(&f, &back);
        let done = reconcile(&f);
        assert_eq!(done.followed, 1, "{done:?}");
        assert_settled(&f);
        let relinked = named(&wishes(&f), "Sanne")[0].clone();
        assert_eq!(relinked.event.as_ref().unwrap().link, EventLink::Google);
        assert_eq!(relinked.wish_id, sanne.wish_id);
    }

    #[test]
    fn a_google_title_with_a_trailing_space_is_kept_through_an_edit() {
        let f = fixture("title");
        let mut spaced = activities();
        spaced[1].title = "Luca ".into();
        sync(&f, &spaced);
        reconcile(&f);
        assert_settled(&f);
        let luca = named(&wishes(&f), "Luca ")[0].clone();
        // The edit itself keeps Google's title as it is.
        let saved = f
            .service
            .save_wish(edit(&luca, "30".parse().unwrap()))
            .unwrap();
        assert_eq!(saved.name, "Luca ");
        assert!(reconcile(&f).is_nothing());
        assert_eq!(named(&wishes(&f), "Luca ").len(), 1);
    }

    #[test]
    fn a_google_event_that_turns_into_a_detail_goes() {
        let f = fixture("rule-four");
        synced(&f);
        reconcile(&f);
        // Sanne becomes a dinner in Kaunas, inside the trip.
        let mut timed = activities();
        timed[2] = timed_read(
            "g3",
            "Sanne",
            "2026-12-27T19:00:00+02:00",
            "2026-12-27T22:00:00+02:00",
        );
        sync(&f, &timed);
        let done = reconcile(&f);
        assert_eq!(done.deleted, 1, "{done:?}");
        assert!(named(&wishes(&f), "Sanne").is_empty());
        assert_settled(&f);
    }

    #[test]
    fn a_hand_made_event_renamed_and_moved_takes_its_entry_along() {
        let f = fixture("rename");
        let saved = f.service.save_wish(parents_draft("400")).unwrap();
        let made = app_entries(&f);
        let mut draft = edit(
            &named(&wishes(&f), "Parents in NL")[0].clone(),
            saved.amount,
        );
        draft.name = "Parents in Vilnius".into();
        if let Some(event) = &mut draft.event {
            event.starts_on = "2026-12-23".into();
            event.ends_on = "2027-01-12".into();
        }
        f.service.save_wish(draft).unwrap();
        let apps = app_entries(&f);
        assert_eq!(apps.len(), 1, "{apps:?}");
        assert_eq!(apps[0].id, made[0].id);
        assert_eq!(
            (
                apps[0].title.as_str(),
                apps[0].first_day.as_str(),
                apps[0].last_day.as_str()
            ),
            ("Parents in Vilnius", "2026-12-23", "2027-01-12")
        );
        assert_settled(&f);
    }

    #[test]
    fn a_wish_planned_as_an_event_gets_an_entry() {
        let f = fixture("as-event");
        let museum = f
            .service
            .save_wish(WishDraft {
                name: "Museum".into(),
                amount: "50".parse().unwrap(),
                due_on: "2027-01-02".into(),
                event: None,
                ..parents_draft("50")
            })
            .unwrap();
        assert!(app_entries(&f).is_empty());
        f.service
            .plan_wish_as_event(&museum.wish_id, "2027-01-02", "2027-01-02")
            .unwrap();
        let apps = app_entries(&f);
        assert_eq!(apps.len(), 1, "{apps:?}");
        assert_eq!(apps[0].title, "Museum");
        let stored = named(&wishes(&f), "Museum")[0].clone();
        assert_eq!(entry_of(&stored), Some(apps[0].id.as_str()));
        assert_settled(&f);
    }

    #[test]
    fn a_kept_event_gets_an_app_entry() {
        let f = fixture("kept");
        synced(&f);
        reconcile(&f);
        let sanne = named(&wishes(&f), "Sanne")[0].clone();
        f.service
            .save_wish(edit(&sanne, "80".parse().unwrap()))
            .unwrap();
        let without: Vec<Read> = activities()
            .into_iter()
            .filter(|r| r.google_id != "g3")
            .collect();
        sync(&f, &without);
        assert_eq!(reconcile(&f).flagged, 1);
        f.service.keep_event(&sanne.wish_id).unwrap();
        let apps = app_entries(&f);
        assert_eq!(apps.len(), 1, "{apps:?}");
        assert_eq!(apps[0].title, "Sanne");
        let kept = named(&wishes(&f), "Sanne")[0].clone();
        assert_eq!(kept.event.as_ref().unwrap().link, EventLink::Kept);
        assert_eq!(entry_of(&kept), Some(apps[0].id.as_str()));
        assert_settled(&f);
    }

    #[test]
    fn an_event_back_to_a_wish_gives_up_its_entry() {
        let f = fixture("back");
        // Far ahead, so it has not started whenever this runs.
        let mut draft = parents_draft("400");
        draft.due_on = "2030-06-01".into();
        if let Some(event) = &mut draft.event {
            event.starts_on = "2030-06-01".into();
            event.ends_on = "2030-06-05".into();
        }
        let saved = f.service.save_wish(draft).unwrap();
        assert_eq!(app_entries(&f).len(), 1);
        f.service.wish_back_from_event(&saved.wish_id).unwrap();
        assert!(app_entries(&f).is_empty());
        assert_settled(&f);
    }

    #[test]
    fn a_linked_event_drops_its_app_entry() {
        let f = fixture("link");
        synced(&f);
        reconcile(&f);
        let parents = f.service.save_wish(parents_draft("400")).unwrap();
        assert_eq!(app_entries(&f).len(), 1);
        let sanne = named(&wishes(&f), "Sanne")[0].clone();
        let google_entry = entry_of(&sanne).unwrap().to_owned();
        f.service
            .link_calendar_event(&sanne.wish_id, &parents.wish_id)
            .unwrap();
        assert!(app_entries(&f).is_empty());
        // The calendar's row is gone; the owner's event holds the entry,
        // takes its days and keeps the owner's name (his decision).
        let after = wishes(&f);
        assert!(after.iter().all(|w| w.wish_id != sanne.wish_id));
        let linked = after.iter().find(|w| w.wish_id == parents.wish_id).unwrap();
        assert_eq!(entry_of(linked), Some(google_entry.as_str()));
        assert_eq!(linked.name, "Parents in NL");
        let event = linked.event.as_ref().unwrap();
        assert!(event.own_name);
        assert_eq!(
            (event.starts_on.as_str(), event.ends_on.as_str()),
            (
                sanne.event.as_ref().unwrap().starts_on.as_str(),
                sanne.event.as_ref().unwrap().ends_on.as_str()
            )
        );
        reconcile(&f);
        let again = wishes(&f);
        let linked = again.iter().find(|w| w.wish_id == parents.wish_id).unwrap();
        assert_eq!(linked.name, "Parents in NL");
        assert_settled(&f);
    }

    #[test]
    fn entry_changes_alone_leave_the_ledger_unwritten() {
        let f = fixture("no-write");
        f.calendar
            .create_app_entry("Ghost", "2026-12-24", "2026-12-24", false)
            .unwrap();
        let done = reconcile(&f);
        assert_eq!(done.entries, 1, "{done:?}");
        assert!(app_entries(&f).is_empty());
        // The first ledger write of a session takes a backup: none was.
        assert!(!f.dir.join("backups").exists());
    }

    #[test]
    fn the_events_screen_lists_the_flight_under_the_trip() {
        let f = fixture("screen");
        synced(&f);
        f.service.reconcile_calendar_on(date(2026, 12, 15)).unwrap();
        let view = f.service.events().unwrap();
        let trip = view
            .events
            .iter()
            .find(|e| e.row.wish.name == "In Lithuania")
            .expect("the trip is listed");
        let titles: Vec<&str> = trip.details.iter().map(|d| d.title.as_str()).collect();
        assert_eq!(titles, ["Flight to Kaunas (FR 938)"]);
    }

    #[test]
    fn the_events_screen_says_what_a_calendar_event_is_the_same_as() {
        let f = fixture("same-as");
        synced(&f);
        f.service.reconcile_calendar_on(date(2026, 12, 15)).unwrap();
        let sanne = f
            .service
            .save_wish(WishDraft {
                name: "Sanne".into(),
                amount: "60".parse().unwrap(),
                due_on: "2027-01-31".into(),
                event: None,
                ..parents_draft("60")
            })
            .unwrap();
        let view = f.service.events().unwrap();
        let row = view
            .events
            .iter()
            .find(|e| e.row.wish.name == "Sanne" && e.row.wish.event.is_some())
            .expect("the calendar's Sanne is listed");
        assert_eq!(
            row.same_as.as_ref().map(|s| s.wish_id.as_str()),
            Some(sanne.wish_id.as_str())
        );
    }

    #[test]
    fn imports_say_what_each_entry_became() {
        let f = fixture("imports");
        synced(&f);
        f.service.reconcile_calendar_on(date(2026, 12, 15)).unwrap();
        let imports = f.service.event_imports_on(date(2026, 12, 15)).unwrap();
        let flight = imports
            .iter()
            .find(|i| i.title == "Flight to Kaunas (FR 938)")
            .expect("the flight is listed");
        let trip = named(&wishes(&f), "In Lithuania")[0].clone();
        assert_eq!(
            flight.became,
            Became::Detail {
                wish_id: trip.wish_id.clone(),
                name: "In Lithuania".into()
            }
        );
        let luca = imports.iter().find(|i| i.title == "Luca").unwrap();
        assert!(matches!(&luca.became, Became::Event { name, .. } if name == "Luca"));
        assert!(f.service.event_imports().is_ok());
        assert!(wishes(&f).iter().all(|w| w.status == WishStatus::Planned));
    }
}
