//! Calendar events: what makes Money's events match the entries of the
//! calendar. The planner is pure: it compares the ledger's event wishes with
//! the calendar's stored entries and answers the changes on both sides.
//! Applying them (`writes::calendar`) is the Service's job.
//!
//! `M` below is the first day of the running month: nothing that ends
//! before it is created, followed, removed or flagged, so no past month's
//! groups change.

use std::collections::{HashMap, HashSet};

use calendar_types::{CalendarInfo, Entry, Origin, Role};
use jiff::civil::Date;
use jiff::{SignedDuration, Span, Timestamp};
use rust_decimal::Decimal;
use this_is_giedrius_types::gateway::{
    EventDetails, EventLink, Wish, WishKind, WishSource, WishStatus,
};
use this_is_giedrius_types::report::Currency;
use this_is_giedrius_types::report::events::{Became, CalendarImport, EventDetailLine, SameAs};

use crate::closure::day_of;
use crate::events::{self, Owns};

/// A repeating entry's occurrence becomes an event once it starts at most
/// this many days from today.
pub const REPEATING_AHEAD_DAYS: i64 = 56;

/// What the planner reads of the calendar.
#[derive(Clone, Copy, Debug)]
pub struct CalendarState<'a> {
    /// Every stored entry, removed ones too (`all_entries`).
    pub entries: &'a [Entry],
    pub calendars: &'a [CalendarInfo],
    /// The `last_sync` setting is non-empty.
    pub synced: bool,
    /// The calendars not read since they became readable
    /// (`unread_calendars`): their removed entries are not deletions yet.
    pub unread: &'a [String],
}

/// The changes that make the events and the entries match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub entries: Vec<EntryChange>,
    pub events: Vec<EventChange>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.events.is_empty()
    }
}

/// A change to the calendar's entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryChange {
    /// An app entry for an event made in the app (or kept).
    CreateApp {
        wish_id: String,
        title: String,
        first_day: String,
        last_day: String,
        plain: bool,
    },
    /// The app entry follows its event; it also un-removes the entry.
    UpdateApp {
        entry_id: String,
        title: String,
        first_day: String,
        last_day: String,
    },
    SetPlain {
        entry_id: String,
        plain: bool,
    },
    RemoveApp {
        entry_id: String,
    },
}

/// A change to the ledger's events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventChange {
    Create {
        entry_id: String,
        name: String,
        starts_on: String,
        ends_on: String,
        picked_only: bool,
    },
    /// A Google-made event takes its entry's name and dates; one with its
    /// own name is named as it was.
    Follow {
        wish_id: String,
        name: String,
        starts_on: String,
        ends_on: String,
        picked_only: bool,
    },
    /// The row goes, with its dropped parts.
    Delete {
        wish_id: String,
    },
    MarkRemoved {
        wish_id: String,
    },
    /// Removed → Google: its entry is back.
    Relink {
        wish_id: String,
    },
}

/// Timed and shorter than 24 hours. An entry whose times do not parse
/// counts as all day.
fn is_timed(entry: &Entry) -> bool {
    if entry.all_day {
        return false;
    }
    let instant = |t: &Option<String>| t.as_deref().and_then(|t| t.parse::<Timestamp>().ok());
    match (instant(&entry.starts_at), instant(&entry.ends_at)) {
        (Some(starts), Some(ends)) => ends.duration_since(starts) < SignedDuration::from_hours(24),
        _ => false,
    }
}

/// All day, or timed for 24 hours or longer, and not repeating.
pub fn owns_days(entry: &Entry) -> bool {
    !entry.repeating && !is_timed(entry)
}

/// The first day of `today`'s month and the last day a repeating
/// occurrence may start on to become an event.
fn window(today: Date) -> (Date, Date) {
    let horizon = today
        .checked_add(Span::new().days(REPEATING_AHEAD_DAYS))
        .unwrap_or(today);
    (today.first_of_month(), horizon)
}

/// The calendars by id.
struct Calendars<'a>(HashMap<&'a str, &'a CalendarInfo>);

impl<'a> Calendars<'a> {
    fn new(cal: &CalendarState<'a>) -> Self {
        Self(cal.calendars.iter().map(|c| (c.id.as_str(), c)).collect())
    }

