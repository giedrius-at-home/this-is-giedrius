//! My day: the owner's calendar one day at a time, what every other app
//! has for that day, and what they can and cannot do. Google Calendar stays
//! the place entries are made and changed; nothing here writes to it.

mod agenda;
mod apps;
mod note;

use std::collections::HashMap;
use std::time::Duration;

use calendar_types::{Entry, Status};
use leptos::prelude::*;
use serde_json::json;
use this_is_giedrius_types::report::Dashboard;
use this_is_giedrius_types::report::events::EventRow;

use self::agenda::{Agenda, Line, Timed, clock, length, starts_on, week_of};
use crate::api::{NoArgs, load, send};
use crate::browser;
use crate::dates::{day_label, shift_day};
use crate::ds::patterns::{ACTIONS, ERROR_LINE, HINT, MUTED, SECTION_GRID};
use crate::ds::{
    Badge, Button, Card, CardDescription, CardHeader, CardTitle, EmptyState, Heading, Icon, Lucide,
    SWITCHER, SWITCHER_ROW, SegmentedControl, Size, Skeleton, Variant, cn, money,
};
use crate::shell::{AppFrame, ServerOnly, header_button};
use crate::{Tab, open_money, open_settings, settings};

/// How many days after the one on screen "Coming up" looks at.
const AHEAD: i64 = 7;
/// The clock is looked at this often.
const TICK: Duration = Duration::from_secs(30);
/// The calendar and the apps are read again after this many ticks (the
/// server syncs with Google every five minutes).
const READ_AGAIN: u32 = 10;

/// What every part of the page can reach.
#[derive(Clone, Copy, Debug)]
pub struct DayState {
    /// The day on screen, `YYYY-MM-DD`.
    pub day: RwSignal<String>,
    /// Today on this device; moves on at midnight.
    pub today: RwSignal<String>,
    /// The minutes since midnight on this device.
    now: RwSignal<u32>,
    /// Bumped after the owner saved the note.
    pub revision: RwSignal<u32>,
    /// Bumped to read the calendar and the apps again.
    pub fresh: RwSignal<u32>,
}

pub fn state() -> DayState {
    expect_context::<DayState>()
}

/// An event of Money's as its calendar entry shows it: whether it takes the
/// owner away or leaves them without a gym, and its money.
fn event_facts(row: &EventRow) -> (Vec<&'static str>, String) {
    let wish = &row.row.wish;
    let details = wish.event.as_ref();
    let mut marks = Vec::new();
    if details.is_some_and(|e| e.away) {
        marks.push("Away");
    }
    if details.is_some_and(|e| e.no_gym) {
        marks.push("No gym");
    }
    let spent = money(row.spent, &wish.currency);
    let said = if details.is_some_and(|e| e.unpriced) {
        format!("Spent {spent}, no budget yet")
    } else if wish.is_plain_event() {
        String::new()
    } else {
        format!("Spent {spent} of {}", money(wish.amount, &wish.currency))
    };
    (marks, said)
}

/// Money's events by the calendar entry each was made from.
fn by_entry(events: &[EventRow]) -> HashMap<String, EventRow> {
    events
        .iter()
        .filter_map(|row| {
            let id = row.row.wish.event.as_ref()?.entry_id.clone()?;
            Some((id, row.clone()))
        })
        .collect()
}

/// An entry's title, place and what it is in Money.
fn entry_body(entry: Entry, event: Option<&EventRow>, span: Option<String>) -> impl IntoView {
    let (marks, said) = event.map(event_facts).unwrap_or_default();
    view! {
        <div class="grid min-w-0 gap-0.5">
            <p class="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm font-semibold">
                <span class="min-w-0 break-words">{entry.title}</span>
                {marks.into_iter().map(|m| view! { <Badge>{m}</Badge> }).collect_view()}
            </p>
            {span.map(|s| view! { <p class=HINT>{s}</p> })}
            {(!entry.location.is_empty()).then(|| view! { <p class=cn([HINT, "break-words"])>{entry.location}</p> })}
            {(!said.is_empty()).then(|| view! {
                <button
                    type="button"
                    class="justify-self-start text-left text-xs text-fg-muted underline underline-offset-2 hover:text-fg"
                    aria-label=format!("{said}. Open events in Money")
                    on:click=move |_| open_money(Tab::Events)
                >
                    {said.clone()}
                </button>
            })}
        </div>
    }
}

