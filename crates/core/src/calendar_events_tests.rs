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