    fn role(&self, entry: &Entry) -> Option<Role> {
        self.0.get(entry.calendar_id.as_str()).map(|c| c.role)
    }

    fn name(&self, entry: &Entry) -> String {
        self.0
            .get(entry.calendar_id.as_str())
            .map(|c| c.name.clone())
            .unwrap_or_default()
    }

    /// From Google, not removed, in an Events calendar, and ending on or
    /// after `month`.
    fn is_event_entry(&self, entry: &Entry, month: Date) -> bool {
        entry.origin == Origin::Google
            && !entry.removed
            && self.role(entry) == Some(Role::Events)
            && day_of(&entry.last_day).is_some_and(|last| last >= month)
    }
}

/// An event whose days hold details.
struct Absorber {
    starts: Date,
    ends: Date,
    /// None for an entry this run makes an event of.
    wish_id: Option<String>,
    name: String,
    entry_id: Option<String>,
}

/// Planned events that own days (ending on or after `month`, when given),
/// plus the entries this run makes such events of; the earliest start
/// first, the planned ones before the new ones.
fn absorbers(wishes: &[Wish], created: &[&Entry], month: Option<Date>) -> Vec<Absorber> {
    let by_id: HashMap<&str, &Wish> = wishes.iter().map(|w| (w.wish_id.as_str(), w)).collect();
    let mut out: Vec<(u8, Absorber)> = events::claims(wishes)
        .into_iter()
        .filter(|c| c.owns == Owns::Days && month.is_none_or(|m| c.planned_ends >= m))
        .map(|c| {
            let entry_id = by_id
                .get(c.wish_id.as_str())
                .and_then(|w| w.event.as_ref())
                .and_then(|e| e.entry_id.clone());
            (
                0,
                Absorber {
                    starts: c.starts,
                    ends: c.planned_ends,
                    wish_id: Some(c.wish_id),
                    name: c.name,
                    entry_id,
                },
            )
        })
        .collect();
    out.extend(created.iter().filter_map(|e| {
        Some((
            1,
            Absorber {
                starts: day_of(&e.first_day)?,
                ends: day_of(&e.last_day)?,
                wish_id: None,
                name: e.title.clone(),
                entry_id: Some(e.id.clone()),
            },
        ))
    }));
    out.sort_by(|(ka, a), (kb, b)| {
        (a.starts, ka, &a.wish_id, &a.entry_id).cmp(&(b.starts, kb, &b.wish_id, &b.entry_id))
    });
    out.into_iter().map(|(_, a)| a).collect()
}

/// The absorber an entry is a detail of: a timed entry of an Events
/// calendar whose first and last day lie within its days, or an entry of a
/// Details calendar whose first day does. Never the entry's own event.
fn holder<'b>(
    absorbers: &'b [Absorber],
    entry: &Entry,
    calendars: &Calendars<'_>,
) -> Option<&'b Absorber> {
    if entry.removed || entry.origin != Origin::Google {
        return None;
    }
    let (first, last) = (day_of(&entry.first_day)?, day_of(&entry.last_day)?);
    let not_own = |a: &&Absorber| a.entry_id.as_deref() != Some(entry.id.as_str());
    match calendars.role(entry)? {
        Role::Events if is_timed(entry) => absorbers
            .iter()
            .filter(not_own)
            .find(|a| a.starts <= first && last <= a.ends),
        Role::Details => absorbers
            .iter()
            .filter(not_own)
            .find(|a| a.starts <= first && first <= a.ends),
        _ => None,
    }
}

/// A one-off event that is not a part.
fn is_event(wish: &Wish) -> bool {
    wish.kind == WishKind::OneOff && wish.parent_id.is_none() && wish.event.is_some()
}

/// A planned one-off event that is not a part.
fn is_planned_event(wish: &Wish) -> bool {
    wish.status == WishStatus::Planned && is_event(wish)
}

fn entry_of(wish: &Wish) -> Option<&str> {
    wish.event.as_ref()?.entry_id.as_deref()
}

