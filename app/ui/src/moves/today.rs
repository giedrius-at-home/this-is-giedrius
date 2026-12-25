//! Move → Today: the day at a glance. The figures of the gym, the food
//! and the body; a quick log for a food, a workout or a weighing without
//! leaving the page; how the day's food is going; today's workout; and
//! the weeks against the plan. On the measuring day, while something is
//! due, it says so once in a box over the page.

use std::sync::Arc;

use leptos::prelude::*;
use move_types::{Today as Report, number, sets_text};
use serde_json::json;

use super::{Refusal, Tab, day_label, js, send, state};
use crate::api::{Loaded, load};
use crate::ds::charts::{BarChart, Series};
use crate::ds::patterns::{ACTIONS, FIELD_ROW, HINT, MUTED, ROW_LIST};
use crate::ds::{
    Button, Card, CardDescription, CardHeader, CardTitle, Field, Heading, Input, METRIC_STRIP,
    Metric, Popup, Size, Skeleton, Variant,
};
use crate::layout::{Initial, PanelDef};

/// Where this device keeps the day the measuring box was last answered.
const MEASURE_SAID: &str = "move.measure_said";

/// Shown when Move's commands do not answer: the Mac app on its own data
/// has no Move; it lives on the server.
#[component]
pub fn Unavailable(why: String) -> impl IntoView {
    view! { <crate::shell::ServerOnly app="Move" why /> }
}

fn metrics(t: Report) -> impl IntoView + use<> {
    let off = match t.days_since_gym {
        None => "No workout yet".to_owned(),
        Some(0) => "Went today".to_owned(),
        Some(1) => "1 day".to_owned(),
        Some(n) => format!("{n} days"),
    };
    let mut off_facts = Vec::new();
    if let Some(last) = &t.last_gym {
        off_facts.push(("Last workout".to_owned(), day_label(last)));
    }
    if t.planned_today && t.workout.is_none() {
        off_facts.push(("Today".to_owned(), "Planned gym day".to_owned()));
    }
    let left = t.week_target.saturating_sub(t.week_sessions);
    let mut week_facts = Vec::new();
    if let Some(event) = &t.gym_rest {
        off_facts.push(("Plan".to_owned(), format!("Rests: {event}")));
    } else {
        week_facts.push((
            "Still to go".to_owned(),
            if left == 0 {
                "Plan met".to_owned()
            } else {
                left.to_string()
            },
        ));
    }
    if t.streak_weeks > 0 {
        week_facts.push((
            "Weeks on plan in a row".to_owned(),
            t.streak_weeks.to_string(),
        ));
    }
    let weight = t.weight.clone();
    let weight_facts = match (&t.weight, &t.weight_before) {
        (Some(now), Some(before)) => {
            let change = now.value - before.value;
            vec![
                ("Measured".to_owned(), day_label(&now.date)),
                (
                    format!("Since {}", day_label(&before.date)),
                    format!(
                        "{}{} kg",
                        if change > 0.0 { "+" } else { "" },
                        number(change)
                    ),
                ),
            ]
        }
        (Some(now), None) => vec![("Measured".to_owned(), day_label(&now.date))],
        _ => Vec::new(),
    };
    let drinks_facts = match t.drinks_limit {
        Some(limit) => vec![
            ("Today".to_owned(), number(t.drinks_today)),
            ("Weekly limit".to_owned(), number(limit)),
        ],
        None => vec![("Today".to_owned(), number(t.drinks_today))],
    };
    let food_facts = if t.food_kinds.is_empty() {
        Vec::new()
    } else {
        vec![(
            "Kinds".to_owned(),
            t.food_kinds
                .iter()
                .map(|k| move_types::food_kind_label(k))
                .collect::<Vec<_>>()
                .join(", "),
        )]
    };
    let app = state();
    let watch = t.watch.clone();
    let due = t.measure_due.clone();
    let unlogged = t.unlogged.clone();
    view! {
        {unlogged.map(|s| view! {
            <p class="text-sm text-fg-muted">
                {format!("The watch recorded {} ({} min) today. It counts as trained; log it to keep the exercises.", s.kind.to_lowercase(), s.minutes)}
            </p>
        })}
        {(!due.is_empty()).then(|| view! {
            <p class="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-fg-muted">
                {format!("Due to measure: {}.", due.join("; ").to_lowercase())}
                <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| app.go(Tab::Body))>"Measure"</Button>
            </p>
        })}
        <div class=METRIC_STRIP>
            <Metric label="Off the gym" facts=off_facts>{off}</Metric>
            <Metric label="This week" facts=week_facts>
                {format!("{} of {}", t.week_sessions, t.week_target)}
            </Metric>
            <Metric label="Food today" facts=food_facts>
                {match t.food_entries { 0 => "Nothing logged".to_owned(), 1 => "1 entry".to_owned(), n => format!("{n} entries") }}
            </Metric>
            <Metric label="Drinks this week" facts=drinks_facts>{number(t.drinks_week)}</Metric>
            {weight.map(|w| view! {
                <Metric label="Weight" facts=weight_facts>{format!("{} kg", number(w.value))}</Metric>
            })}
            {watch.and_then(|w| w.steps).map(|steps| view! {
                <Metric label="Steps today">{steps.to_string()}</Metric>
            })}
        </div>
    }
}

