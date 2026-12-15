//! Settings → General → Google Calendar: the Google client, the sign-in,
//! the last sync, what is read of each calendar and what comes up next.
//! The client secret goes to the server and never comes back.

use calendar_types::{CalendarInfo, ClientDraft, Entry, Role, Status};
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Serialize;

use super::ui::{DETAILS, ERROR, FEEDBACK, Ops, SUMMARY};
use crate::api::{NoArgs, in_app, invoke, load};
use crate::browser;
use crate::dates::day_label;
use crate::ds::patterns::{
    ACTION_BAR, Disclosure, ITEM_TITLE, ROW_LIST, SETTINGS_GRID, SUB_ROW, SUBPANEL, TITLE,
};
use crate::ds::{
    Badge, Button, Card, CardTitle, FactsRow, Field, Heading, Input, Select, Tone, Variant, cn,
};
use crate::format;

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

/// The `From`, `To` and `Where` of an entry.
fn entry_facts(e: &Entry) -> Vec<(String, String)> {
    let (from, to) = match (e.all_day, &e.starts_at, &e.ends_at) {
        (false, Some(start), Some(end)) => (moment(&here(start)), moment(&here(end))),
        _ => (day_label(&e.first_day), day_label(&e.last_day)),
    };
    let mut rows = vec![("From".to_owned(), from), ("To".to_owned(), to)];
    if !e.location.is_empty() {
        rows.push(("Where".to_owned(), e.location.clone()));
    }
    rows
}

#[component]
pub fn CalendarCard() -> impl IntoView {
    let ops = Ops::new();
    let busy = ops.busy;
    let status = RwSignal::new(None::<Status>);
    let client_id = RwSignal::new(String::new());
    let client_secret = RwSignal::new(String::new());
    let address = RwSignal::new(String::new());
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
            if address.get_untracked().is_empty() {
                address.set(s.address.clone());
            }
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
    let show = move |s: Status| status.set(Some(s));
    // The sign-in happened in the browser: load what the server now says.
    let signed_in = move |_| {
        sign_in.set(String::new());
        ops.error.set(String::new());
        reload.update(|n| *n += 1);
    };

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
                show(s);
            },
        );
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

    // A memo: the client fields are drawn again only when this flips.
    // `None` until a status has arrived: no form is drawn before then.
    let client_saved = Memo::new(move |_| status.with(|s| s.as_ref().map(|s| s.client_saved)));
    let waiting = Signal::derive(move || busy.get());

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

    let coming_up = move || {
        let entries = status.with(|s| s.as_ref().map(|s| s.coming_up.clone()))?;
        (!entries.is_empty()).then(|| {
            view! {
                <div class=SUBPANEL>
                    <h3 class=TITLE>"Coming up"</h3>
                    <div class=ROW_LIST>
                        {entries
                            .into_iter()
                            .take(10)
                            .map(|e| {
                                let facts = entry_facts(&e);
                                view! {
                                    <div class=SUB_ROW>
                                        <span class=ITEM_TITLE>{e.title}</span>
                                        <FactsRow rows=facts />
                                    </div>
                                }
                            })
                            .collect_view()}
                    </div>
                </div>
            }
        })
    };

    view! {
        <Card>
            <CardTitle level=Heading::H2>"Google Calendar"</CardTitle>
            {move || match client_saved.get() {
                Some(true) => view! {
                    <Disclosure class=cn([DETAILS, "mt-4"]) summary_class=SUMMARY summary="Change the Google client">
                        {client_form()}
                    </Disclosure>
                }
                    .into_any(),
                Some(false) => client_form().into_any(),
                None => ().into_any(),
            }}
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
            {coming_up}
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
}