/// Whether `entry` can be `wish`'s: a Google-made event's (linked or
/// removed) is from Google, an app-made or kept one's is the app's. The
/// link is a row id of the calendar file, so a new file beside an old
/// ledger hands the same ids to other entries; one of the other origin
/// counts as not there.
fn is_its_entry(wish: &Wish, entry: &Entry) -> bool {
    let origin = match wish.event.as_ref().map(|e| e.link) {
        Some(EventLink::Google | EventLink::Removed) => Origin::Google,
        Some(EventLink::App | EventLink::Kept) => Origin::App,
        None => return false,
    };
    entry.origin == origin
}

/// The `Follow` that makes a Google-made event match its entry, if any. An
/// event with its own name keeps it and follows the days alone.
fn follow(wish: &Wish, event: &EventDetails, entry: &Entry) -> Option<EventChange> {
    let picked_only = !owns_days(entry);
    let name = if event.own_name {
        &wish.name
    } else {
        &entry.title
    };
    let same = wish.name == *name
        && event.starts_on == entry.first_day
        && event.ends_on == entry.last_day
        && event.picked_only == picked_only;
    (!same).then(|| EventChange::Follow {
        wish_id: wish.wish_id.clone(),
        name: name.clone(),
        starts_on: entry.first_day.clone(),
        ends_on: entry.last_day.clone(),
        picked_only,
    })
}

