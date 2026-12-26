//! What Settings has of Move's: its reminders, the week on Telegram, the
//! models it asks and the weight forecast. Each is a panel that saves only
//! its own fields. What Move plans (sessions a week, the days, the drinks
//! limit) is on its own Plan screen.

use leptos::prelude::*;
use leptos::task::spawn_local;
use move_types::Settings;
use serde_json::json;

use crate::api::{self, load};
use crate::ds::patterns::{ACTIONS, FIELD_ROW, HINT, MUTED};
use crate::ds::{
    Button, Card, CardDescription, CardHeader, CardTitle, Field, Heading, Input, Select, Skeleton,
    Switch, Variant,
};
use crate::moves::Refusal;

const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

fn week_days() -> Signal<Vec<(String, String)>> {
    Signal::derive(|| {
        DAYS.iter()
            .enumerate()
            .map(|(i, name)| ((i + 1).to_string(), (*name).to_owned()))
            .collect()
    })
}

/// A whole number typed in a field, or what is wrong with it.
fn whole(typed: RwSignal<String>, what: &str) -> Result<u32, String> {
    typed
        .get_untracked()
        .trim()
        .parse()
        .map_err(|_| format!("{what} must be a whole number."))
}

/// `whole` for a day or an hour; one too large is left for the server to refuse.
fn small(typed: RwSignal<String>, what: &str) -> Result<u8, String> {
    whole(typed, what).map(|n| u8::try_from(n).unwrap_or(u8::MAX))
}

/// `form` with Move's settings, read once: reading again after a save would
/// put typed text back.
fn with_settings(form: impl Fn(Settings) -> AnyView + Send + Sync + 'static) -> impl IntoView {
    let settings = load::<Settings, _>("move_settings", || json!({}));
    move || match settings.data.get() {
        None => view! { <Skeleton class="h-56 rounded-xl" /> }.into_any(),
        Some(Err(why)) => view! {
            <Card><p class=MUTED>{format!("Move's data lives on the server. {why}")}</p></Card>
        }
        .into_any(),
        Some(Ok(settings)) => form(settings),
    }
}

/// The save of one panel.
#[derive(Clone, Copy)]
struct Saving {
    apply: Callback<Settings, Result<Settings, String>>,
    error: RwSignal<Option<String>>,
    saved: RwSignal<bool>,
    busy: RwSignal<bool>,
}

impl Saving {
    /// `apply` writes the panel's fields into the settings.
    fn new(apply: impl Fn(&mut Settings) -> Result<(), String> + Send + Sync + 'static) -> Self {
        Self {
            apply: Callback::new(move |mut s: Settings| apply(&mut s).map(|()| s)),
            error: RwSignal::new(None),
            saved: RwSignal::new(false),
            busy: RwSignal::new(false),
        }
    }

    /// The settings are read again first: another panel may have saved since.
    fn run(self) {
        self.saved.set(false);
        self.busy.set(true);
        spawn_local(async move {
            let done = async {
                let now = api::invoke::<Settings>("move_settings", &json!({})).await?;
                let settings = self.apply.run(now)?;
                api::invoke::<Settings>("move_save_settings", &json!({ "settings": settings }))
                    .await
            }
            .await;
            self.saved.try_set(done.is_ok());
            self.error.try_set(done.err());
            self.busy.try_set(false);
        });
    }
}

#[component]
fn SaveRow(save: Saving) -> impl IntoView {
    view! {
        <div class="mt-4 grid gap-3">
            <div class=ACTIONS>
                <Button on_click=Callback::new(move |_| save.run()) disabled=Signal::derive(move || save.busy.get())>"Save"</Button>
                {move || save.saved.get().then(|| view! { <span class=HINT role="status">"Saved."</span> })}
            </div>
            <Refusal error=save.error />
        </div>
    }
}

