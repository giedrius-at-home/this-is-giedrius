//! Settings → Connections → Google Calendar: the sign-in, the last sync, what
//! is read of each calendar, and every entry read with what it became in
//! Money.
//! And Settings → Keys → Google: the client, whose secret goes to the server
//! and never comes back.

use calendar_types::{CalendarInfo, ClientDraft, Role, Status};
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Serialize;
use this_is_giedrius_types::report::events::{Became, CalendarImport};

use super::ui::{DETAILS, ERROR, FEEDBACK, Messages, Ops, SUMMARY};
use crate::api::{NoArgs, in_app, invoke, load};
use crate::browser;
use crate::dates::day_label;
use crate::ds::patterns::{
    ACTION_BAR, Disclosure, ITEM_TITLE, MUTED, ROW_LIST, SETTINGS_GRID, SUB_ROW, SUBPANEL, TITLE,
};
use crate::ds::{
    Badge, Button, Card, CardTitle, FactsRow, Field, Heading, Help, Input, Select, Tone, Variant,
    cn,
};
use crate::format;
use crate::settings::{Section, SettingsLink};

#[derive(Serialize)]
struct SaveArgs {
    draft: ClientDraft,
}

#[derive(Serialize)]
struct RoleArgs {
    id: String,
    role: Role,
}

/// What `Status::error` says when Google no longer accepts the sign-in.
const SIGN_IN_AGAIN: &str = "Sign in again";

/// The role as the select carries it (its serde name).
fn role_value(role: Role) -> &'static str {
    match role {
        Role::Events => "events",
        Role::Details => "details",
        Role::NotRead => "not_read",
    }
}

fn role_of(value: &str) -> Option<Role> {
    Role::ALL.into_iter().find(|r| role_value(*r) == value)
}

/// `HH:MM` of a time written `YYYY-MM-DDTHH:MM…`.
fn clock(at: &str) -> &str {
    at.get(11..16).unwrap_or("")
}

/// A day, or a day and a time, of a timed entry's `starts_at`/`ends_at`.
pub(crate) fn moment(at: &str) -> String {
    format!("{}, {}", day_label(at.get(..10).unwrap_or(at)), clock(at))
}

/// `at` on this device's clock: Google answers in the calendar's own time
/// zone, which need not be where the owner is. As it came when unreadable.
pub(crate) fn here(at: &str) -> String {
    let local = browser::local_moment(at);
    if local.is_empty() {
        at.to_owned()
    } else {
        local
    }
}

fn fact(label: &str, value: impl Into<String>) -> (String, String) {
    (label.to_owned(), value.into())
}

/// What an entry became, as the rows under it say it.
fn became_facts(i: &CalendarImport) -> Vec<(String, String)> {
    let became = |what: &str| fact("Became", what);
    match &i.became {
        Became::Event { name, .. } => vec![became("An event"), fact("Event", name)],
        Became::Detail { name, .. } => vec![became("A detail"), fact("Event", name)],
        Became::Context => vec![became("Context")],
        Became::Later { from } => vec![
            became("Not yet"),
            fact("Why", "Repeats more than eight weeks ahead"),
            fact("An event from", day_label(from)),
        ],
        Became::Dropped { name } => vec![became("Dropped in the app"), fact("Event", name)],
        Became::Waiting => vec![became("At the next sync")],
    }
}

/// The `Calendar`, `From`, `To` and `Where` of an entry, then what it
/// became past the `Became` its group's heading already says. `local` puts
/// a timed entry's moment on this device's clock.
fn import_facts(i: &CalendarImport, local: impl Fn(&str) -> String) -> Vec<(String, String)> {
    let (from, to) = match (i.all_day, &i.starts_at, &i.ends_at) {
        (false, Some(start), Some(end)) => (moment(&local(start)), moment(&local(end))),
        _ => (day_label(&i.first_day), day_label(&i.last_day)),
    };
    let mut rows = vec![
        fact("Calendar", i.calendar.as_str()),
        fact("From", from),
        fact("To", to),
    ];
    if !i.location.is_empty() {
        rows.push(fact("Where", i.location.as_str()));
    }
    rows.extend(became_facts(i).into_iter().skip(1));
    rows
}

/// What entries became, in the order the list shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Event,
    Waiting,
    Detail,
    Later,
    Context,
    Dropped,
}

