//! The tutor, as Learn shows it: the route and the gaps on the map (both
//! worked out by rules on the server), and a panel in a lesson or a build
//! that explains, hints or checks.
//!
//! What the tutor says is live and not fact-checked, and every answer is
//! marked so. The lessons it points back to are the fixed ones.

use learn_types::tutor::{
    Decision, Evidence, Exchange, Gap, Mode, Move, Options, Panel, Proposal, Provider, Reply,
    Route, RouteItem, Rung, Spot, ToolRun, ToolState, Verdict, Wants,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;

use super::rich::Rich;
use super::{Place, send, state};
use crate::api::{invoke, load};
use crate::dates::day_label;
use crate::ds::patterns::{ACTIONS, CHIPS, ERROR_LINE, HINT, INSET, MUTED, ROW_LIST, SUB_ROW};
use crate::ds::{
    Badge, Button, Card, CardDescription, CardHeader, CardTitle, Field, Heading, Icon, Lucide,
    SegmentedControl, Select, Size, Skeleton, Switch, TEXT_AREA, Tone, Variant,
};

/// Said on every answer of the tutor.
const NOT_CHECKED: &str = "Not fact-checked";

/// What the button that asks says in `mode`.
fn ask_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Explain => "Explain",
        Mode::Hint => "Give me a hint",
        Mode::Check => "Check it",
    }
}

/// What the box asks for in `mode`.
fn placeholder(mode: Mode) -> &'static str {
    match mode {
        Mode::Explain => {
            "What should be explained another way? Leave it empty for the step in front of you."
        }
        Mode::Hint => "Where your own attempt stops (a hint works best from there). May be empty.",
        Mode::Check => "Your explanation in your own words, or what happened when you ran it.",
    }
}

/// Where the hint ladder stands: "Hint 2 of 4: Where it is taught".
fn rung_line(rung: Option<Rung>, top: Rung) -> String {
    match rung {
        None => format!(
            "No hint yet. Each one goes one step further, {} at most.",
            top.number()
        ),
        Some(rung) => format!(
            "Hint {} of {}: {}",
            rung.number().min(top.number()),
            top.number(),
            rung.label().to_lowercase()
        ),
    }
}

/// One use of a tool, in a line.
fn tool_line(run: &ToolRun) -> String {
    if !run.ran {
        return format!("{}: not run. {}", run.tool.label(), run.output);
    }
    if !run.tool.runs_code() {
        return format!("Looked up the lesson {}", run.asked);
    }
    format!(
        "{} ({}): {}",
        run.tool.label(),
        run.asked,
        if run.passed { "passed" } else { "failed" }
    )
}

/// What shows a gap, in a line.
fn evidence_line(evidence: &Evidence) -> String {
    match evidence {
        Evidence::Question {
            question,
            step,
            missed,
            asked,
            last_missed,
            ..
        } => format!(
            "Step {}, question \"{}\": missed {missed} of {asked} times, last on {}",
            step + 1,
            question.rsplit('.').next().unwrap_or(question),
            day_label(last_missed)
        ),
        Evidence::BuildTest {
            check, what, at, ..
        } => format!("{what} on the build's test `{check}`, {}", day_label(at)),
        Evidence::Step { step, what, at, .. } => {
            format!(
                "Step {}: {} on {}",
                step + 1,
                what.to_lowercase(),
                day_label(at)
            )
        }
    }
}

/// The page a line of the route leads to.
fn route_place(item: &RouteItem) -> Place {
    match item.what {
        Move::Review => Place::Review,
        Move::Back | Move::Next => Place::Lesson(item.id.clone()),
        Move::Build => Place::Build(item.id.clone()),
    }
}

fn move_label(what: Move) -> &'static str {
    match what {
        Move::Review => "Review",
        Move::Back => "Go back",
        Move::Next => "Next",
        Move::Build => "Build",
    }
}

/// The mark every answer of the tutor carries.
#[component]
fn Unchecked(#[prop(optional, into)] model: String) -> impl IntoView {
    view! {
        <span class=CHIPS>
            <Badge tone=Tone::Warning>
                <Lucide icon=Icon::TriangleAlert size=12 />
                {NOT_CHECKED}
            </Badge>
            {(!model.is_empty()).then(|| view! { <span class=HINT>{format!("Written live by {model}")}</span> })}
        </span>
    }
}