/// Asks whether the owner wants to go, after days off.
#[component]
pub fn GymReminder() -> impl IntoView {
    with_settings(|settings| {
        let reminder = RwSignal::new(settings.reminder);
        let after = RwSignal::new(settings.reminder_after_days.to_string());
        let hour = RwSignal::new(settings.reminder_hour.to_string());
        let zone = RwSignal::new(settings.timezone);
        let save = Saving::new(move |s| {
            s.reminder = reminder.get_untracked();
            s.reminder_after_days = whole(after, "The days off")?;
            s.reminder_hour = small(hour, "The hour")?;
            s.timezone = zone.get_untracked();
            Ok(())
        });
        view! {
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"Gym reminder"</CardTitle>
                        <CardDescription>"A notification that asks whether you want to go."</CardDescription>
                    </div>
                </CardHeader>
                <div class="grid gap-3">
                    <label class="flex items-center gap-3 text-sm font-medium">
                        <Switch checked=reminder.into() on_change=Callback::new(move |on| reminder.set(on)) label="Gym reminder" />
                        "Ask me if I want to go to the gym"
                    </label>
                    <div class=FIELD_ROW>
                        <Field label="After days off" id="move-after" class="basis-36">
                            <Input value=after id="move-after" kind="number" min="1" max="60" />
                        </Field>
                        <Field label="At hour (0–23)" id="move-hour" class="basis-36">
                            <Input value=hour id="move-hour" kind="number" min="0" max="23" />
                        </Field>
                        <Field label="Time zone" id="move-zone" class="min-w-0 flex-1 basis-48">
                            <Input value=zone id="move-zone" />
                        </Field>
                    </div>
                    <p class=HINT>
                        "At most one a day, also on a planned day you have not been yet. It arrives on every phone with notifications on: Phone notifications, above."
                    </p>
                </div>
                <SaveRow save />
            </Card>
        }
        .into_any()
    })
}

/// Says once a week what is due to be measured.
#[component]
pub fn MeasuringReminder() -> impl IntoView {
    with_settings(|settings| {
        let measure = RwSignal::new(settings.measure_reminder);
        let measure_day = RwSignal::new(settings.measure_day.to_string());
        let measure_hour = RwSignal::new(settings.measure_hour.to_string());
        let scan_weeks = RwSignal::new(settings.scan_every_weeks.to_string());
        let week_days = week_days();
        let save = Saving::new(move |s| {
            s.measure_reminder = measure.get_untracked();
            s.measure_day = small(measure_day, "The measuring day")?;
            s.measure_hour = small(measure_hour, "The measuring hour")?;
            s.scan_every_weeks = whole(scan_weeks, "The weeks between scans")?;
            Ok(())
        });
        view! {
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"Measuring reminder"</CardTitle>
                        <CardDescription>"Once a week, in the morning: what is due to be measured."</CardDescription>
                    </div>
                </CardHeader>
                <div class="grid gap-3">
                    <label class="flex items-center gap-3 text-sm font-medium">
                        <Switch checked=measure.into() on_change=Callback::new(move |on| measure.set(on)) label="Measuring reminder" />
                        "Remind me to measure"
                    </label>
                    <div class=FIELD_ROW>
                        <Field label="On" id="move-measure-day" class="basis-40">
                            <Select value=measure_day options=week_days id="move-measure-day" />
                        </Field>
                        <Field label="At hour (0–23)" id="move-measure-hour" class="basis-36">
                            <Input value=measure_hour id="move-measure-hour" kind="number" min="0" max="23" />
                        </Field>
                        <Field label="Body scan every (weeks)" id="move-scan-weeks" class="basis-44">
                            <Input value=scan_weeks id="move-scan-weeks" kind="number" min="1" max="52" />
                        </Field>
                    </div>
                    <p class=HINT>
                        "It names only what is due: weight and body composition on the watch (before you eat, the same way every week) and the waist when the last is a week old, a body scan when the last is that many weeks old. Nothing due, nothing sent."
                    </p>
                </div>
                <SaveRow save />
            </Card>
        }
        .into_any()
    })
}

/// Where the weight is going.
#[component]
pub fn WeightForecast() -> impl IntoView {
    with_settings(|settings| {
        let forecast = RwSignal::new(settings.forecast);
        let save = Saving::new(move |s| {
            s.forecast = forecast.get_untracked();
            Ok(())
        });
        view! {
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"Weight forecast"</CardTitle>
                        <CardDescription>"Where the weight is in four weeks, on Food under \"Weight a week\"."</CardDescription>
                    </div>
                </CardHeader>
                <div class="grid gap-3">
                    <label class="flex items-center gap-3 text-sm font-medium">
                        <Switch checked=forecast.into() on_change=Callback::new(move |on| forecast.set(on)) label="Weight forecast" />
                        "Forecast my weight"
                    </label>
                    <p class=HINT>
                        "Worth turning on after about two months of weighings: it needs twenty of them over eight weeks. Made once a day. The time-series model Money forecasts with is asked too, and its answer is used only when it was closer than the fitted line on the last two weeks; otherwise the line answers."
                    </p>
                </div>
                <SaveRow save />
            </Card>
        }
        .into_any()
    })
}

