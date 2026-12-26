//! Settings → Keys: every key, password and token the app holds for another
//! service, one panel each. They go to the secret store and never come back:
//! a panel only knows whether one is there.

use leptos::html::Input as InputElement;
use leptos::prelude::*;
use serde::Serialize;
use this_is_giedrius_types::UpdateStatus;
use this_is_giedrius_types::ai::AiStatus;
use this_is_giedrius_types::notify::{BriefStatus, EmailStatus, Persona};

use super::ui::{Messages, Ops};
use crate::api::{Loaded, NoArgs, load};
use crate::ds::patterns::{LIST_STACK, SECRET_FORM, STATUS_NOTE};
use crate::ds::{Button, CONTROL, Card, CardTitle, Heading, Help, Variant, cn};

#[derive(Serialize)]
struct KeyArgs {
    key: String,
}

#[derive(Serialize)]
struct PasswordArgs {
    password: String,
}

#[derive(Serialize)]
struct TokenArgs {
    token: String,
}

#[derive(Serialize)]
struct BotTokenArgs {
    persona: Persona,
    token: String,
}

#[derive(Serialize)]
struct PersonaArgs {
    persona: Persona,
}

/// One secret: a field to save or replace it, and "Remove" while there is one.
#[component]
fn SecretRow(
    /// What it is, before the field and for a screen reader.
    label: &'static str,
    placeholder: &'static str,
    #[prop(into)] stored: Signal<bool>,
    ops: Ops,
    on_save: Callback<String>,
    on_forget: Callback<()>,
    /// Another button while it is stored.
    #[prop(optional)]
    on_test: Option<Callback<()>>,
) -> impl IntoView {
    let field = NodeRef::<InputElement>::new();
    let busy = Signal::derive(move || ops.busy.get());
    let save = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let Some(el) = field.get() else { return };
        let value = el.value();
        el.set_value("");
        on_save.run(value);
    };
    view! {
        <form class=SECRET_FORM on:submit=save>
            <span class="min-w-36 text-sm font-semibold sm:self-center">{label}</span>
            <input
                node_ref=field
                class=cn([CONTROL, "sm:max-w-sm"])
                type="password"
                autocomplete="off"
                placeholder=move || if stored.get() { "Saved" } else { placeholder }
                aria-label=label
            />
            <Button submit=true variant=Variant::Secondary disabled=busy>
                {move || if stored.get() { "Replace" } else { "Save" }}
            </Button>
            {move || stored.get().then(|| view! {
                {on_test.map(|test| view! {
                    <Button variant=Variant::Ghost disabled=busy on_click=Callback::new(move |_| test.run(()))>"Test"</Button>
                })}
                <Button variant=Variant::Ghost disabled=busy on_click=Callback::new(move |_| on_forget.run(()))>"Remove"</Button>
            })}
        </form>
    }
}

/// A card of secrets; `rows` once `status`, which says what is stored, is read.
fn key_card<T: Clone + Send + Sync + 'static>(
    title: &'static str,
    about: &'static str,
    ops: Ops,
    status: Loaded<T>,
    rows: impl Fn() -> AnyView + Send + Sync + 'static,
) -> impl IntoView {
    // Read again after a save, the rows stay: only the first read draws them.
    let read = Memo::new(move |_| {
        status.data.with(|d| match d {
            None => None,
            Some(Ok(_)) => Some(Ok(())),
            Some(Err(why)) => Some(Err(why.clone())),
        })
    });
    view! {
        <Card>
            <CardTitle level=Heading::H2>{title}</CardTitle>
            <Help text=about />
            <div class=LIST_STACK><Messages ops=ops /></div>
            <div class="mt-4 grid gap-4">
                {move || match read.get() {
                    None => view! { <p class=STATUS_NOTE>"Loading…"</p> }.into_any(),
                    Some(Err(why)) => view! { <p class=STATUS_NOTE>{format!("Not available here ({why}).")}</p> }.into_any(),
                    Some(Ok(())) => rows(),
                }}
            </div>
        </Card>
    }
}

/// What a loaded status says of a secret.
fn says<T: Send + Sync + 'static>(status: Loaded<T>, f: fn(&T) -> bool) -> Signal<bool> {
    Signal::derive(move || status.data.with(|d| matches!(d, Some(Ok(s)) if f(s))))
}

/// Runs a command that stores or removes a secret, then reads the status
/// again (by bumping `changed`) and says `done`.
fn change<A: Serialize + 'static>(
    ops: Ops,
    changed: RwSignal<u32>,
    cmd: &'static str,
    args: A,
    done: impl Into<String>,
) {
    let done = done.into();
    ops.run(cmd, args, move |_: serde_json::Value| {
        ops.notice.set(done);
        changed.update(|n| *n += 1);
    });
}

fn load_again<T: serde::de::DeserializeOwned + Clone + Send + Sync + 'static>(
    cmd: &'static str,
    changed: RwSignal<u32>,
) -> Loaded<T> {
    load::<T, _>(cmd, move || {
        changed.track();
        NoArgs {}
    })
}

