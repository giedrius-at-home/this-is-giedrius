//! Settings: the third app of "This is Giedrius". Everything the owner
//! sets, in one place: what every app shares (the Mistral key, phone
//! notifications, the data, updates), what Money needs and what Move needs.
//! Money's panels are the ones that were under Money → Manage → Settings;
//! Move's are the reminder, the week on Telegram and the models that were
//! on its Plan screen.

use leptos::prelude::*;
use leptos::task::spawn_local;
use move_types::Settings as MoveSettings;
use serde_json::json;

use crate::api::{self, load};
use crate::ds::patterns::{ACTIONS, FIELD_ROW, HINT, MUTED, SECTION_GRID, TAB_SCROLL};
use crate::ds::{
    Button, Card, CardDescription, CardHeader, CardTitle, Eyebrow, Field, Heading, Icon, Input,
    Lucide, SegmentedControl, Select, Size, Skeleton, Switch, Variant, button_class, cn,
};
use crate::moves::Refusal;
use crate::{AppState, layout, pages};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    General,
    Money,
    Move,
}

impl Section {
    const ALL: [Self; 3] = [Self::General, Self::Money, Self::Move];

    fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Money => "Money",
            Self::Move => "Move",
        }
    }
}

/// The Settings app: header, the three sections and the chosen one.
#[component]
pub fn Settings(on_home: Callback<()>) -> impl IntoView {
    // Money's panels read its state and its saved layout (their folds).
    let app = AppState::new();
    provide_context(app);
    provide_context(layout::LayoutState::load());
    let section = expect_context::<RwSignal<Section>>();
    // The preferences list the report's categories, so they wait for it.
    let report_read = Memo::new(move |_| app.report.data.with(Option::is_some));
    view! {
        <div class="app-surface h-full overflow-y-auto font-sans text-fg">
            <div class="fixed inset-x-0 top-0 z-40 hidden h-10 [.glass_&]:block" data-tauri-drag-region=""></div>
            <div class="w-full min-w-0 px-4 pb-[calc(3rem+env(safe-area-inset-bottom))] pt-[calc(3rem+env(safe-area-inset-top))] sm:px-8 sm:pt-[calc(3.5rem+env(safe-area-inset-top))] xl:px-12">
                <div class="mb-6 flex items-start justify-between gap-4 sm:mb-7 sm:items-center" data-tauri-drag-region="">
                    <div class="min-w-0" data-tauri-drag-region="">
                        <Eyebrow level=Heading::P>"Settings"</Eyebrow>
                        <h1 class="mt-1.5 text-display font-semibold leading-none tracking-tight">"Your settings"</h1>
                        <p class="mt-2 text-xs text-fg-muted">"For every app, for Money and for Move."</p>
                    </div>
                    <button
                        type="button"
                        class=cn([button_class(Variant::Secondary, Size::Md).as_str(), "size-9 px-0 sm:size-auto sm:h-10 sm:px-4"])
                        aria-label="All apps"
                        on:click=move |_| on_home.run(())
                    >
                        <Lucide icon=Icon::House size=15 />
                        <span class="sr-only sm:not-sr-only">"All apps"</span>
                    </button>
                </div>
                <div class=TAB_SCROLL>
                    <SegmentedControl
                        label="Settings for"
                        class="w-max"
                        value=Signal::derive(move || section.get().label().to_owned())
                        on_change=Callback::new(move |v: String| {
                            if let Some(s) = Section::ALL.into_iter().find(|s| s.label() == v) {
                                section.set(s);
                            }
                        })
                        items=Section::ALL.iter().map(|s| (s.label().to_owned(), s.label().to_owned())).collect()
                    />
                </div>
                <div class="page-stack mt-0 min-w-0">
                    {move || match section.get() {
                        Section::Move => view! { <MoveSection /> }.into_any(),
                        _ if !report_read.get() => view! { <Skeleton class="h-56 rounded-xl" /> }.into_any(),
                        Section::General => pages::manage::GeneralSettings().into_any(),
                        Section::Money => pages::manage::MoneySettings().into_any(),
                    }}
                </div>
            </div>
        </div>
    }
}

#[component]
fn MoveSection() -> impl IntoView {
    // Read once: reloading after a save would put typed text back.
    let settings = load::<MoveSettings, _>("move_settings", || json!({}));
    view! {
        <div class=SECTION_GRID>
            {move || match settings.data.get() {
                None => view! { <Skeleton class="h-56 rounded-xl" /> }.into_any(),
                Some(Err(why)) => view! {
                    <Card><p class=MUTED>{format!("Move's data lives on the server. {why}")}</p></Card>
                }.into_any(),
                Some(Ok(settings)) => view! { <MoveForm settings /> }.into_any(),
            }}
        </div>
    }
}