fn group_of(b: &Became) -> Group {
    match b {
        Became::Event { .. } => Group::Event,
        Became::Waiting => Group::Waiting,
        Became::Detail { .. } => Group::Detail,
        Became::Later { .. } => Group::Later,
        Became::Context => Group::Context,
        Became::Dropped { .. } => Group::Dropped,
    }
}

/// A group's heading with the number of entries in it.
fn heading(g: Group, count: usize) -> String {
    let name = match g {
        Group::Event => "Events",
        Group::Waiting => "Events at the next sync",
        Group::Detail => "Details of an event",
        Group::Later => "Not yet events",
        Group::Context => "Context",
        Group::Dropped => "Dropped in the app",
    };
    format!("{name} ({count})")
}

/// Every entry, under what it became, each group by day (all-day entries
/// before the timed ones of their day); groups with nothing are left out.
fn grouped(mut imports: Vec<CalendarImport>) -> Vec<(Group, Vec<CalendarImport>)> {
    imports.sort_by(|a, b| {
        (group_of(&a.became), &a.first_day, &a.starts_at, &a.title).cmp(&(
            group_of(&b.became),
            &b.first_day,
            &b.starts_at,
            &b.title,
        ))
    });
    let mut groups: Vec<(Group, Vec<CalendarImport>)> = Vec::new();
    for i in imports {
        let g = group_of(&i.became);
        match groups.last_mut() {
            Some((last, list)) if *last == g => list.push(i),
            _ => groups.push((g, vec![i])),
        }
    }
    groups
}

/// The entries a group shows open.
const SHOWN: usize = 10;

/// How many of `count` entries show open, and the summary that folds the
/// rest, when there is a rest.
fn fold_at(count: usize) -> (usize, Option<String>) {
    if count > SHOWN {
        (SHOWN, Some(format!("{} more", count - SHOWN)))
    } else {
        (count, None)
    }
}

/// The calendars whose entries are not read, so not stored and not listed.
fn not_read(calendars: &[CalendarInfo]) -> Vec<String> {
    calendars
        .iter()
        .filter(|c| c.role == Role::NotRead)
        .map(|c| c.name.clone())
        .collect()
}

fn not_read_heading(count: usize) -> String {
    format!("Calendars not read ({count})")
}

/// Settings → Keys → Google: the client the calendar is read with.
#[component]
pub fn ClientCard() -> impl IntoView {
    let ops = Ops::new();
    let client_id = RwSignal::new(String::new());
    let client_secret = RwSignal::new(String::new());
    let address = RwSignal::new(String::new());
    // `None` until a status has arrived: no form is drawn before then.
    let saved = RwSignal::new(None::<bool>);
    let loaded = load::<Status, _>("calendar_status", || NoArgs {});
    Effect::new(move |_| match loaded.data.get() {
        Some(Ok(s)) => {
            address.set(s.address);
            saved.set(Some(s.client_saved));
        }
        Some(Err(e)) => ops.error.set(e),
        None => {}
    });
    let waiting = Signal::derive(move || ops.busy.get());
    let save = move |_| {
        let draft = ClientDraft {
            client_id: client_id.get_untracked(),
            client_secret: client_secret.get_untracked(),
            address: address.get_untracked(),
        };
        ops.run(
            "calendar_save_client",
            SaveArgs { draft },
            move |s: Status| {
                client_secret.set(String::new());
                saved.set(Some(s.client_saved));
                ops.notice
                    .set("Google client saved privately on the server.".into());
            },
        );
    };
    let client_form = move || {
        view! {
            <div class=SETTINGS_GRID>
                <Field label="Client ID" id="calendar-client-id">
                    <Input id="calendar-client-id" value=client_id disabled=waiting />
                </Field>
                <Field label="Client secret" id="calendar-client-secret">
                    <Input id="calendar-client-secret" kind="password" value=client_secret disabled=waiting />
                </Field>
                <Field label="This app's address" id="calendar-address">
                    <Input id="calendar-address" kind="url" value=address disabled=waiting />
                </Field>
            </div>
            <div class=ACTION_BAR>
                <Button disabled=waiting on_click=Callback::new(save)>"Save"</Button>
            </div>
        }
    };

    view! {
        <Card>
            <CardTitle level=Heading::H2>"Google"</CardTitle>
            <Help text="The OAuth client Google Calendar is read with. The secret goes to the server and never comes back." />
            {move || saved.get().map(|saved| view! {
                {saved.then(|| view! {
                    <p class=cn([MUTED, "mb-4"])>
                        "A client is saved. Sign in with it in "
                        <SettingsLink to=Section::Connections>"Connections"</SettingsLink>
                        "; saving here replaces it."
                    </p>
                })}
                {client_form()}
            })}
            <div class="mt-4"><Messages ops=ops /></div>
        </Card>
    }
}