/// What to do now, by the rules, with each rule's reason.
#[component]
pub fn RouteCard() -> impl IntoView {
    let app = state();
    let route = load::<Route, _>("learn_route", move || {
        app.revision.track();
        json!({ "today": app.today() })
    });
    let words = RwSignal::new(None::<Result<Reply, String>>);
    let busy = RwSignal::new(false);
    let in_words = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let args = json!({ "today": app.today() });
        spawn_local(async move {
            let said = invoke::<Reply>("learn_route_words", &args).await;
            words.try_set(Some(said));
            busy.try_set(false);
        });
    };
    move || {
        match route.data.get() {
        None => view! { <Skeleton class="h-32 rounded-xl" /> }.into_any(),
        // The map above already says when Learn cannot be reached.
        Some(Err(_)) => ().into_any(),
        Some(Ok(route)) if route.items.is_empty() => ().into_any(),
        Some(Ok(route)) => view! {
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"Your route today"</CardTitle>
                        <CardDescription>"Worked out by fixed rules from your saved progress. Each line says which rule put it there."</CardDescription>
                    </div>
                </CardHeader>
                <ol class=ROW_LIST>
                    {route.items.into_iter().map(|item| {
                        let to = route_place(&item);
                        view! {
                            <li class=SUB_ROW>
                                <div class="flex flex-wrap items-baseline justify-between gap-2">
                                    <span class="flex flex-wrap items-center gap-2">
                                        <Badge tone=if item.what == Move::Back { Tone::Warning } else { Tone::Outline }>
                                            {move_label(item.what)}
                                        </Badge>
                                        <strong class="font-semibold">{item.title.clone()}</strong>
                                    </span>
                                    <Button
                                        variant=Variant::Ghost
                                        size=Size::Sm
                                        on_click=Callback::new(move |_| app.go(to.clone()))
                                    >
                                        "Open"
                                        <Lucide icon=Icon::ArrowRight size=14 />
                                    </Button>
                                </div>
                                <p class=MUTED>{item.why.clone()}</p>
                                <p class=HINT>{item.evidence.join(" · ")}</p>
                            </li>
                        }
                    }).collect_view()}
                </ol>
                <div class=ACTIONS>
                    <Button
                        variant=Variant::Secondary
                        size=Size::Sm
                        disabled=Signal::from(busy)
                        on_click=Callback::new(in_words)
                    >
                        <Lucide icon=Icon::Sparkles size=14 />
                        {move || if busy.get() { "Asking…" } else { "In the tutor's words" }}
                    </Button>
                </div>
                {move || words.get().map(|said| match said {
                    Ok(reply) => view! {
                        <div class=INSET>
                            <Unchecked model=reply.model.clone() />
                            <Rich text=reply.text.clone() class="!text-sm" />
                            <p class=HINT>"The tutor only explains the route. It cannot change it."</p>
                        </div>
                    }.into_any(),
                    Err(why) => view! { <p role="alert" class=ERROR_LINE>{why}</p> }.into_any(),
                })}
            </Card>
        }
        .into_any(),
    }
    }
}