/// The changes that make the events match the calendar on `today`.
pub fn plan(wishes: &[Wish], cal: &CalendarState<'_>, today: Date) -> Plan {
    let (month, horizon) = window(today);
    let calendars = Calendars::new(cal);
    let entries: HashMap<&str, &Entry> = cal.entries.iter().map(|e| (e.id.as_str(), e)).collect();
    let entry_for = |wish: &Wish| {
        entry_of(wish)
            .and_then(|id| entries.get(id).copied())
            .filter(|e| is_its_entry(wish, e))
    };
    let planned: Vec<&Wish> = wishes.iter().filter(|w| is_planned_event(w)).collect();

    // 2, 3 and 5: what Google says of the events it made, per event.
    let mut google: Vec<(&Wish, Vec<EventChange>)> = Vec::new();
    for &wish in &planned {
        let Some(event) = wish.event.as_ref() else {
            continue;
        };
        let current = day_of(&event.ends_on).is_some_and(|ends| ends >= month);
        let id = || wish.wish_id.clone();
        let mut changes = Vec::new();
        match (event.link, entry_for(wish)) {
            // Deleted in Google, seen by a read of a calendar still read as
            // Events: not Not read, a Disconnect or a vanished calendar,
            // nor one read again whose entries no sync has read since.
            (EventLink::Google, Some(e)) if current && e.removed => {
                if cal.synced
                    && calendars.role(e) == Some(Role::Events)
                    && !cal.unread.contains(&e.calendar_id)
                {
                    changes.push(if events::holds_owners(wish, wishes) {
                        EventChange::MarkRemoved { wish_id: id() }
                    } else {
                        EventChange::Delete { wish_id: id() }
                    });
                }
            }
            (EventLink::Google, Some(e)) if current => changes.extend(follow(wish, event, e)),
            (EventLink::Removed, Some(e)) if !e.removed => {
                changes.push(EventChange::Relink { wish_id: id() });
                if current {
                    changes.extend(follow(wish, event, e));
                }
            }
            _ => {}
        }
        google.push((wish, changes));
    }

    // What holds details is judged on the events as Google has them now.
    let so_far = Plan {
        entries: Vec::new(),
        events: google.iter().flat_map(|(_, c)| c.iter().cloned()).collect(),
    };
    let followed = applied(wishes, &so_far, &HashMap::new(), &mut String::new, "");
    // A dropped Google event keeps its entry taken.
    let taken: HashSet<&str> = wishes
        .iter()
        .filter_map(entry_for)
        .map(|e| e.id.as_str())
        .collect();
    let new_entries: Vec<&Entry> = cal
        .entries
        .iter()
        .filter(|e| calendars.is_event_entry(e, month) && !taken.contains(e.id.as_str()))
        .collect();
    let new_owning: Vec<&Entry> = new_entries
        .iter()
        .copied()
        .filter(|e| owns_days(e))
        .collect();
    let absorbers = absorbers(&followed, &new_owning, Some(month));
    let mut plan = Plan::default();

    // 1. New events.
    for entry in new_entries {
        let later = entry.repeating && day_of(&entry.first_day).is_none_or(|d| d > horizon);
        if later || holder(&absorbers, entry, &calendars).is_some() {
            continue;
        }
        plan.events.push(EventChange::Create {
            entry_id: entry.id.clone(),
            name: entry.title.clone(),
            starts_on: entry.first_day.clone(),
            ends_on: entry.last_day.clone(),
            picked_only: !owns_days(entry),
        });
    }

    // 4. An empty Google-made event whose entry is now a detail goes;
    // otherwise it stays an event. Judged as Google's changes leave it, so
    // a relinked event goes in the same run.
    let now: HashMap<&str, &Wish> = followed.iter().map(|w| (w.wish_id.as_str(), w)).collect();
    let mut deleted: HashSet<&str> = HashSet::new();
    for (wish, mut changes) in google {
        let current = now.get(wish.wish_id.as_str()).copied().unwrap_or(wish);
        let detail = current.event.as_ref().is_some_and(|e| {
            e.link == EventLink::Google
                && day_of(&e.ends_on).is_some_and(|ends| ends >= month)
                && entry_for(wish).is_some_and(|entry| {
                    !entry.removed && holder(&absorbers, entry, &calendars).is_some()
                })
        });
        if detail && !events::holds_owners(wish, wishes) {
            changes = vec![EventChange::Delete {
                wish_id: wish.wish_id.clone(),
            }];
        }
        if changes
            .iter()
            .any(|c| matches!(c, EventChange::Delete { .. }))
        {
            deleted.insert(wish.wish_id.as_str());
        }
        plan.events.extend(changes);
    }

    // 6 and 7 hold for every event not dropped: a bought one keeps its
    // entry too.
    let mut held: HashSet<&str> = HashSet::new();
    for wish in wishes.iter().filter(|w| {
        is_event(w) && w.status != WishStatus::Dropped && !deleted.contains(w.wish_id.as_str())
    }) {
        let Some(event) = wish.event.as_ref() else {
            continue;
        };
        let entry = entry_for(wish);

        // 6. Events made (or kept) in the app have an app entry.
        let mut creating = false;
        if matches!(event.link, EventLink::App | EventLink::Kept) {
            match entry {
                Some(e) if e.origin == Origin::App => {
                    if e.title != wish.name
                        || e.first_day != event.starts_on
                        || e.last_day != event.ends_on
                        || e.removed
                    {
                        plan.entries.push(EntryChange::UpdateApp {
                            entry_id: e.id.clone(),
                            title: wish.name.clone(),
                            first_day: event.starts_on.clone(),
                            last_day: event.ends_on.clone(),
                        });
                    }
                }
                _ => {
                    creating = true;
                    plan.entries.push(EntryChange::CreateApp {
                        wish_id: wish.wish_id.clone(),
                        title: wish.name.clone(),
                        first_day: event.starts_on.clone(),
                        last_day: event.ends_on.clone(),
                        plain: wish.is_plain_event(),
                    });
                }
            }
        }

        // 7. €0 makes the entry plain; anything else clears it.
        if let Some(e) = entry
            && !creating
        {
            held.insert(e.id.as_str());
            if e.plain != wish.is_plain_event() {
                plan.entries.push(EntryChange::SetPlain {
                    entry_id: e.id.clone(),
                    plain: wish.is_plain_event(),
                });
            }
        }
    }

    // 8. App entries no event that is not dropped holds.
    for entry in cal.entries {
        if entry.origin == Origin::App && !entry.removed && !held.contains(entry.id.as_str()) {
            plan.entries.push(EntryChange::RemoveApp {
                entry_id: entry.id.clone(),
            });
        }
    }
    plan
}

