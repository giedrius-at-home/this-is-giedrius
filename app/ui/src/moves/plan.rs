//! Move → Plan & watch: how often the owner means to go, the drinks limit,
//! the goal and the body the food targets are worked out from, and the
//! watch's data, which the phone sends by itself. The reminders, the week
//! on Telegram and the models are in the Settings app (`crate::settings`).

use leptos::prelude::*;
use leptos::task::spawn_local;
use move_types::{BodyGoal, HookAccess, Settings, Sex, Watch, number};
use serde_json::json;

use super::today::Unavailable;
use super::{Refusal, day_label, js, send, state};
use crate::api::{in_app, load};
use crate::ds::patterns::{ACTIONS, CHIPS, FIELD_ROW, HINT, MUTED, SECTION_GRID};
use crate::ds::{
    Button, Card, CardDescription, CardHeader, CardTitle, Field, Heading, Input, Select, Size,
    Skeleton, StepState, TABLE, TABLE_CONTAINER, TCELL, TCELL_NUM, TH, TH_NUM, TROW, Variant,
    step_class,
};

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[component]
fn PlanForm(settings: Settings) -> impl IntoView {
    let text = |value: Option<f64>| RwSignal::new(value.map(number).unwrap_or_default());
    let sessions = RwSignal::new(settings.sessions_per_week.to_string());
    let days = RwSignal::new(settings.gym_days.clone());
    let drinks = text(settings.drinks_limit);
    let goal = RwSignal::new(settings.goal.id().to_owned());
    let sex = RwSignal::new(settings.sex.map(Sex::id).unwrap_or_default().to_owned());
    let born = RwSignal::new(
        settings
            .birth_year
            .map(|y| y.to_string())
            .unwrap_or_default(),
    );
    let height = text(settings.height_cm);
    let goals = Signal::derive(|| {
        BodyGoal::ALL
            .iter()
            .map(|g| (g.id().to_owned(), g.label().to_owned()))
            .collect::<Vec<_>>()
    });
    let sexes = Signal::derive(|| {
        std::iter::once((String::new(), "Not said".to_owned()))
            .chain(
                Sex::ALL
                    .iter()
                    .map(|s| (s.id().to_owned(), s.label().to_owned())),
            )
            .collect::<Vec<_>>()
    });
    let error = RwSignal::new(None::<String>);
    let saved = RwSignal::new(false);
    let save = move |_| {
        saved.set(false);
        let whole = |s: RwSignal<String>, what: &str| {
            s.get_untracked()
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("{what} must be a whole number."))
        };
        let built = (|| {
            Ok::<_, String>(Settings {
                sessions_per_week: whole(sessions, "Sessions a week")?,
                gym_days: days.get_untracked(),
                drinks_limit: super::number(&drinks.get_untracked())?,
                sex: Sex::from_id(&sex.get_untracked()),
                birth_year: match born.get_untracked().trim() {
                    "" => None,
                    _ => Some(whole(born, "The year of birth")?),
                },
                height_cm: super::number(&height.get_untracked())?,
                goal: BodyGoal::from_id(&goal.get_untracked()).unwrap_or_default(),
                // The rest is kept as it is: it is set in the Settings app.
                ..settings.clone()
            })
        })();
        match built {
            Ok(settings) => send::<Settings>(
                "move_save_settings",
                json!({ "settings": settings }),
                error,
                move |_| saved.set(true),
            ),
            Err(why) => error.set(Some(why)),
        }
    };
    view! {
        <div class="grid gap-5">
            <div class=FIELD_ROW>
                <Field label="Gym sessions a week" id="plan-sessions" class="basis-44">
                    <Input value=sessions id="plan-sessions" kind="number" min="1" max="14" />
                </Field>
                <div class="grid gap-1.5">
                    <span class="text-sm font-medium">"Planned days"</span>
                    <div class=CHIPS role="group" aria-label="Planned gym days">
                        {DAYS.iter().enumerate().map(|(i, name)| {
                            let day = i as u8 + 1;
                            let on = move || days.with(|d| d.contains(&day));
                            view! {
                                <button
                                    type="button"
                                    aria-pressed=move || on().to_string()
                                    class=move || step_class(if on() { StepState::Current } else { StepState::Upcoming })
                                    on:click=move |_| days.update(|d| {
                                        if d.contains(&day) { d.retain(|x| *x != day) } else { d.push(day) }
                                    })
                                >
                                    {*name}
                                </button>
                            }
                        }).collect_view()}
                    </div>
                </div>
            </div>
            <div class=FIELD_ROW>
                <Field label="Drinks a week, at most" id="plan-drinks" class="max-w-sm basis-40 flex-1" hint="Standard drinks of alcohol; one is about 10 g of alcohol.">
                    <Input value=drinks id="plan-drinks" kind="number" min="0" placeholder="No limit" />
                </Field>
            </div>
            <div class="grid gap-3 border-t border-line pt-5">
                <span class="text-sm font-medium">"What you are after, and you"</span>
                <div class=FIELD_ROW>
                    <Field label="Goal" id="plan-goal" class="basis-44 flex-1" hint="Decides how much energy and protein you need, and how strict the treats are.">
                        <Select value=goal options=goals id="plan-goal" />
                    </Field>
                    <Field label="Sex" id="plan-sex" class="basis-32 flex-1" hint="For the resting energy equation, which differs between the sexes.">
                        <Select value=sex options=sexes id="plan-sex" />
                    </Field>
                    <Field label="Born in" id="plan-born" class="basis-28 flex-1">
                        <Input value=born id="plan-born" kind="number" min="1900" max="2100" placeholder="1990" />
                    </Field>
                    <Field label="Height, cm" id="plan-height" class="basis-28 flex-1">
                        <Input value=height id="plan-height" kind="number" min="100" max="250" placeholder="180" />
                    </Field>
                </div>
                <p class=HINT>
                    "With your weight (Body), your gym sessions and the watch, these set what you need to eat: Food & drink → For your goal. A body scan's fat-free mass is used instead of sex, age and height when there is one."
                </p>
            </div>
            <p class=HINT>"The gym and measuring reminders, the week on Telegram and the Mistral models are in Settings → Move."</p>
            <div class=ACTIONS>
                <Button on_click=Callback::new(save)>"Save the plan"</Button>
                {move || saved.get().then(|| view! { <span class=HINT role="status">"Saved."</span> })}
            </div>
            <Refusal error />
        </div>
    }
}