/// "22 Dec to 10 Jan" of an entry longer than a day.
fn span(entry: &Entry) -> Option<String> {
    (entry.first_day != entry.last_day).then(|| {
        format!(
            "{} to {}",
            day_label(&entry.first_day),
            day_label(&entry.last_day)
        )
    })
}

fn timed_label(t: &Timed) -> String {
    match (t.since_before, t.goes_on) {
        (true, true) => "All day".to_owned(),
        (true, false) => format!("Until {}", clock(t.to)),
        (false, true) => format!("From {}", clock(t.from)),
        (false, false) if t.from == t.to => clock(t.from),
        (false, false) => format!("{} to {}", clock(t.from), clock(t.to)),
    }
}

/// Google Calendar's own page of `day`.
fn google_day(day: &str) -> String {
    format!(
        "https://calendar.google.com/calendar/r/day/{}",
        day.replace('-', "/")
    )
}

/// The week of the day on screen, a button a day.
#[component]
fn Week(#[prop(into)] entries: Signal<Vec<Entry>>) -> impl IntoView {
    let app = state();
    let go = move |days: i64| app.day.update(|d| *d = shift_day(d, days));
    let days = Memo::new(move |_| week_of(&app.day.get()));
    let step = move |label: &'static str, icon: Icon, days: i64| {
        view! {
            <Button variant=Variant::Ghost size=Size::Sm label=label on_click=Callback::new(move |_| go(days))>
                <Lucide icon size=16 />
            </Button>
        }
    };
    view! {
        <nav aria-label="Days" class="flex items-center gap-1 sm:gap-2">
            {step("The week before", Icon::ChevronLeft, -7)}
            <div class="grid min-w-0 flex-1 grid-cols-7 gap-1">
                {move || days.get().into_iter().map(|day| {
                    let label = day_label(&day);
                    let mut words = label.split(' ').map(str::to_owned);
                    let (name, number) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
                    let count = {
                        let day = day.clone();
                        Memo::new(move |_| entries.with(|e| Agenda::on(&day, e, browser::local_moment).count()))
                    };
                    let (on, today, to) = (day.clone(), day.clone(), day);
                    let chosen = Memo::new(move |_| app.day.get() == on);
                    let is_today = Memo::new(move |_| app.today.get() == today);
                    view! {
                        <button
                            type="button"
                            aria-current=move || chosen.get().then_some("date")
                            aria-label=move || format!(
                                "{label}{}, {}",
                                if is_today.get() { ", today" } else { "" },
                                match count.get() { 0 => "nothing".to_owned(), 1 => "1 entry".to_owned(), n => format!("{n} entries") },
                            )
                            class=move || cn([
                                "grid min-w-0 justify-items-center gap-0.5 rounded-lg px-1 py-2 text-xs transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring",
                                if chosen.get() { "bg-contrast text-fg-on-contrast" } else { "text-fg-muted hover:bg-soft" },
                            ])
                            on:click=move |_| app.day.set(to.clone())
                        >
                            <span>{name}</span>
                            <span class=move || cn(["text-base font-semibold tabular-nums", if is_today.get() && !chosen.get() { "text-accent" } else { "" }])>{number}</span>
                            <span aria-hidden="true" class=move || cn(["size-1 rounded-pill", if count.get() > 0 { "bg-current" } else { "" }])></span>
                        </button>
                    }
                }).collect_view()}
            </div>
            {step("The week after", Icon::ChevronRight, 7)}
        </nav>
    }
}