/// `wishes` after `plan`. `made` maps a wish id to the entry id its
/// `CreateApp` got; `new_id` names created events; created events carry
/// `created_at`.
pub fn applied(
    wishes: &[Wish],
    plan: &Plan,
    made: &HashMap<String, String>,
    new_id: &mut dyn FnMut() -> String,
    created_at: &str,
) -> Vec<Wish> {
    let mut out = wishes.to_vec();
    for change in &plan.events {
        match change {
            EventChange::Create {
                entry_id,
                name,
                starts_on,
                ends_on,
                picked_only,
            } => out.push(Wish {
                wish_id: new_id(),
                parent_id: None,
                name: name.clone(),
                amount: Decimal::ZERO,
                currency: Currency::eur(),
                due_on: starts_on.clone(),
                source: WishSource::Card,
                saved: Decimal::ZERO,
                saved_month: None,
                status: WishStatus::Planned,
                bought: None,
                kind: WishKind::OneOff,
                must: false,
                event: Some(EventDetails {
                    starts_on: starts_on.clone(),
                    ends_on: ends_on.clone(),
                    entry_id: Some(entry_id.clone()),
                    link: EventLink::Google,
                    unpriced: true,
                    picked_only: *picked_only,
                    ..EventDetails::default()
                }),
                created_at: created_at.to_owned(),
            }),
            EventChange::Follow {
                wish_id,
                name,
                starts_on,
                ends_on,
                picked_only,
            } => {
                if let Some(wish) = out.iter_mut().find(|w| w.wish_id == *wish_id) {
                    wish.name = name.clone();
                    // An event is due the day it starts.
                    wish.due_on = starts_on.clone();
                    if let Some(event) = &mut wish.event {
                        event.starts_on = starts_on.clone();
                        event.ends_on = ends_on.clone();
                        event.picked_only = *picked_only;
                    }
                }
            }
            EventChange::Delete { wish_id } => out.retain(|w| {
                w.wish_id != *wish_id
                    && !(w.parent_id.as_deref() == Some(wish_id) && w.status == WishStatus::Dropped)
            }),
            EventChange::MarkRemoved { wish_id } | EventChange::Relink { wish_id } => {
                let link = if matches!(change, EventChange::Relink { .. }) {
                    EventLink::Google
                } else {
                    EventLink::Removed
                };
                if let Some(event) = out
                    .iter_mut()
                    .find(|w| w.wish_id == *wish_id)
                    .and_then(|w| w.event.as_mut())
                {
                    event.link = link;
                }
            }
        }
    }
    for wish in &mut out {
        if let Some(entry_id) = made.get(&wish.wish_id)
            && let Some(event) = &mut wish.event
        {
            event.entry_id = Some(entry_id.clone());
        }
    }
    out
}

/// Entries by first day, then start (all day first), then id.
fn ordered(entries: &[Entry]) -> Vec<&Entry> {
    let mut out: Vec<&Entry> = entries.iter().collect();
    let start = |e: &Entry| {
        e.starts_at
            .as_deref()
            .and_then(|t| t.parse::<Timestamp>().ok())
    };
    out.sort_by(|a, b| (&a.first_day, start(a), &a.id).cmp(&(&b.first_day, start(b), &b.id)));
    out
}

/// Calendar entries listed under each planned event that owns days (by its
/// wish id): timed entries inside its days and Details entries that start
/// in them. An entry a wish holds is that wish's, not a detail.
pub fn details_of(
    wishes: &[Wish],
    cal: &CalendarState<'_>,
) -> HashMap<String, Vec<EventDetailLine>> {
    let calendars = Calendars::new(cal);
    let taken: HashSet<&str> = wishes.iter().filter_map(entry_of).collect();
    let absorbers = absorbers(wishes, &[], None);
    let mut out: HashMap<String, Vec<EventDetailLine>> = HashMap::new();
    for entry in ordered(cal.entries) {
        if taken.contains(entry.id.as_str()) {
            continue;
        }
        if let Some(wish_id) = holder(&absorbers, entry, &calendars).and_then(|a| a.wish_id.clone())
        {
            out.entry(wish_id).or_default().push(EventDetailLine {
                entry_id: entry.id.clone(),
                title: entry.title.clone(),
                first_day: entry.first_day.clone(),
                starts_at: entry.starts_at.clone(),
                location: entry.location.clone(),
            });
        }
    }
    out
}

/// The one with the lowest wish id.
fn lowest<'w>(found: impl Iterator<Item = &'w Wish>) -> Option<&'w Wish> {
    found.min_by(|a, b| a.wish_id.cmp(&b.wish_id))
}