/// The phone's way in: the address and token its health app posts to.
#[component]
fn PhoneConnection(received: Option<(String, u32)>) -> impl IntoView {
    let access = RwSignal::new(None::<HookAccess>);
    let error = RwSignal::new(None::<String>);
    let copied = RwSignal::new(false);
    let ask = move |cmd: &'static str| {
        spawn_local(async move {
            match crate::api::invoke::<HookAccess>(cmd, &json!({})).await {
                Ok(now) => {
                    error.set(None);
                    copied.set(false);
                    access.set(Some(now));
                }
                Err(why) => error.set(Some(why)),
            }
        });
    };
    ask("move_hook_access");
    let address = if in_app() {
        "<this server's address>/move/health-hook".to_owned()
    } else {
        format!("{}/move/health-hook", js::origin())
    };
    view! {
        <div class="grid gap-3">
            <ol class="m-0 grid list-decimal gap-1 pl-5 text-sm text-fg-muted">
                <li>"Samsung Health → Settings → Health Connect: allow it to share steps, sleep, heart rate, exercise, weight and body composition."</li>
                <li>"Install HC Webhook from Google Play and let it read those from Health Connect."</li>
                <li>"In HC Webhook add a webhook with the address below and one header: Authorization, with the value \"Bearer \" followed by the token."</li>
                <li>"Let it sync on an interval and take it out of battery saving. It sends only what is new; sending something twice changes nothing here."</li>
            </ol>
            <div class="grid gap-1 text-sm">
                <span class="font-medium">"Address"</span>
                <code class="break-all rounded-lg border border-line px-3 py-2">{address}</code>
            </div>
            {move || access.get().map(|a| match a.token {
                Some(token) => {
                    let value = format!("Bearer {token}");
                    let shown = value.clone();
                    view! {
                        <div class="grid gap-1 text-sm" role="status">
                            <span class="font-medium">"Token (shown this once; copy it into the header now)"</span>
                            <code class="break-all rounded-lg border border-line px-3 py-2">{shown}</code>
                            <div class=ACTIONS>
                                <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| {
                                    js::copy_text(&value);
                                    copied.set(true);
                                })>
                                    {move || if copied.get() { "Copied" } else { "Copy the header value" }}
                                </Button>
                            </div>
                        </div>
                    }.into_any()
                }
                None => view! {
                    <p class=HINT>
                        {if a.token_set { "A token exists. A new one stops the old one working." } else { "No token yet: nothing can be sent until you make one." }}
                    </p>
                }.into_any(),
            })}
            <div class=ACTIONS>
                <Button variant=Variant::Secondary on_click=Callback::new(move |_| ask("move_hook_new_token"))>
                    {move || if access.get().is_some_and(|a| a.token_set) { "Make a new token" } else { "Make a token" }}
                </Button>
                <span class=HINT role="status">
                    {match received {
                        Some((at, records)) => format!("Last delivery {at}: {records} records."),
                        None => "Nothing received yet.".to_owned(),
                    }}
                </span>
            </div>
            <p class=HINT>
                "The token opens only this address, never the app. Through giedriusathome.com the address must be let past the Cloudflare login (a Bypass rule for /move/health-hook); with Tailscale on the phone, use the server's Tailscale address instead."
            </p>
            <Refusal error />
        </div>
    }
}