/// The day's entries in order with the free time between them.
fn schedule(agenda: &Agenda, events: &HashMap<String, EventRow>, now: Option<u32>) -> AnyView {
    let all_day = agenda
        .all_day
        .iter()
        .map(|e| {
            view! {
                <li class="grid grid-cols-[5.5rem_minmax(0,1fr)] gap-3 py-2.5">
                    <span class="text-xs leading-5 text-fg-muted">"All day"</span>
                    {entry_body(e.clone(), events.get(&e.id), span(e))}
                </li>
            }
        })
        .collect_view();
    let lines = agenda
        .lines(now)
        .into_iter()
        .map(|line| match line {
            Line::Free { from, to } => view! {
                <li class="grid grid-cols-[5.5rem_minmax(0,1fr)] gap-3 py-2 text-xs text-fg-muted">
                    <span class="tabular-nums">{clock(from)}</span>
                    <span class="border-l-2 border-dotted border-border pl-3">{format!("Free for {}", length(to - from))}</span>
                </li>
            }
            .into_any(),
            Line::Entry(t) => {
                let on_now = now.is_some_and(|n| t.from <= n && n < t.to);
                let over = now.is_some_and(|n| t.to <= n);
                let event = events.get(&t.entry.id);
                view! {
                    <li class=cn(["grid grid-cols-[5.5rem_minmax(0,1fr)] gap-3 py-2.5", if over { "opacity-60" } else { "" }])>
                        <span class="text-xs leading-5 tabular-nums text-fg-muted">
                            {timed_label(&t)}
                            {on_now.then(|| view! { <span class="block font-semibold text-accent">"Now"</span> })}
                        </span>
                        <div class=cn(["border-l-2 pl-3", if on_now { "border-accent" } else { "border-border" }])>
                            {entry_body(t.entry, event, None)}
                        </div>
                    </li>
                }
                .into_any()
            }
        })
        .collect_view();
    view! {
        {(agenda.count() == 0).then(|| view! { <p class=cn([MUTED, "mb-2"])>"Nothing in your calendar."</p> })}
        <ul class="m-0 list-none p-0">{all_day}{lines}</ul>
    }
    .into_any()
}

/// The days after the one on screen that have something: an entry on the
/// day it starts, a payment on the day it is due.
fn coming(day: &str, entries: &[Entry], dues: &[apps::Due]) -> Vec<(String, Vec<String>)> {
    (1..=AHEAD)
        .map(|i| shift_day(day, i))
        .filter_map(|on| {
            let starting: Vec<Entry> = entries
                .iter()
                .filter(|e| starts_on(e, &browser::local_moment) == on)
                .cloned()
                .collect();
            let agenda = Agenda::on(&on, &starting, browser::local_moment);
            let mut lines: Vec<String> = agenda
                .all_day
                .iter()
                .map(|e| match e.first_day == e.last_day {
                    true => e.title.clone(),
                    false => format!("{}, until {}", e.title, day_label(&e.last_day)),
                })
                .collect();
            lines.extend(
                agenda
                    .timed
                    .iter()
                    .map(|t| format!("{} {}", clock(t.from), t.entry.title)),
            );
            lines.extend(
                dues.iter()
                    .filter(|d| d.day == on)
                    .map(|d| format!("Due: {}", d.text)),
            );
            (!lines.is_empty()).then_some((on, lines))
        })
        .collect()
}

/// Not connected, or Google no longer lets the server in.
fn connection(status: &Status) -> Option<AnyView> {
    let to_settings = || Callback::new(|_| open_settings(settings::Section::General));
    if !status.connected {
        return Some(
            view! {
                <EmptyState
                    title="Google Calendar is not connected"
                    icon=Icon::CalendarDays
                    description="Connect it in Settings and your entries show here."
                    action=Box::new(move || view! {
                        <Button on_click=to_settings()>"Open Settings"</Button>
                    }.into_any())
                />
            }
            .into_any(),
        );
    }
    (!status.error.is_empty()).then(|| {
        view! {
            <div class=ACTIONS>
                <p role="alert" class=ERROR_LINE>{format!("The last sync with Google failed: {}", status.error)}</p>
                <Button variant=Variant::Secondary size=Size::Sm on_click=to_settings()>"Open Settings"</Button>
            </div>
        }
        .into_any()
    })
}