/// For each planned Google-made event that holds nothing of the owner's
/// (by its wish id): a planned one-off wish of the same name, or else an
/// app-made event over the same days. The lowest wish id wins.
pub fn same_as(wishes: &[Wish]) -> HashMap<String, SameAs> {
    let key = |name: &str| name.trim().to_lowercase();
    let mut out = HashMap::new();
    for wish in wishes.iter().filter(|w| is_planned_event(w)) {
        let Some(event) = wish.event.as_ref().filter(|e| e.link == EventLink::Google) else {
            continue;
        };
        if events::holds_owners(wish, wishes) {
            continue;
        }
        let name = key(&wish.name);
        let by_name = lowest(wishes.iter().filter(|w| {
            w.status == WishStatus::Planned
                && w.kind == WishKind::OneOff
                && w.parent_id.is_none()
                && w.event.is_none()
                && key(&w.name) == name
        }));
        let found = by_name.map(|w| (w, false)).or_else(|| {
            lowest(wishes.iter().filter(|w| {
                is_planned_event(w)
                    && w.event.as_ref().is_some_and(|e| {
                        e.link == EventLink::App
                            && e.starts_on == event.starts_on
                            && e.ends_on == event.ends_on
                    })
            }))
            .map(|w| (w, true))
        });
        if let Some((same, is_event)) = found {
            out.insert(
                wish.wish_id.clone(),
                SameAs {
                    wish_id: same.wish_id.clone(),
                    name: same.name.clone(),
                    event: is_event,
                },
            );
        }
    }
    out
}

/// What each entry read became: the Events entries, the Details entries
/// that are not removed and the repeating entries past the eight weeks,
/// each ending on or after `M`, by first day and then start.
pub fn imports(wishes: &[Wish], cal: &CalendarState<'_>, today: Date) -> Vec<CalendarImport> {
    let (month, horizon) = window(today);
    let calendars = Calendars::new(cal);
    let absorbers = absorbers(wishes, &[], Some(month));
    let holders = |entry_id: &str, dropped: bool| {
        wishes
            .iter()
            .filter(|w| {
                entry_of(w) == Some(entry_id) && (w.status == WishStatus::Dropped) == dropped
            })
            .min_by(|a, b| a.wish_id.cmp(&b.wish_id))
    };
    let mut out = Vec::new();
    for entry in ordered(cal.entries) {
        let role = calendars.role(entry);
        let listed = entry.origin == Origin::Google
            && !entry.removed
            && matches!(role, Some(Role::Events | Role::Details))
            && day_of(&entry.last_day).is_some_and(|last| last >= month);
        if !listed {
            continue;
        }
        let first = day_of(&entry.first_day);
        let became = if let Some(w) = holders(&entry.id, false) {
            Became::Event {
                wish_id: w.wish_id.clone(),
                name: w.name.clone(),
            }
        } else if let Some(w) = holders(&entry.id, true) {
            Became::Dropped {
                name: w.name.clone(),
            }
        } else if let Some(a) = holder(&absorbers, entry, &calendars) {
            Became::Detail {
                wish_id: a.wish_id.clone().unwrap_or_default(),
                name: a.name.clone(),
            }
        } else if role == Some(Role::Details) {
            Became::Context
        } else if let Some(first) = first.filter(|d| entry.repeating && *d > horizon) {
            let from = first
                .checked_sub(Span::new().days(REPEATING_AHEAD_DAYS))
                .unwrap_or(first);
            Became::Later {
                from: from.to_string(),
            }
        } else {
            Became::Waiting
        };
        out.push(CalendarImport {
            entry_id: entry.id.clone(),
            title: entry.title.clone(),
            calendar: calendars.name(entry),
            all_day: entry.all_day,
            first_day: entry.first_day.clone(),
            last_day: entry.last_day.clone(),
            starts_at: entry.starts_at.clone(),
            ends_at: entry.ends_at.clone(),
            location: entry.location.clone(),
            became,
        });
    }
    out
}

#[cfg(test)]
#[path = "calendar_events_tests.rs"]
mod tests;