#[component]
fn WatchCard() -> impl IntoView {
    let app = state();
    let watch = load::<Watch, _>("move_watch", move || {
        app.revision.track();
        json!({})
    });
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>"Watch data"</CardTitle>
                    <CardDescription>
                        "Samsung Health has no login a server can use, so the phone sends the watch's data itself: Samsung Health syncs to Health Connect, and a small app posts what is new to this server."
                    </CardDescription>
                </div>
            </CardHeader>
            <div class="grid gap-4">
                {move || match watch.data.get() {
                    None => view! { <Skeleton class="h-24 rounded-xl" /> }.into_any(),
                    Some(Err(why)) => view! { <p class=MUTED>{why}</p> }.into_any(),
                    Some(Ok(w)) => {
                        let dash = || "–".to_owned();
                        let received = w.received_at.clone().map(|at| (at, w.received_records));
                        let empty = w.days.is_empty() && w.sessions.is_empty();
                        view! {
                            <PhoneConnection received />
                            {empty.then(|| view! { <p class=MUTED>"No watch data yet."</p> })}
                            {(!w.days.is_empty()).then(|| view! {
                            <div class=TABLE_CONTAINER>
                                <table class=TABLE>
                                    <thead><tr>
                                        <th class=TH>"Day"</th>
                                        <th class=TH_NUM>"Steps"</th>
                                        <th class=TH_NUM>"Active kcal"</th>
                                        <th class=TH_NUM>"Sleep"</th>
                                        <th class=TH_NUM>"Resting pulse"</th>
                                    </tr></thead>
                                    <tbody>
                                        {w.days.into_iter().take(14).map(|d| view! {
                                            <tr class=TROW>
                                                <td class=TCELL>{day_label(&d.date)}</td>
                                                <td class=TCELL_NUM>{d.steps.map(|s| s.to_string()).unwrap_or_else(dash)}</td>
                                                <td class=TCELL_NUM>{d.active_kcal.map(number).unwrap_or_else(dash)}</td>
                                                <td class=TCELL_NUM>{d.sleep_minutes.map(|m| format!("{} h {:02}", m / 60, m % 60)).unwrap_or_else(dash)}</td>
                                                <td class=TCELL_NUM>{d.resting_hr.map(|h| h.to_string()).unwrap_or_else(dash)}</td>
                                            </tr>
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            </div>
                            })}
                            {(!w.sessions.is_empty()).then(|| view! {
                                <div class="grid gap-1">
                                    <span class="text-sm font-medium">"Sessions the watch recorded"</span>
                                    <ul class="m-0 list-none p-0">
                                        {w.sessions.into_iter().take(12).map(|s| view! {
                                            <li class="flex justify-between gap-3 border-t border-line py-1.5 text-sm first:border-t-0">
                                                <span>{s.kind}</span>
                                                <span class="tabular-nums text-fg-muted">{format!("{} · {} min", day_label(&s.date), s.minutes)}</span>
                                            </li>
                                        }).collect_view()}
                                    </ul>
                                </div>
                            })}
                        }.into_any()
                    }
                }}
            </div>
        </Card>
    }
}

#[component]
pub fn Plan() -> impl IntoView {
    // Read once: reloading after a save would put typed text back.
    let settings = load::<Settings, _>("move_settings", || json!({}));
    view! {
        <div class=SECTION_GRID>
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"The plan"</CardTitle>
                        <CardDescription>"How often you mean to go, and how much you mean to drink at most."</CardDescription>
                    </div>
                </CardHeader>
                {move || match settings.data.get() {
                    None => view! { <Skeleton class="h-56 rounded-xl" /> }.into_any(),
                    Some(Err(why)) => view! { <Unavailable why /> }.into_any(),
                    Some(Ok(settings)) => view! { <PlanForm settings /> }.into_any(),
                }}
            </Card>
            <WatchCard />
        </div>
    }
}