#[component]
pub fn CalendarCard() -> impl IntoView {
    let ops = Ops::new();
    let busy = ops.busy;
    let status = RwSignal::new(None::<Status>);
    // The sign-in address the app opened in the browser, shown to copy.
    let sign_in = RwSignal::new(String::new());
    // Bumped by "Try again" to load the status once more.
    let reload = RwSignal::new(0_u32);
    // The status could not be loaded and none is shown yet.
    let load_failed = RwSignal::new(false);
    let loaded = load::<Status, _>("calendar_status", move || {
        reload.track();
        NoArgs {}
    });
    Effect::new(move |_| match loaded.data.get() {
        Some(Ok(s)) => {
            load_failed.set(false);
            status.set(Some(s));
        }
        Some(Err(e)) => {
            load_failed.set(status.with_untracked(Option::is_none));
            ops.error.set(e);
        }
        None => {}
    });
    let try_again = move |_| {
        ops.error.set(String::new());
        load_failed.set(false);
        reload.update(|n| *n += 1);
    };
    // Bumped by every answer that may change what was read.
    let read_again = RwSignal::new(0_u32);
    let imports = load::<Vec<CalendarImport>, _>("event_imports", move || {
        reload.track();
        read_again.track();
        NoArgs {}
    });
    let show = move |s: Status| {
        status.set(Some(s));
        read_again.update(|n| *n += 1);
    };
    // The sign-in happened in the browser: load what the server now says.
    let signed_in = move |_| {
        sign_in.set(String::new());
        ops.error.set(String::new());
        reload.update(|n| *n += 1);
    };

    let connect = move |_| {
        ops.run("calendar_connect", NoArgs {}, move |to: String| {
            if in_app() {
                sign_in.set(to);
            } else {
                browser::go_to(&to);
            }
        });
    };
    let sync_now = move |_| ops.run("calendar_sync_now", NoArgs {}, show);
    let disconnect = move |_| {
        sign_in.set(String::new());
        ops.run("calendar_disconnect", NoArgs {}, show);
    };
    // Redraw the calendar rows from the stored roles, so a select whose
    // change was not saved goes back to what is saved.
    let restore_roles = move || status.update(|_| {});
    let set_role = move |id: String, value: String| {
        let Some(role) = role_of(&value) else {
            restore_roles();
            return;
        };
        if !ops.begin() {
            restore_roles();
            return;
        }
        spawn_local(async move {
            match invoke::<Status>("calendar_set_role", &RoleArgs { id, role }).await {
                Ok(s) => show(s),
                Err(e) => {
                    ops.error.set(e);
                    restore_roles();
                }
            }
            ops.busy.set(false);
        });
    };

    // `None` until a status has arrived: nothing is asked for before then.
    let client_saved = Memo::new(move |_| status.with(|s| s.as_ref().map(|s| s.client_saved)));
    let waiting = Signal::derive(move || busy.get());

    let connect_button = move || {
        view! {
            <Button disabled=waiting on_click=Callback::new(connect)>"Connect Google Calendar"</Button>
        }
    };

    let connection = move || {
        let s = status.get()?;
        if !s.client_saved {
            return None;
        }
        if !s.connected {
            return Some(view! { <div class=ACTION_BAR>{connect_button()}</div> }.into_any());
        }
        let sign_in_again = s.error == SIGN_IN_AGAIN;
        let mut facts = vec![(
            "Last sync".to_owned(),
            s.last_sync
                .as_deref()
                .map_or_else(|| "Not yet".to_owned(), format::stamp),
        )];
        if !s.error.is_empty() && !sign_in_again {
            facts.push(("Problem".to_owned(), s.error.clone()));
        }
        Some(
            view! {
                <div class=ACTION_BAR>
                    {if sign_in_again {
                        view! {
                            <Badge tone=Tone::Warning>{SIGN_IN_AGAIN}</Badge>
                            {connect_button()}
                        }
                            .into_any()
                    } else {
                        view! { <Badge tone=Tone::Positive>"Connected"</Badge> }.into_any()
                    }}
                </div>
                <FactsRow class="mt-4" rows=facts />
                <div class=cn([ACTION_BAR, "mt-4"])>
                    <Button variant=Variant::Secondary disabled=waiting on_click=Callback::new(sync_now)>
                        "Sync now"
                    </Button>
                    <Button variant=Variant::Ghost disabled=waiting on_click=Callback::new(disconnect)>
                        "Disconnect"
                    </Button>
                </div>
                {calendar_rows(s.calendars, waiting, set_role)}
            }
                .into_any(),
        )
    };

    // A memo: the folded list is drawn again (and folds) only when this
    // flips, not at every answer.
    let connected = Memo::new(move |_| status.with(|s| s.as_ref().is_some_and(|s| s.connected)));
    let what_was_read = move || {
        connected.get().then(|| {
            view! {
                <Disclosure class=cn([DETAILS, "mt-4"]) summary_class=SUMMARY summary="What was read">
                    {move || {
                        let off = status.with(|s| s.as_ref().map(|s| not_read(&s.calendars)).unwrap_or_default());
                        view! {
                            {read_list(imports.data.get(), imports.loading.get())}
                            {not_read_list(off)}
                        }
                    }}
                </Disclosure>
            }
        })
    };

    view! {
        <Card>
            <CardTitle level=Heading::H2>"Google Calendar"</CardTitle>
            {move || (client_saved.get() == Some(false)).then(|| view! {
                <p class=cn([MUTED, "mt-4"])>
                    "First save the Google client in "
                    <SettingsLink to=Section::Keys panel="settings.keys.google">"Keys"</SettingsLink>
                    "."
                </p>
            })}
            <div class="mt-4">{connection}</div>
            {move || {
                let to = sign_in.get();
                (!to.is_empty()).then(|| view! {
                    <p role="status" class=cn([FEEDBACK, "mt-4"])>
                        "Google's sign-in opened in your browser. Approve it there, then come back."
                    </p>
                    <div class="mt-4">
                        <Field label="Sign-in address" id="calendar-sign-in">
                            <Input id="calendar-sign-in" kind="url" value=sign_in />
                        </Field>
                    </div>
                    <div class=cn([ACTION_BAR, "mt-4"])>
                        <Button variant=Variant::Secondary on_click=Callback::new(signed_in)>"I have signed in"</Button>
                    </div>
                })
            }}
            {what_was_read}
            {move || {
                let e = ops.error.get();
                (!e.is_empty()).then(|| view! { <p role="alert" class=cn([ERROR, "mt-4"])>{e}</p> })
            }}
            {move || {
                load_failed.get().then(|| view! {
                    <div class=cn([ACTION_BAR, "mt-4"])>
                        <Button variant=Variant::Secondary on_click=Callback::new(try_again)>"Try again"</Button>
                    </div>
                })
            }}
            {move || {
                let n = ops.notice.get();
                (!n.is_empty()).then(|| view! { <p role="status" class=cn([FEEDBACK, "mt-4"])>{n}</p> })
            }}
        </Card>
    }
}