/// What a quick log just did, said under its form.
fn said(done: RwSignal<Option<&'static str>>) -> impl IntoView {
    move || {
        done.get()
            .map(|what| view! { <p class=HINT role="status">{what}</p> })
    }
}

/// A food, a workout or a weighing logged from Today, a line each. The
/// food line is cut into its foods and the workout read on the server,
/// as on their own pages; anything more goes there.
#[component]
fn QuickLog() -> impl IntoView {
    let app = state();
    let today = app.today.get_value();
    let (food, workout, weight) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let error = RwSignal::new(None::<String>);
    let done = RwSignal::new(None::<&'static str>);
    let busy = RwSignal::new(false);
    // A refusal ends the wait too.
    Effect::new(move |_| {
        if error.get().is_some() {
            busy.set(false);
        }
    });
    let begin = move || {
        done.set(None);
        busy.set(true);
    };
    let end = move |what: &'static str| {
        busy.set(false);
        done.set(Some(what));
    };
    let log_food = {
        let today = today.clone();
        move |_| {
            let name = food.get_untracked();
            if name.trim().is_empty() {
                return error.set(Some("Write what you ate or drank.".to_owned()));
            }
            begin();
            let entry = json!({ "food": {
                "id": "", "date": today, "name": name,
                "meal": super::food::meal_at(js::local_hour()),
            } });
            send::<move_types::Food>("move_save_food", entry, error, move |_| {
                food.set(String::new());
                end("Logged under Food & drink.");
            });
        }
    };
    let log_workout = {
        let today = today.clone();
        move |_| {
            let did = workout.get_untracked();
            if did.trim().is_empty() {
                return error.set(Some("Write what you did.".to_owned()));
            }
            begin();
            let answers =
                json!({ "answers": { "date": today, "kind": "", "did": did, "went": "" } });
            send::<move_types::Workout>("move_log_session", answers, error, move |_| {
                workout.set(String::new());
                end("Logged under Gym.");
            });
        }
    };
    let log_weight = move |_| {
        let kg = match super::number(&weight.get_untracked()) {
            Ok(Some(kg)) => kg,
            Ok(None) => return error.set(Some("Write your weight in kg.".to_owned())),
            Err(why) => return error.set(Some(why)),
        };
        begin();
        let draft = json!({ "draft": { "date": today, "values": [["Weight", "kg", kg]] } });
        send::<()>("move_save_measurements", draft, error, move |()| {
            weight.set(String::new());
            end("Weight saved under Body.");
        });
    };
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>"Quick log"</CardTitle>
                    <CardDescription>"For today, a line each. Amounts, sets and other measurements are on their own pages."</CardDescription>
                </div>
            </CardHeader>
            <div class="grid gap-4">
                <div class=FIELD_ROW>
                    <Field label="Food or drink" id="quick-food" class="min-w-0 flex-1 basis-56" hint="One food or a whole line: \"two eggs, a slice of bread and a coffee\" becomes a food each.">
                        <Input value=food id="quick-food" placeholder="Two eggs and a coffee" />
                    </Field>
                    <Button disabled=busy on_click=Callback::new(log_food)>"Add food"</Button>
                </div>
                <div class=FIELD_ROW>
                    <Field label="Workout" id="quick-workout" class="min-w-0 flex-1 basis-56" hint="What you did, as you would say it: the exercises with their sets and weights are read from it.">
                        <Input value=workout id="quick-workout" placeholder="Pull ups 3x8, curls 3x12 at 12.5 kg" />
                    </Field>
                    <Button disabled=busy on_click=Callback::new(log_workout)>"Add workout"</Button>
                </div>
                <div class=FIELD_ROW>
                    <Field label="Weight, kg" id="quick-weight" class="basis-36">
                        <Input value=weight id="quick-weight" kind="number" min="0" step="any" placeholder="80.5" />
                    </Field>
                    <Button disabled=busy on_click=Callback::new(log_weight)>"Save weight"</Button>
                </div>
                <Refusal error />
                {said(done)}
            </div>
        </Card>
    }
}