/// The My day app.
#[component]
pub fn MyDay() -> impl IntoView {
    let today = browser::local_today();
    let app = DayState {
        day: RwSignal::new(today.clone()),
        today: RwSignal::new(today),
        now: RwSignal::new(browser::local_minutes()),
        revision: RwSignal::new(0),
        fresh: RwSignal::new(0),
    };
    provide_context(app);
    crate::split::read_again_on_change(app.fresh);

    let ticks = StoredValue::new(0_u32);
    let tick = move || {
        let today = browser::local_today();
        let before = app.today.get_untracked();
        if today != before {
            app.today.set(today.clone());
            // Left open on today, the page moves on with the day.
            if app.day.get_untracked() == before {
                app.day.set(today);
            }
        }
        let now = browser::local_minutes();
        if now != app.now.get_untracked() {
            app.now.set(now);
        }
        ticks.update_value(|n| *n += 1);
        if ticks.get_value().is_multiple_of(READ_AGAIN) {
            app.fresh.update(|n| *n += 1);
        }
    };
    if let Ok(handle) = set_interval_with_handle(tick, TICK) {
        on_cleanup(move || handle.clear());
    }

    let status = load::<Status, _>("calendar_status", move || {
        app.fresh.track();
        NoArgs {}
    });
    // A day more on each side: another time zone's day is not this one's.
    let read = load::<Vec<Entry>, _>("calendar_entries", move || {
        app.fresh.track();
        let day = app.day.get();
        json!({ "from": shift_day(&week_of(&day)[0], -1), "to": shift_day(&day, AHEAD + 1) })
    });
    let entries = Memo::new(move |_| read.data.get().and_then(Result::ok).unwrap_or_default());
    let report = load::<Dashboard, _>("dashboard", move || {
        app.fresh.track();
        NoArgs {}
    });
    let events = Memo::new(move |_| {
        report.data.with(|r| match r {
            Some(Ok(report)) => by_entry(&report.events),
            _ => HashMap::new(),
        })
    });
    let dues = Memo::new(move |_| {
        report.data.with(|r| match r {
            Some(Ok(report)) => apps::dues(report),
            _ => Vec::new(),
        })
    });

    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    Effect::new(move |_| {
        if error.get().is_some() {
            busy.set(false);
        }
    });
    let sync = move |_| {
        error.set(None);
        busy.set(true);
        send::<Status>(
            "calendar_sync_now",
            NoArgs {},
            app.fresh,
            error,
            move |_| {
                busy.set(false);
            },
        );
    };
    let connected = move || matches!(status.data.get(), Some(Ok(s)) if s.connected);
    let note = move || {
        let synced = status
            .data
            .get()
            .and_then(Result::ok)
            .and_then(|s| s.last_sync)
            .map(|at| browser::local_moment(&at))
            .filter(|at| !at.is_empty());
        synced.map(|at| {
            let day = at.get(..10).unwrap_or_default();
            let time = at.get(11..16).unwrap_or_default();
            if day == app.today.get() {
                format!("Synced with Google at {time}")
            } else {
                format!("Synced with Google {}, {time}", day_label(day))
            }
        })
    };

    let day_card = move || {
        let day = app.day.get();
        let link = google_day(&day);
        let body = move || match read.data.get() {
            None => view! { <Skeleton class="h-56 rounded-xl" /> }.into_any(),
            Some(Err(why)) => view! { <ServerOnly app="Calendar" why /> }.into_any(),
            Some(Ok(_)) => {
                let day = app.day.get();
                let now = (day == app.today.get()).then(|| app.now.get());
                let agenda =
                    entries.with(|entries| Agenda::on(&day, entries, browser::local_moment));
                events.with(|events| schedule(&agenda, events, now))
            }
        };
        view! {
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>{day_label(&day)}</CardTitle>
                        <CardDescription>
                            <a class="underline underline-offset-2 hover:text-fg" href=link target="_blank" rel="noreferrer">"Add or change in Google Calendar"</a>
                        </CardDescription>
                    </div>
                    {move || (app.day.get() != app.today.get()).then(|| view! {
                        <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| app.day.set(app.today.get_untracked()))>"Today"</Button>
                    })}
                </CardHeader>
                {body}
            </Card>
        }
    };
    let coming_up = move || {
        let day = app.day.get();
        let days = entries.with(|entries| dues.with(|dues| coming(&day, entries, dues)));
        if days.is_empty() {
            return view! { <p class=MUTED>"Nothing in the seven days after."</p> }.into_any();
        }
        view! {
            <ul class="m-0 list-none p-0">
                {days.into_iter().map(|(on, lines)| {
                    let to = on.clone();
                    view! {
                        <li class="grid gap-1 border-t border-line py-3 first:border-t-0 first:pt-0 sm:grid-cols-[6.5rem_minmax(0,1fr)] sm:gap-3">
                            <button
                                type="button"
                                class="justify-self-start text-left text-sm font-semibold underline-offset-2 hover:underline"
                                on:click=move |_| { app.day.set(to.clone()); browser::scroll_to_top(); }
                            >
                                {day_label(&on)}
                            </button>
                            <ul class="grid gap-0.5 text-sm">
                                {lines.into_iter().map(|l| view! { <li class="break-words">{l}</li> }).collect_view()}
                            </ul>
                        </li>
                    }
                }).collect_view()}
            </ul>
        }
        .into_any()
    };

    let beside = RwSignal::new("apps".to_owned());
    view! {
        <AppFrame
            name="My day"
            title="Your day"
            note=move || view! { <span>{note}</span> }
            actions=Box::new(move || view! {
                <button
                    type="button"
                    class=header_button()
                    disabled=move || busy.get() || !connected()
                    aria-label="Sync with Google Calendar"
                    on:click=sync
                >
                    <span class=move || if busy.get() { "inline-flex motion-safe:animate-spin" } else { "inline-flex" }>
                        <Lucide icon=Icon::RefreshCw size=15 />
                    </span>
                    <span class="sr-only sm:not-sr-only">{move || if busy.get() { "Syncing…" } else { "Sync" }}</span>
                </button>
            }.into_any())
        >
            <div class=SECTION_GRID>
                {move || error.get().map(|why| view! { <p role="alert" class=ERROR_LINE>{why}</p> })}
                {move || status.data.get().and_then(Result::ok).and_then(|s| connection(&s))}
                <Week entries />
                <div class="grid min-w-0 gap-4 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)] lg:items-start lg:gap-x-10">
                    {day_card}
                    <div class="grid min-w-0 content-start gap-4">
                        <div class=SWITCHER_ROW>
                            <SegmentedControl
                                label="Beside the day"
                                class=SWITCHER
                                value=beside.into()
                                on_change=Callback::new(move |v| beside.set(v))
                                items=[("apps", "Apps"), ("coming", "Coming up"), ("note", "Can and can't")]
                                    .map(|(v, l)| (v.to_owned(), l.to_owned()))
                                    .to_vec()
                            />
                        </div>
                        <div hidden=move || beside.with(|b| b != "apps")><apps::FromApps report /></div>
                        <div hidden=move || beside.with(|b| b != "coming")>
                            <Card>
                                <CardHeader>
                                    <CardTitle level=Heading::H2>"Coming up"</CardTitle>
                                </CardHeader>
                                {coming_up}
                            </Card>
                        </div>
                        <div hidden=move || beside.with(|b| b != "note")><note::Note /></div>
                    </div>
                </div>
            </div>
        </AppFrame>
    }
}