/// One row per calendar: its name over what is read of it, saved on change.
fn calendar_rows(
    calendars: Vec<CalendarInfo>,
    waiting: Signal<bool>,
    set_role: impl Fn(String, String) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    (!calendars.is_empty()).then(|| {
        view! {
            <div class=SUBPANEL>
                <div class=SETTINGS_GRID>
                    {calendars
                        .into_iter()
                        .enumerate()
                        .map(|(i, c)| {
                            let id = format!("calendar-role-{i}");
                            let value = RwSignal::new(role_value(c.role).to_owned());
                            let calendar = c.id;
                            view! {
                                <Field label=c.name id=id.clone()>
                                    <Select
                                        id=id
                                        value=value
                                        options=Signal::derive(|| {
                                            Role::ALL
                                                .into_iter()
                                                .map(|r| (role_value(r).to_owned(), r.label().to_owned()))
                                                .collect()
                                        })
                                        disabled=waiting
                                        on_change=Callback::new(move |v: String| set_role(calendar.clone(), v))
                                    />
                                </Field>
                            }
                        })
                        .collect_view()}
                </div>
            </div>
        }
    })
}

/// Everything read from the calendar, under what it became: while it
/// loads nothing of the last answer shows, and a failure shows in its place.
fn read_list(answer: Option<Result<Vec<CalendarImport>, String>>, loading: bool) -> AnyView {
    if loading {
        return view! { <p role="status" class=cn([MUTED, "mt-4"])>"Loading…"</p> }.into_any();
    }
    match answer {
        None => ().into_any(),
        Some(Err(e)) => view! { <p role="alert" class=cn([ERROR, "mt-4"])>{e}</p> }.into_any(),
        Some(Ok(imports)) if imports.is_empty() => {
            view! { <p class=cn([MUTED, "mt-4"])>"Nothing read yet."</p> }.into_any()
        }
        Some(Ok(imports)) => {
            let total = vec![fact("Entries read", imports.len().to_string())];
            view! {
                <FactsRow class="mt-4" rows=total />
                {grouped(imports)
                    .into_iter()
                    .map(|(g, mut list)| {
                        let title = heading(g, list.len());
                        let (shown, more) = fold_at(list.len());
                        let rest = list.split_off(shown);
                        view! {
                            <div class=SUBPANEL>
                                <h3 class=TITLE>{title}</h3>
                                <div class=ROW_LIST>{list.into_iter().map(import_row).collect_view()}</div>
                                {more.map(|m| view! {
                                    <Disclosure class="mt-3" summary_class="text-sm text-accent" summary=m>
                                        <div class=cn([ROW_LIST, "mt-2"])>{rest.into_iter().map(import_row).collect_view()}</div>
                                    </Disclosure>
                                })}
                            </div>
                        }
                    })
                    .collect_view()}
            }
            .into_any()
        }
    }
}