/// The panels of Today. A movable one reads its own data where its page is not around it.
pub const PANELS: &[PanelDef] = &[
    PanelDef {
        id: "today.figures",
        title: "The day at a glance",
        page: "today",
        movable: true,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || figures().into_any(),
        summary: None,
        shown: None,
    },
    PanelDef {
        id: "today.log",
        title: "Quick log",
        page: "today",
        movable: true,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || view! { <QuickLog /> }.into_any(),
        summary: None,
        shown: None,
    },
    PanelDef {
        id: "today.food",
        title: "Food today",
        page: "today",
        movable: true,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || food_today().into_any(),
        summary: None,
        shown: None,
    },
    PanelDef {
        id: "today.workout",
        title: "Today's workout",
        page: "today",
        movable: true,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || workout_today().into_any(),
        summary: None,
        shown: None,
    },
    PanelDef {
        id: "today.visits",
        title: "Gym visits a week",
        page: "today",
        movable: true,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || visits().into_any(),
        summary: None,
        shown: None,
    },
];

/// Today's report, read once for the page's panels.
#[derive(Clone, Copy)]
struct TodayReport(Loaded<Report>);

fn load_report() -> Loaded<Report> {
    let app = state();
    load("move_today", move || {
        app.revision.track();
        json!({ "date": app.today.get_value() })
    })
}

/// `f` of today's report; a skeleton while it first loads.
fn with_today(f: impl Fn(Report) -> AnyView + Send + Sync + 'static) -> impl IntoView {
    let report = use_context::<TodayReport>().map_or_else(load_report, |r| r.0);
    move || match report.data.get() {
        None => view! { <Skeleton class="h-24 rounded-xl" /> }.into_any(),
        Some(Err(why)) => view! { <p class=MUTED>{why}</p> }.into_any(),
        Some(Ok(t)) => f(t),
    }
}

fn figures() -> impl IntoView {
    with_today(|t| view! { <Card>{metrics(t)}</Card> }.into_any())
}

fn food_today() -> impl IntoView {
    let app = state();
    let today = RwSignal::new(app.today.get_value());
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>"Food today"</CardTitle>
                    <CardDescription>"How the day is going, what to change, and how much of your targets is met."</CardDescription>
                </div>
                <div class=ACTIONS>
                    <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| app.go(Tab::Food))>"Open Food & drink"</Button>
                </div>
            </CardHeader>
            <super::nutrition::DayPaceView date=today />
        </Card>
    }
}