/// The models' keys.
#[component]
pub fn AiKeys() -> impl IntoView {
    let ops = Ops::new();
    let changed = RwSignal::new(0_u32);
    let status = load_again::<AiStatus>("ai_status", changed);
    key_card(
        "AI",
        "Mistral (Paris, EU-hosted) writes, speaks, reads scans and suggests categories. TypeSafe (Jev) only suggests categories.",
        ops,
        status,
        move || {
            view! {
                <SecretRow
                    label="Mistral"
                    placeholder="Mistral API key"
                    stored=says(status, |s| s.mistral_key_set)
                    ops
                    on_save=Callback::new(move |key| change(ops, changed, "set_mistral_key", KeyArgs { key }, "Mistral key saved privately."))
                    on_forget=Callback::new(move |()| change(ops, changed, "forget_mistral_key", NoArgs {}, "Mistral key removed."))
                />
                <SecretRow
                    label="TypeSafe"
                    placeholder="TypeSafe API key"
                    stored=says(status, |s| s.typesafe_key_set)
                    ops
                    on_save=Callback::new(move |key| change(ops, changed, "set_typesafe_key", KeyArgs { key }, "TypeSafe key saved privately."))
                    on_forget=Callback::new(move |()| change(ops, changed, "forget_typesafe_key", NoArgs {}, "TypeSafe key removed."))
                />
            }
            .into_any()
        },
    )
}

/// The mail server's password.
#[component]
pub fn EmailKey() -> impl IntoView {
    let ops = Ops::new();
    let changed = RwSignal::new(0_u32);
    let status = load_again::<EmailStatus>("email_status", changed);
    key_card(
        "Email",
        "The password the daily email and the alerts are sent with. For Gmail, create an app password.",
        ops,
        status,
        move || {
            view! {
                <SecretRow
                    label="SMTP password"
                    placeholder="SMTP password"
                    stored=says(status, |s| s.password_set)
                    ops
                    on_save=Callback::new(move |password| change(ops, changed, "set_smtp_password", PasswordArgs { password }, "Password saved privately."))
                    on_forget=Callback::new(move |()| change(ops, changed, "forget_smtp_password", NoArgs {}, "Password removed."))
                />
            }
            .into_any()
        },
    )
}

/// The personas' Telegram bots, and GIPHY for the GIF after the brief.
#[component]
pub fn TelegramKeys() -> impl IntoView {
    let ops = Ops::new();
    let changed = RwSignal::new(0_u32);
    let status = load_again::<BriefStatus>("brief_status", changed);
    let bot = move |persona: Persona, label: &'static str, stored: fn(&BriefStatus) -> bool| {
        let name = persona.name();
        view! {
            <SecretRow
                label
                placeholder="Bot token from @BotFather"
                stored=says(status, stored)
                ops
                on_save=Callback::new(move |token| change(
                    ops,
                    changed,
                    "set_telegram_token",
                    BotTokenArgs { persona, token },
                    format!("{name}'s bot is saved. Send it any message in Telegram, then press Test."),
                ))
                on_forget=Callback::new(move |()| change(
                    ops,
                    changed,
                    "forget_telegram_token",
                    PersonaArgs { persona },
                    format!("{name}'s bot token is removed."),
                ))
                on_test=Callback::new(move |()| ops.run(
                    "telegram_test",
                    PersonaArgs { persona },
                    move |said: String| ops.notice.set(said),
                ))
            />
        }
    };
    key_card(
        "Telegram and GIPHY",
        "Make a bot for each in Telegram with @BotFather (/newbot), paste its token here, then send the bot any message so it knows your chat. The GIPHY key, free from developers.giphy.com, is for the GIF after the brief.",
        ops,
        status,
        move || {
            view! {
                {bot(Persona::Gisel, "Gisel's bot", |s| s.telegram_gisel)}
                {bot(Persona::Rafael, "Rafael's bot", |s| s.telegram_rafael)}
                <SecretRow
                    label="GIPHY"
                    placeholder="GIPHY API key"
                    stored=says(status, |s| s.giphy)
                    ops
                    on_save=Callback::new(move |key| change(ops, changed, "set_giphy_key", KeyArgs { key }, "GIPHY key saved. Press Test on a bot to get a GIF."))
                    on_forget=Callback::new(move |()| change(ops, changed, "forget_giphy_key", NoArgs {}, "GIPHY key removed."))
                />
            }
            .into_any()
        },
    )
}

/// The token the app reads its own releases with.
#[component]
pub fn ReleaseKey() -> impl IntoView {
    let ops = Ops::new();
    let changed = RwSignal::new(0_u32);
    let status = load_again::<UpdateStatus>("update_status", changed);
    key_card(
        "App updates",
        "Updates come from this app's GitHub releases. Paste a fine-grained GitHub token with read-only \"Contents\" access to the this-is-giedrius repository. It is kept privately on this Mac.",
        ops,
        status,
        move || {
            view! {
                <SecretRow
                    label="GitHub"
                    placeholder="github_pat_…"
                    stored=says(status, |s| s.token_set)
                    ops
                    on_save=Callback::new(move |token| change(ops, changed, "set_release_token", TokenArgs { token }, "Release token saved privately."))
                    on_forget=Callback::new(move |()| change(ops, changed, "forget_release_token", NoArgs {}, "Release token removed."))
                />
            }
            .into_any()
        },
    )
}