fn gap_view(gap: Gap, error: RwSignal<Option<String>>) -> impl IntoView {
    let app = state();
    let lesson = StoredValue::new(gap.lesson.clone());
    let decide = move |decision: Decision| {
        send::<()>(
            "learn_decide_gap",
            json!({ "lesson": lesson.get_value(), "decision": decision, "today": app.today() }),
            error,
            |()| {},
        );
    };
    let open = gap.decision == Decision::Open;
    let (proposal, accept) = match &gap.proposal {
        Proposal::Reading { reading } => (
            view! {
                <div class="grid gap-1">
                    <span class=HINT>"Proposed: read outside the course."</span>
                    <ul class="grid gap-1 text-sm">
                        {reading.iter().take(3).map(|r| view! {
                            <li>
                                <a class="underline underline-offset-2 hover:text-fg" href=r.url.clone() target="_blank" rel="noreferrer">{r.title.clone()}</a>
                                <span class="text-fg-muted">{format!(", {}. {}", r.by, r.why)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                </div>
            }
            .into_any(),
            "I will read",
        ),
        Proposal::NewLesson { about } => (
            view! {
                <p class="text-sm">
                    <span class=HINT>"Proposed: a new lesson worth writing, on "</span>
                    <strong class="font-semibold">{about.clone()}</strong>
                    <span class=HINT>". Saying yes puts it on your list. Nothing is written into the course."</span>
                </p>
            }
            .into_any(),
            "Yes, worth writing",
        ),
    };
    view! {
        <li class=SUB_ROW>
            <div class="flex flex-wrap items-baseline justify-between gap-2">
                <span class="flex flex-wrap items-center gap-2">
                    <strong class="font-semibold">{gap.lesson_title.clone()}</strong>
                    <span class=HINT>{gap.course_title.clone()}</span>
                    {match gap.decision {
                        Decision::Open => ().into_any(),
                        Decision::Accepted => view! { <Badge tone=Tone::Positive>"Taken on"</Badge> }.into_any(),
                        Decision::Dismissed => view! { <Badge tone=Tone::Outline>"Set aside"</Badge> }.into_any(),
                    }}
                </span>
                <Button
                    variant=Variant::Ghost
                    size=Size::Sm
                    on_click=Callback::new(move |_| app.go(Place::Lesson(lesson.get_value())))
                >
                    "Open the lesson"
                    <Lucide icon=Icon::ArrowRight size=14 />
                </Button>
            </div>
            {(!gap.concepts.is_empty()).then(|| view! { <p class=MUTED>{gap.concepts.join(" · ")}</p> })}
            <ul class="grid gap-1">
                {gap.evidence.iter().map(|e| view! { <li class=HINT>{evidence_line(e)}</li> }).collect_view()}
            </ul>
            {open.then_some(proposal)}
            <div class=ACTIONS>
                {if open {
                    view! {
                        <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| decide(Decision::Accepted))>
                            {accept}
                        </Button>
                        <Button variant=Variant::Ghost size=Size::Sm on_click=Callback::new(move |_| decide(Decision::Dismissed))>
                            "Not a gap"
                        </Button>
                    }.into_any()
                } else {
                    view! {
                        <Button variant=Variant::Ghost size=Size::Sm on_click=Callback::new(move |_| decide(Decision::Open))>
                            "Look at it again"
                        </Button>
                    }.into_any()
                }}
            </div>
        </li>
    }
}

/// What the owner has not got hold of yet, each with what shows it.
#[component]
pub fn GapsCard() -> impl IntoView {
    let app = state();
    let gaps = load::<Vec<Gap>, _>("learn_gaps", move || {
        app.revision.track();
        json!({ "today": app.today() })
    });
    let error = RwSignal::new(None::<String>);
    move || {
        match gaps.data.get() {
        Some(Ok(gaps)) if !gaps.is_empty() => view! {
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"Gaps"</CardTitle>
                        <CardDescription>"Found by rules: a question missed twice or more, or a mistake made with the tutor. Each names what shows it, and you decide what to do about it."</CardDescription>
                    </div>
                </CardHeader>
                <ul class=ROW_LIST>
                    {gaps.into_iter().map(|gap| gap_view(gap, error)).collect_view()}
                </ul>
                {move || error.get().map(|why| view! { <p role="alert" class=ERROR_LINE>{why}</p> })}
            </Card>
        }
        .into_any(),
        _ => ().into_any(),
    }
    }
}

fn exchange_view(exchange: Exchange, mode: RwSignal<Option<Mode>>, last: bool) -> impl IntoView {
    let app = state();
    let reply = exchange.reply;
    let verdict = match reply.verdict {
        Verdict::None => None,
        Verdict::Right => Some((Tone::Positive, "Holds")),
        Verdict::Partly => Some((Tone::Warning, "Partly")),
        Verdict::Wrong => Some((Tone::Negative, "Does not hold")),
    };
    let requeued = reply.requeued.len();
    view! {
        <li class="grid gap-2">
            {(!exchange.asked.is_empty()).then(|| view! {
                <p class="whitespace-pre-wrap text-sm text-fg-muted">{format!("You: {}", exchange.asked)}</p>
            })}
            <div class=INSET>
                <div class="grid gap-2">
                    <div class="flex flex-wrap items-center gap-2">
                        <Unchecked model=reply.model.clone() />
                        <Badge tone=Tone::Outline>{reply.mode.label()}</Badge>
                        {reply.rung.map(|rung| view! {
                            <Badge tone=Tone::Outline>{format!("Hint {}: {}", rung.number(), rung.label().to_lowercase())}</Badge>
                        })}
                        {verdict.map(|(tone, label)| view! { <Badge tone>{label}</Badge> })}
                    </div>
                    <Rich text=reply.text.clone() class="!text-sm" />
                    {(!reply.sources.is_empty()).then(|| view! {
                        <div class=CHIPS>
                            <span class=HINT>"In the lessons:"</span>
                            {reply.sources.iter().map(|s| {
                                let lesson = s.lesson.clone();
                                let label = match s.step {
                                    Some(step) => format!("{}, step {}", s.lesson_title, step + 1),
                                    None => s.lesson_title.clone(),
                                };
                                view! {
                                    <Button
                                        variant=Variant::Secondary
                                        size=Size::Sm
                                        on_click=Callback::new(move |_| app.go(Place::Lesson(lesson.clone())))
                                    >
                                        <Lucide icon=Icon::BookOpen size=14 />
                                        {label}
                                    </Button>
                                }
                            }).collect_view()}
                        </div>
                    })}
                    {(!reply.tools.is_empty()).then(|| view! {
                        <ul class="grid gap-1">
                            {reply.tools.iter().map(|run| view! { <li class=HINT>{tool_line(run)}</li> }).collect_view()}
                        </ul>
                    })}
                    {(reply.ran_nothing && !reply.model.is_empty()).then(|| view! {
                        <p class=HINT>"Nothing was run for this answer."</p>
                    })}
                    {(requeued > 0).then(|| view! {
                        <p class=HINT>
                            {if requeued == 1 {
                                "1 question of the lessons comes back in Review tomorrow.".to_owned()
                            } else {
                                format!("{requeued} questions of the lessons come back in Review tomorrow.")
                            }}
                        </p>
                    })}
                    {(last && reply.wants == Wants::ExplainBack).then(|| view! {
                        <div class=ACTIONS>
                            <Button
                                variant=Variant::Secondary
                                size=Size::Sm
                                on_click=Callback::new(move |_| mode.set(Some(Mode::Check)))
                            >
                                "Now say it back in your own words"
                            </Button>
                        </div>
                    })}
                </div>
            </div>
        </li>
    }
}

fn tools_view(tools: &[ToolState]) -> impl IntoView {
    let missing: Vec<&'static str> = tools
        .iter()
        .filter(|t| !t.available)
        .map(|t| t.tool.label())
        .collect();
    let why = tools
        .iter()
        .find(|t| !t.available)
        .map(|t| t.why.clone())
        .unwrap_or_default();
    (!missing.is_empty()).then(|| {
        view! {
            <p class=HINT>
                {format!(
                    "Not available here: {}. {why} Until then the tutor has run nothing, and says so.",
                    missing.join(", ")
                )}
            </p>
        }
    })
}

#[component]
fn OptionsForm(options: Options, on_saved: Callback<()>) -> impl IntoView {
    let default_mode = RwSignal::new(options.default_mode.name().to_owned());
    let top = RwSignal::new(options.top_rung.number().to_string());
    let provider = RwSignal::new(
        match options.provider {
            Provider::Mistral => "mistral",
            Provider::Gemini => "gemini",
        }
        .to_owned(),
    );
    let error = RwSignal::new(None::<String>);
    let save = Callback::new(move |_: String| {
        let options = Options {
            default_mode: Mode::from_name(&default_mode.get_untracked()).unwrap_or_default(),
            top_rung: top
                .get_untracked()
                .parse()
                .ok()
                .and_then(Rung::from_number)
                .unwrap_or(Rung::Name),
            provider: if provider.get_untracked() == "gemini" {
                Provider::Gemini
            } else {
                Provider::Mistral
            },
            // Left to the owner's decision; there is no switch for it yet.
            generate_reviews: false,
        };
        spawn_local(async move {
            match invoke::<Options>("learn_tutor_options", &json!({ "options": options })).await {
                Ok(_) => {
                    error.try_set(None);
                    on_saved.run(());
                }
                Err(why) => {
                    error.try_set(Some(why));
                }
            }
        });
    });
    let modes: Vec<(String, String)> = Mode::ALL
        .into_iter()
        .map(|m| (m.name().to_owned(), m.label().to_owned()))
        .collect();
    let rungs: Vec<(String, String)> = Rung::ALL
        .into_iter()
        .map(|r| {
            (
                r.number().to_string(),
                format!("{}: {}", r.number(), r.label()),
            )
        })
        .collect();
    let providers = vec![
        ("mistral".to_owned(), "Mistral".to_owned()),
        ("gemini".to_owned(), "Gemini (no key yet)".to_owned()),
    ];
    view! {
        <details class="text-sm">
            <summary class="cursor-pointer text-fg-muted hover:text-fg">"Tutor options"</summary>
            <div class="mt-3 grid gap-3 sm:grid-cols-3">
                <Field label="Opens in" id="tutor-mode">
                    <Select value=default_mode options=modes id="tutor-mode" on_change=save />
                </Field>
                <Field label="Hints go as far as" id="tutor-top" hint="No rung is the code. The last one names the function or the idea.">
                    <Select value=top options=rungs id="tutor-top" on_change=save />
                </Field>
                <Field label="Model" id="tutor-model" hint="The key and the model's name are in Settings → General → AI.">
                    <Select value=provider options=providers id="tutor-model" on_change=save />
                </Field>
            </div>
            <label class="mt-3 flex items-center gap-2.5 text-fg-muted">
                <Switch
                    checked=Signal::stored(false)
                    disabled=Signal::stored(true)
                    label="Let the model write review questions"
                    on_change=Callback::new(|_: bool| {})
                />
                "Review questions written by the model: off. A mistake brings back the lessons' own, fact-checked questions."
            </label>
            {move || error.get().map(|why| view! { <p role="alert" class=ERROR_LINE>{why}</p> })}
        </details>
    }
}

/// The tutor at `spot`: the modes offered there, the hint ladder, what was
/// said, and the box to ask in.
#[component]
fn Opened(#[prop(into)] spot: Signal<Spot>) -> impl IntoView {
    let app = state();
    let tick = RwSignal::new(0_u32);
    let panel = load::<Panel, _>("learn_tutor_panel", move || {
        tick.track();
        json!({ "spot": spot.get() })
    });
    // The mode the owner picked; until then the one from the options.
    let picked = RwSignal::new(None::<Mode>);
    let text = RwSignal::new(String::new());
    let prediction = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let reload = move || {
        tick.try_update(|n| *n += 1);
    };
    let ask = move |mode: Mode| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let args = json!({
            "ask": {
                "spot": spot.get_untracked(),
                "mode": mode,
                "text": text.get_untracked(),
                "prediction": prediction.get_untracked(),
            },
            "today": app.today(),
        });
        spawn_local(async move {
            match invoke::<Reply>("learn_tutor_ask", &args).await {
                Ok(reply) => {
                    error.try_set(None);
                    // Asked for a prediction: what was typed stays.
                    if reply.wants != Wants::Prediction {
                        text.try_set(String::new());
                        prediction.try_set(String::new());
                    }
                    reload();
                }
                Err(why) => {
                    error.try_set(Some(why));
                }
            }
            busy.try_set(false);
        });
    };
    let reset = move |_| {
        let args = json!({ "spot": spot.get_untracked() });
        spawn_local(async move {
            match invoke::<()>("learn_tutor_reset", &args).await {
                Ok(()) => reload(),
                Err(why) => {
                    error.try_set(Some(why));
                }
            }
        });
    };
    move || {
        match panel.data.get() {
        None => view! { <Skeleton class="h-32 rounded-xl" /> }.into_any(),
        Some(Err(why)) => view! { <p role="alert" class=ERROR_LINE>{format!("The tutor is not available: {why}")}</p> }.into_any(),
        Some(Ok(panel)) => {
            let offered = panel.modes.clone();
            let fallback = if offered.contains(&panel.options.default_mode) {
                panel.options.default_mode
            } else {
                offered.first().copied().unwrap_or(Mode::Hint)
            };
            let mode = {
                let offered = offered.clone();
                Signal::derive(move || picked.get().filter(|m| offered.contains(m)).unwrap_or(fallback))
            };
            let items: Vec<(String, String)> = offered
                .iter()
                .map(|m| (m.name().to_owned(), m.label().to_owned()))
                .collect();
            let top = panel.options.top_rung;
            let rung = panel.rung;
            let explaining_back = panel
                .log
                .last()
                .is_some_and(|e| e.reply.wants == Wants::ExplainBack);
            let predict = panel.predict && !explaining_back;
            let count = panel.log.len();
            // The last few exchanges; the rest stay in Learn's data.
            let log: Vec<Exchange> = panel.log.iter().skip(count.saturating_sub(4)).cloned().collect();
            let shown = log.len();
            let tools = tools_view(&panel.tools);
            view! {
                <div class="grid gap-4">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <SegmentedControl
                            value=Signal::derive(move || mode.get().name().to_owned())
                            on_change=Callback::new(move |name: String| picked.set(Mode::from_name(&name)))
                            items
                            label="What the tutor should do"
                            small=true
                        />
                        <Show when=move || mode.get() == Mode::Hint>
                            <span class="flex flex-wrap items-center gap-2">
                                <span class=HINT>{rung_line(rung, top)}</span>
                                {rung.is_some().then(|| view! {
                                    <Button variant=Variant::Ghost size=Size::Sm on_click=Callback::new(reset)>
                                        <Lucide icon=Icon::RotateCcw size=14 />
                                        "Start again"
                                    </Button>
                                })}
                            </span>
                        </Show>
                    </div>
                    {(shown > 0).then(|| view! {
                        <ul class="grid gap-4">
                            {log.into_iter().enumerate().map(|(at, exchange)| {
                                exchange_view(exchange, picked, at + 1 == shown)
                            }).collect_view()}
                        </ul>
                    })}
                    <form
                        class="grid gap-3"
                        on:submit=move |e| {
                            e.prevent_default();
                            ask(mode.get_untracked());
                        }
                    >
                        <Show when=move || predict && mode.get() == Mode::Check>
                            <Field label="Your prediction, before you run it" id="tutor-prediction" hint="What do you expect to happen, and why? Being wrong about it is the useful part.">
                                <textarea
                                    id="tutor-prediction"
                                    class=TEXT_AREA
                                    rows="2"
                                    maxlength="4000"
                                    prop:value=move || prediction.get()
                                    on:input=move |e| prediction.set(event_target_value(&e))
                                ></textarea>
                            </Field>
                        </Show>
                        <Field label="Your words" id="tutor-text">
                            <textarea
                                id="tutor-text"
                                class=TEXT_AREA
                                rows="3"
                                maxlength="4000"
                                placeholder=move || placeholder(mode.get())
                                prop:value=move || text.get()
                                on:input=move |e| text.set(event_target_value(&e))
                            ></textarea>
                        </Field>
                        <div class=ACTIONS>
                            <Button variant=Variant::Primary submit=true disabled=Signal::from(busy)>
                                {move || if busy.get() { "Asking…" } else { ask_label(mode.get()) }}
                            </Button>
                            <span class=HINT>"Answers are live and not fact-checked. The lessons are."</span>
                        </div>
                    </form>
                    {move || error.get().map(|why| view! { <p role="alert" class=ERROR_LINE>{why}</p> })}
                    {tools}
                    // The place of the code and terminal panel that comes
                    // with the desktop app.
                    {panel.predict.then(|| view! {
                        <div class=INSET>
                            <p class=HINT>
                                <span class="inline-flex items-center gap-1.5"><Lucide icon=Icon::Terminal size=12 />"Your code and a terminal will sit here in the desktop app, where the tutor can run your tests."</span>
                                " For now, run the check in your own terminal and tell the tutor what happened."
                            </p>
                        </div>
                    })}
                    <OptionsForm options=panel.options on_saved=Callback::new(move |()| reload()) />
                </div>
            }
            .into_any()
        }
    }
    }
}

/// The tutor's panel for a lesson step or a build's milestone. It stays
/// closed, and asks the server nothing, until the owner opens it.
#[component]
pub fn TutorPanel(#[prop(into)] spot: Signal<Spot>) -> impl IntoView {
    let open = RwSignal::new(false);
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H3>
                        <span class="inline-flex items-center gap-2"><Lucide icon=Icon::GraduationCap size=16 />"Tutor"</span>
                    </CardTitle>
                    <CardDescription>"Explains another way, gives one hint at a time, or checks your own words. It points back to the lessons and never gives the code."</CardDescription>
                </div>
                <Button
                    variant=Variant::Secondary
                    size=Size::Sm
                    on_click=Callback::new(move |_| open.update(|o| *o = !*o))
                >
                    {move || if open.get() { "Close" } else { "Ask the tutor" }}
                </Button>
            </CardHeader>
            <Show when=move || open.get()>
                <Opened spot />
            </Show>
        </Card>
    }
}

#[cfg(test)]
mod tests {
    use learn_types::tutor::Tool;

    use super::*;

    #[test]
    fn the_ladder_is_said_in_a_line() {
        assert!(rung_line(None, Rung::Name).starts_with("No hint yet"));
        assert_eq!(
            rung_line(Some(Rung::Pointer), Rung::Name),
            "Hint 2 of 4: where it is taught"
        );
        assert_eq!(
            rung_line(Some(Rung::Name), Rung::Pointer),
            "Hint 2 of 2: the name of the idea"
        );
        for mode in Mode::ALL {
            assert!(!ask_label(mode).is_empty() && !placeholder(mode).is_empty());
        }
    }

    #[test]
    fn a_tool_that_did_not_run_says_so() {
        let mut run = ToolRun {
            tool: Tool::RunTests,
            asked: "m1_decode".into(),
            ran: false,
            passed: false,
            output: "run_tests is not available here: it runs only on your laptop, through the desktop app.".into(),
        };
        assert!(tool_line(&run).starts_with("Run the tests: not run."));
        run.ran = true;
        assert_eq!(tool_line(&run), "Run the tests (m1_decode): failed");
        run.passed = true;
        assert_eq!(tool_line(&run), "Run the tests (m1_decode): passed");
        run.tool = Tool::LookupLesson;
        run.asked = "bits.cache".into();
        assert_eq!(tool_line(&run), "Looked up the lesson bits.cache");
    }

    #[test]
    fn a_route_line_leads_to_its_page() {
        let item = |what, id: &str| RouteItem {
            what,
            id: id.to_owned(),
            title: String::new(),
            why: String::new(),
            evidence: Vec::new(),
        };
        assert_eq!(route_place(&item(Move::Review, "")), Place::Review);
        assert_eq!(
            route_place(&item(Move::Back, "bits.bytes")),
            Place::Lesson("bits.bytes".into())
        );
        assert_eq!(
            route_place(&item(Move::Build, "riscv")),
            Place::Build("riscv".into())
        );
        assert_eq!(move_label(Move::Back), "Go back");
    }

    #[test]
    fn evidence_names_the_step_or_the_test() {
        let question = Evidence::Question {
            question: "bits.bytes.ff".into(),
            lesson: "bits.bytes".into(),
            step: 6,
            missed: 2,
            asked: 3,
            last_missed: "2026-12-02".into(),
        };
        let line = evidence_line(&question);
        assert!(line.starts_with("Step 7, question \"ff\": missed 2 of 3 times, last on "));
        let test = Evidence::BuildTest {
            build: "riscv".into(),
            milestone: "m7_cache".into(),
            check: "cargo test --test m7_cache".into(),
            what: "You needed every rung of the hint ladder".into(),
            at: "2026-12-05".into(),
        };
        assert!(evidence_line(&test).contains("on the build's test `cargo test --test m7_cache`"));
    }
}