/// One entry: its title over where it came from and what it became.
fn import_row(i: CalendarImport) -> impl IntoView {
    let facts = import_facts(&i, here);
    view! {
        <div class=SUB_ROW>
            <span class=ITEM_TITLE>{i.title}</span>
            <FactsRow rows=facts />
        </div>
    }
}

/// The calendars read as Not read: their entries are never stored, so
/// they can only be named.
fn not_read_list(names: Vec<String>) -> impl IntoView {
    (!names.is_empty()).then(|| {
        view! {
            <div class=SUBPANEL>
                <h3 class=TITLE>{not_read_heading(names.len())}</h3>
                <div class=ROW_LIST>
                    {names
                        .into_iter()
                        .map(|n| view! { <div class=SUB_ROW><span class=ITEM_TITLE>{n}</span></div> })
                        .collect_view()}
                </div>
            </div>
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_reads_back_from_its_value() {
        for role in Role::ALL {
            assert_eq!(role_of(role_value(role)), Some(role));
        }
        assert_eq!(role_of(""), None);
    }

    #[test]
    fn a_timed_entry_shows_its_own_clock() {
        assert_eq!(clock("2026-12-15T09:30:00+01:00"), "09:30");
        assert_eq!(moment("2026-12-15T09:30:00+01:00"), "Tue 15 Dec, 09:30");
    }

    fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(l, v)| ((*l).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn import(title: &str, first_day: &str, became: Became) -> CalendarImport {
        CalendarImport {
            entry_id: format!("e-{title}"),
            title: title.to_owned(),
            calendar: "Activities".to_owned(),
            all_day: true,
            first_day: first_day.to_owned(),
            last_day: first_day.to_owned(),
            starts_at: None,
            ends_at: None,
            location: String::new(),
            became,
        }
    }

    fn event(name: &str) -> Became {
        Became::Event {
            wish_id: "w1".to_owned(),
            name: name.to_owned(),
        }
    }

    #[test]
    fn what_each_entry_became() {
        let became = |b: Became| became_facts(&import("Entry", "2026-12-22", b));
        assert_eq!(
            became(event("In Lithuania")),
            pairs(&[("Became", "An event"), ("Event", "In Lithuania")])
        );
        assert_eq!(
            became(Became::Detail {
                wish_id: "w1".to_owned(),
                name: "In Lithuania".to_owned(),
            }),
            pairs(&[("Became", "A detail"), ("Event", "In Lithuania")])
        );
        assert_eq!(became(Became::Context), pairs(&[("Became", "Context")]));
        assert_eq!(
            became(Became::Later {
                from: "2027-01-21".to_owned(),
            }),
            pairs(&[
                ("Became", "Not yet"),
                ("Why", "Repeats more than eight weeks ahead"),
                ("An event from", "Thu 21 Jan"),
            ])
        );
        assert_eq!(
            became(Became::Dropped {
                name: "Dentist".to_owned(),
            }),
            pairs(&[("Became", "Dropped in the app"), ("Event", "Dentist")])
        );
        assert_eq!(
            became(Became::Waiting),
            pairs(&[("Became", "At the next sync")])
        );
    }

    #[test]
    fn a_row_says_where_it_came_from_and_not_again_its_group() {
        let mut flight = import("Flight", "2026-12-22", event("In Lithuania"));
        flight.all_day = false;
        flight.starts_at = Some("2026-12-22T07:05:00+01:00".to_owned());
        flight.ends_at = Some("2026-12-22T10:40:00+02:00".to_owned());
        flight.location = "Schiphol".to_owned();
        assert_eq!(
            import_facts(&flight, |at| at.get(..16).unwrap_or(at).to_owned()),
            pairs(&[
                ("Calendar", "Activities"),
                ("From", "Tue 22 Dec, 07:05"),
                ("To", "Tue 22 Dec, 10:40"),
                ("Where", "Schiphol"),
                ("Event", "In Lithuania"),
            ])
        );
        let mut trip = import("Trip", "2026-12-22", Became::Context);
        trip.last_day = "2026-12-28".to_owned();
        assert_eq!(
            import_facts(&trip, str::to_owned),
            pairs(&[
                ("Calendar", "Activities"),
                ("From", "Tue 22 Dec"),
                ("To", "Mon 28 Dec"),
            ])
        );
    }

    #[test]
    fn entries_are_grouped_by_what_they_became_then_by_day() {
        let later = Became::Later {
            from: "2027-03-01".to_owned(),
        };
        let groups = grouped(vec![
            import("Yoga", "2027-02-10", later.clone()),
            import("Dinner", "2026-12-30", event("Dinner")),
            import("Party", "2026-12-24", Became::Waiting),
            import("Notes", "2026-12-20", Became::Context),
            import(
                "Gym",
                "2026-12-18",
                Became::Dropped {
                    name: "Gym".to_owned(),
                },
            ),
            import(
                "Lunch",
                "2026-12-23",
                Became::Detail {
                    wish_id: "w1".to_owned(),
                    name: "Dinner".to_owned(),
                },
            ),
            import("Concert", "2026-12-19", event("Concert")),
            import("Bar", "2026-12-19", event("Bar")),
        ]);
        let shape: Vec<(String, Vec<&str>)> = groups
            .iter()
            .map(|(g, list)| {
                (
                    heading(*g, list.len()),
                    list.iter().map(|i| i.title.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            shape,
            vec![
                ("Events (3)".to_owned(), vec!["Bar", "Concert", "Dinner"]),
                ("Events at the next sync (1)".to_owned(), vec!["Party"]),
                ("Details of an event (1)".to_owned(), vec!["Lunch"]),
                ("Not yet events (1)".to_owned(), vec!["Yoga"]),
                ("Context (1)".to_owned(), vec!["Notes"]),
                ("Dropped in the app (1)".to_owned(), vec!["Gym"]),
            ]
        );
        assert!(grouped(Vec::new()).is_empty());
    }

    #[test]
    fn timed_entries_of_one_day_go_by_their_start() {
        let at = |title: &str, start: &str| {
            let mut i = import(title, "2026-12-22", Became::Context);
            i.all_day = false;
            i.starts_at = Some(start.to_owned());
            i
        };
        let groups = grouped(vec![
            at("Late", "2026-12-22T18:00:00+01:00"),
            import("All day", "2026-12-22", Became::Context),
            at("Early", "2026-12-22T07:00:00+01:00"),
        ]);
        let titles: Vec<&str> = groups[0].1.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, vec!["All day", "Early", "Late"]);
    }

    #[test]
    fn a_long_group_folds_what_is_past_the_first_ten() {
        assert_eq!(fold_at(3), (3, None));
        assert_eq!(fold_at(10), (10, None));
        assert_eq!(fold_at(11), (10, Some("1 more".to_owned())));
        assert_eq!(fold_at(60), (10, Some("50 more".to_owned())));
    }

    #[test]
    fn the_calendars_not_read_are_named_with_their_count() {
        let cal = |name: &str, role: Role| CalendarInfo {
            id: name.to_owned(),
            name: name.to_owned(),
            primary: false,
            owned: true,
            role,
        };
        let names = not_read(&[
            cal("Work", Role::NotRead),
            cal("Activities", Role::Events),
            cal("Birthdays", Role::NotRead),
            cal("Core", Role::Details),
        ]);
        assert_eq!(names, vec!["Work", "Birthdays"]);
        assert_eq!(not_read_heading(names.len()), "Calendars not read (2)");
    }
}