/// The newsletter of the last seven days.
#[component]
pub fn WeekOnTelegram() -> impl IntoView {
    with_settings(|settings| {
        let newsletter = RwSignal::new(settings.newsletter);
        let newsletter_day = RwSignal::new(settings.newsletter_day.to_string());
        let newsletter_hour = RwSignal::new(settings.newsletter_hour.to_string());
        let week_days = week_days();
        let sent = RwSignal::new(None::<String>);
        let send_error = RwSignal::new(None::<String>);
        let sending = RwSignal::new(false);
        let send_now = move |_| {
            sending.set(true);
            sent.set(None);
            spawn_local(async move {
                match api::invoke::<String>("move_newsletter_now", &json!({})).await {
                    Ok(done) => {
                        send_error.set(None);
                        sent.set(Some(done));
                    }
                    Err(why) => send_error.set(Some(why)),
                }
                sending.set(false);
            });
        };
        let save = Saving::new(move |s| {
            s.newsletter = newsletter.get_untracked();
            s.newsletter_day = small(newsletter_day, "The day")?;
            s.newsletter_hour = small(newsletter_hour, "The hour")?;
            Ok(())
        });
        view! {
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"The week on Telegram"</CardTitle>
                        <CardDescription>"A newsletter of the last seven days: gym against the plan and new bests, the kinds of food, alcohol, body and watch."</CardDescription>
                    </div>
                </CardHeader>
                <div class="grid gap-3">
                    <label class="flex items-center gap-3 text-sm font-medium">
                        <Switch checked=newsletter.into() on_change=Callback::new(move |on| newsletter.set(on)) label="The week on Telegram" />
                        "Send me the week on Telegram"
                    </label>
                    <div class=FIELD_ROW>
                        <Field label="On" id="move-newsletter-day" class="basis-40">
                            <Select value=newsletter_day options=week_days id="move-newsletter-day" />
                        </Field>
                        <Field label="At hour (0–23)" id="move-newsletter-hour" class="basis-36">
                            <Input value=newsletter_hour id="move-newsletter-hour" kind="number" min="0" max="23" />
                        </Field>
                        <Button variant=Variant::Secondary disabled=sending on_click=Callback::new(send_now)>
                            {move || if sending.get() { "Sending…" } else { "Send it now" }}
                        </Button>
                    </div>
                    {move || sent.get().map(|done| view! { <span class=HINT role="status">{done}</span> })}
                    <Refusal error=send_error />
                    <p class=HINT>
                        "Gisel or Rafael writes the opening and the closing, whoever speaks Money's daily brief, from their own Telegram bot (see Daily voice brief). \"Send it now\" sends the week so far with the settings as saved."
                    </p>
                </div>
                <SaveRow save />
            </Card>
        }
        .into_any()
    })
}

/// The Mistral models that read what Move is given.
#[component]
pub fn Models() -> impl IntoView {
    with_settings(|settings| {
        let scan_model = RwSignal::new(settings.scan_model);
        let text_model = RwSignal::new(settings.text_model);
        let save = Saving::new(move |s| {
            s.scan_model = scan_model.get_untracked();
            s.text_model = text_model.get_untracked();
            Ok(())
        });
        view! {
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"Mistral models"</CardTitle>
                        <CardDescription>"Which models read what you give Move. The key is the Mistral one in Keys."</CardDescription>
                    </div>
                </CardHeader>
                <div class=FIELD_ROW>
                    <Field label="Model that reads scan sheets" id="move-scan-model" class="min-w-0 flex-1 basis-56" hint="One that can read pictures.">
                        <Input value=scan_model id="move-scan-model" />
                    </Field>
                    <Field label="Model that reads what you type" id="move-text-model" class="min-w-0 flex-1 basis-56" hint="Sorts what you ate into kinds of food, turns a described gym session into exercises and writes the week on Telegram. A small one does.">
                        <Input value=text_model id="move-text-model" />
                    </Field>
                </div>
                <SaveRow save />
            </Card>
        }
        .into_any()
    })
}