const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// The gym reminder, the week on Telegram and the models Move asks. What Move plans (sessions a
/// week, the days, the drinks limit) stays on its own Plan screen and is
/// saved back untouched.
#[component]
fn MoveForm(settings: MoveSettings) -> impl IntoView {
    let reminder = RwSignal::new(settings.reminder);
    let after = RwSignal::new(settings.reminder_after_days.to_string());
    let hour = RwSignal::new(settings.reminder_hour.to_string());
    let zone = RwSignal::new(settings.timezone.clone());
    let newsletter = RwSignal::new(settings.newsletter);
    let newsletter_day = RwSignal::new(settings.newsletter_day.to_string());
    let newsletter_hour = RwSignal::new(settings.newsletter_hour.to_string());
    let measure = RwSignal::new(settings.measure_reminder);
    let measure_day = RwSignal::new(settings.measure_day.to_string());
    let measure_hour = RwSignal::new(settings.measure_hour.to_string());
    let scan_weeks = RwSignal::new(settings.scan_every_weeks.to_string());
    let forecast = RwSignal::new(settings.forecast);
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
    let week_days = Signal::derive(|| {
        DAYS.iter()
            .enumerate()
            .map(|(i, name)| ((i + 1).to_string(), (*name).to_owned()))
            .collect::<Vec<_>>()
    });
    let scan_model = RwSignal::new(settings.scan_model.clone());
    let text_model = RwSignal::new(settings.text_model.clone());
    // What the last save answered: the rest of it is sent back as it is.
    let kept = StoredValue::new(settings);
    let error = RwSignal::new(None::<String>);
    let saved = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let save = move |_| {
        saved.set(false);
        let whole = |s: RwSignal<String>, what: &str| {
            s.get_untracked()
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("{what} must be a whole number."))
        };
        let built = (|| {
            Ok::<_, String>(MoveSettings {
                timezone: zone.get_untracked(),
                reminder: reminder.get_untracked(),
                reminder_after_days: whole(after, "The days off")?,
                reminder_hour: u8::try_from(whole(hour, "The hour")?).unwrap_or(u8::MAX),
                scan_model: scan_model.get_untracked(),
                text_model: text_model.get_untracked(),
                newsletter: newsletter.get_untracked(),
                newsletter_day: u8::try_from(whole(newsletter_day, "The day")?).unwrap_or(u8::MAX),
                newsletter_hour: u8::try_from(whole(newsletter_hour, "The hour")?)
                    .unwrap_or(u8::MAX),
                measure_reminder: measure.get_untracked(),
                forecast: forecast.get_untracked(),
                measure_day: u8::try_from(whole(measure_day, "The measuring day")?)
                    .unwrap_or(u8::MAX),
                measure_hour: u8::try_from(whole(measure_hour, "The measuring hour")?)
                    .unwrap_or(u8::MAX),
                scan_every_weeks: whole(scan_weeks, "The weeks between scans")?,
                ..kept.get_value()
            })
        })();
        let settings = match built {
            Ok(settings) => settings,
            Err(why) => return error.set(Some(why)),
        };
        busy.set(true);
        spawn_local(async move {
            let args = json!({ "settings": settings });
            match api::invoke::<MoveSettings>("move_save_settings", &args).await {
                Ok(now) => {
                    kept.set_value(now);
                    error.set(None);
                    saved.set(true);
                }
                Err(why) => error.set(Some(why)),
            }
            busy.set(false);
        });
    };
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
                    "At most one a day, also on a planned day you have not been yet. It arrives on every phone with notifications on: General → Phone notifications."
                </p>
            </div>
        </Card>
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
        </Card>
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
        </Card>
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
                    "Gisel or Rafael writes the opening and the closing, whoever speaks Money's daily brief, from their own Telegram bot: Money → Daily voice brief. \"Send it now\" sends the week so far with the settings as saved."
                </p>
            </div>
        </Card>
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>"Mistral models"</CardTitle>
                    <CardDescription>"Which models read what you give Move. The key is the one saved in General → AI (Mistral)."</CardDescription>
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
        </Card>
        <div class=ACTIONS>
            <Button on_click=Callback::new(save) disabled=Signal::derive(move || busy.get())>"Save Move's settings"</Button>
            {move || saved.get().then(|| view! { <span class=HINT role="status">"Saved."</span> })}
        </div>
        <Refusal error />
    }
}