fn workout_today() -> impl IntoView {
    let app = state();
    with_today(move |t| {
        let workout = t.workout;
        let logged = workout.is_some();
        view! {
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"Today's workout"</CardTitle>
                        <CardDescription>
                            {if logged { "Logged so far." } else { "Nothing logged today." }}
                        </CardDescription>
                    </div>
                    <div class=ACTIONS>
                        <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| app.go(Tab::Gym))>"Open Gym"</Button>
                    </div>
                </CardHeader>
                {workout.map(|w| view! {
                    <ul class=cn_list()>
                        {w.exercises.into_iter().map(|e| view! {
                            <li class=super::gym::SET_ROW>
                                <span class="min-w-0 font-medium break-words">{e.name.clone()}</span>
                                <span class=super::gym::SET_ROW_SETS>{sets_text(e.load, &e.sets)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                })}
            </Card>
        }
        .into_any()
    })
}

fn visits() -> impl IntoView {
    with_today(|t| {
        let categories: Vec<String> = t
            .weeks
            .iter()
            .map(|w| {
                day_label(&w.start)
                    .split_once(' ')
                    .map(|(_, d)| d.to_owned())
                    .unwrap_or_default()
            })
            .collect();
        let sessions = t
            .weeks
            .iter()
            .map(|w| Some(f64::from(w.sessions)))
            .collect();
        let target = f64::from(t.week_target);
        let plan = Series::new(1, "plan", "Plan", vec![Some(target); t.weeks.len()])
            .line(crate::ds::charts::Line::Dashed);
        let been = t.last_gym.is_some();
        view! {
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"Gym visits a week"</CardTitle>
                        <CardDescription>"The last 12 weeks against the plan; weeks start on Monday."</CardDescription>
                    </div>
                </CardHeader>
                {if been {
                    view! {
                        <BarChart
                            categories
                            series=vec![Series::new(0, "visits", "Visits", sessions)]
                            lines=vec![plan]
                            format=Arc::new(|v: f64| number(v))
                            height=200
                            y_axis_width=28
                            partial_last=true
                            table=true
                            label="Gym visits a week".to_owned()
                        />
                    }.into_any()
                } else {
                    view! { <p class=MUTED>"Log a workout and the weeks fill in here."</p> }.into_any()
                }}
            </Card>
        }
        .into_any()
    })
}

#[component]
pub fn Today() -> impl IntoView {
    let app = state();
    let report = load_report();
    provide_context(TodayReport(report));
    // The measuring box is answered once a day on this device.
    let measure_said = RwSignal::new(js::remembered(MEASURE_SAID) == app.today.get_value());
    let answer_measure = move |measure: bool| {
        js::remember(MEASURE_SAID, &app.today.get_value());
        measure_said.set(true);
        if measure {
            app.go(Tab::Body);
        }
    };
    let measuring = move || {
        let due = report
            .data
            .get()
            .and_then(Result::ok)
            .filter(|t| t.measure_today)
            .map(|t| t.measure_due)
            .unwrap_or_default();
        (!due.is_empty() && !measure_said.get()).then(|| view! {
            <Popup
                title="Measuring day"
                description="Before you eat or drink, so the figures compare with last time."
                on_close=Callback::new(move |()| answer_measure(false))
            >
                <ul class="m-0 grid list-disc gap-1 pl-5 text-sm">
                    {due.into_iter().map(|what| view! { <li>{what}</li> }).collect_view()}
                </ul>
                <div class=ACTIONS>
                    <Button on_click=Callback::new(move |_| answer_measure(true))>"Measure now"</Button>
                    <Button variant=Variant::Secondary on_click=Callback::new(move |_| answer_measure(false))>"Later"</Button>
                </div>
            </Popup>
        })
    };
    view! {
        {measuring}
        {super::panels_of(Tab::Today, report)}
    }
}

fn cn_list() -> &'static str {
    ROW_LIST
}
