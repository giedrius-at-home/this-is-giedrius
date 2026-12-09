//! A course's build: its spec, its milestones (each ticked once its
//! check passes on the owner's machine), what the owner measured on it,
//! and where it was published.

use learn_types::tutor::Spot;
use learn_types::{Build, Measure, Milestone, number, plain};
use leptos::prelude::*;
use serde_json::json;

use super::rich::Rich;
use super::tutor::TutorPanel;
use super::{Back, Place, Unavailable, send, state};
use crate::api::load;
use crate::dates::day_label;
use crate::ds::charts::ProgressBar;
use crate::ds::patterns::{
    ACTIONS, ERROR_LINE, HINT, INLINE_FORM_ROW, MUTED, PAGE_TITLE, ROW_LIST,
};
use crate::ds::{
    Button, Card, CardDescription, CardHeader, CardTitle, Checkbox, Field, Heading, Icon, Input,
    Lucide, Select, Size, Skeleton, Variant,
};

/// The best entry of a measure, as it is shown.
fn best(measure: &Measure) -> Option<String> {
    let values = measure.entries.iter().map(|e| e.value);
    let best = if measure.lower_is_better {
        values.reduce(f64::min)
    } else {
        values.reduce(f64::max)
    }?;
    Some(
        format!("{} {}", plain(best), measure.unit)
            .trim()
            .to_owned(),
    )
}

/// The milestone the owner is on: the first not ticked, or the last.
fn next_milestone(milestones: &[Milestone]) -> String {
    milestones
        .iter()
        .find(|m| m.done_at.is_empty())
        .or(milestones.last())
        .map(|m| m.id.clone())
        .unwrap_or_default()
}

fn milestone_view(
    build: String,
    m: Milestone,
    number: usize,
    error: RwSignal<Option<String>>,
) -> impl IntoView {
    let app = state();
    let done = !m.done_at.is_empty();
    let id = m.id.clone();
    view! {
        <li class="grid gap-2 py-4">
            <div class="flex items-start gap-3">
                <span class="mt-1 flex">
                    <Checkbox
                        checked=Signal::stored(done)
                        label=format!("Milestone {number} done")
                        on_change=Callback::new(move |on: bool| {
                            send::<()>(
                                "learn_set_milestone",
                                json!({ "build": build.clone(), "milestone": id.clone(), "done": on, "today": app.today() }),
                                error,
                                |()| {},
                            );
                        })
                    />
                </span>
                <div class="grid min-w-0 flex-1 gap-2">
                    <div class="flex flex-wrap items-baseline justify-between gap-2">
                        <strong class="font-semibold">{format!("{number}. {}", m.title)}</strong>
                        {done.then(|| view! { <span class=HINT>{format!("Done {}", day_label(&m.done_at))}</span> })}
                    </div>
                    <Rich text=m.body class="!text-sm" />
                    {(!m.check.is_empty()).then(|| view! {
                        <div class="grid gap-1">
                            <span class=HINT>"It is done when this passes:"</span>
                            <pre class="lesson-pre"><code>{m.check.clone()}</code></pre>
                        </div>
                    })}
                </div>
            </div>
        </li>
    }
}

#[component]
fn MeasureCard(project: String, measure: Measure) -> impl IntoView {
    let app = state();
    let value = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let id = measure.id.clone();
    let add = move || {
        let read = match number(&value.get_untracked()) {
            Ok(read) => read,
            Err(why) => {
                error.set(Some(why));
                return;
            }
        };
        send::<()>(
            "learn_add_measurement",
            json!({
                "build": project.clone(),
                "measure": id.clone(),
                "value": read,
                "note": note.get_untracked().trim(),
                "today": app.today(),
            }),
            error,
            move |()| {
                value.set(String::new());
                note.set(String::new());
            },
        );
    };
    let field = format!("measure-{}", measure.id);
    let note_field = format!("{field}-note");
    let unit = measure.unit.clone();
    view! {
        <div class="grid gap-3 py-4">
            <div class="flex flex-wrap items-baseline justify-between gap-2">
                <strong class="font-semibold">{measure.label.clone()}</strong>
                <span class=HINT>
                    {match best(&measure) {
                        Some(best) => format!("Best so far: {best}"),
                        None if measure.lower_is_better => "Lower is better".to_owned(),
                        None => "Higher is better".to_owned(),
                    }}
                </span>
            </div>
            {(!measure.entries.is_empty()).then(|| view! {
                <ul class="grid gap-1 text-sm">
                    {measure.entries.iter().map(|e| {
                        let entry = e.id.clone();
                        view! {
                            <li class="flex items-center gap-3">
                                <span class="w-24 shrink-0 text-fg-muted tabular-nums">{day_label(&e.at)}</span>
                                <span class="whitespace-nowrap font-medium tabular-nums">{format!("{} {}", plain(e.value), unit)}</span>
                                <span class="min-w-0 flex-1 truncate text-fg-muted">{e.note.clone()}</span>
                                <Button
                                    variant=Variant::Ghost
                                    size=Size::IconSm
                                    label="Remove this measurement"
                                    on_click=Callback::new(move |_| {
                                        send::<()>("learn_delete_measurement", json!({ "id": entry.clone() }), error, |()| {});
                                    })
                                >
                                    <Lucide icon=Icon::X size=14 />
                                </Button>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            <form
                class=INLINE_FORM_ROW
                on:submit=move |e| {
                    e.prevent_default();
                    add();
                }
            >
                <Field label=format!("Measured ({})", measure.unit) id=field.clone()>
                    <Input value id=field.clone() class="tabular-nums" />
                </Field>
                <Field label="Note" id=note_field.clone() class="sm:col-span-2">
                    <Input value=note id=note_field.clone() placeholder="What changed" />
                </Field>
                <Button variant=Variant::Secondary submit=true>"Add"</Button>
            </form>
            {move || error.get().map(|why| view! { <p role="alert" class=ERROR_LINE>{why}</p> })}
        </div>
    }
}

#[component]
fn Published(project: String, url: String) -> impl IntoView {
    let value = RwSignal::new(url.clone());
    let error = RwSignal::new(None::<String>);
    // The page loads again after a save, so what shows that it was kept
    // is the address coming back, with a way to open it.
    let link = url.starts_with("https://").then(|| url.clone());
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H3>"Published"</CardTitle>
                    <CardDescription>"A finished build is yours to show: its repository, with a README that says what you measured."</CardDescription>
                </div>
            </CardHeader>
            <form
                class="flex flex-wrap items-end gap-2"
                on:submit=move |e| {
                    e.prevent_default();
                    send::<()>(
                        "learn_publish",
                        json!({ "build": project.clone(), "url": value.get_untracked().trim() }),
                        error,
                        |()| {},
                    );
                }
            >
                <Field label="Where it is" id="build-url" class="min-w-0 flex-1 basis-56">
                    <Input value id="build-url" kind="url" placeholder="https://github.com/…" />
                </Field>
                <Button variant=Variant::Secondary submit=true>"Save"</Button>
            </form>
            {link.map(|href| view! {
                <p class="mt-2 text-xs text-fg-muted">
                    "Saved. "
                    <a class="underline underline-offset-2 hover:text-fg" href=href target="_blank" rel="noreferrer">"Open it"</a>
                </p>
            })}
            {move || error.get().map(|why| view! { <p role="alert" class=ERROR_LINE>{why}</p> })}
        </Card>
    }
}

#[component]
pub fn BuildPage(id: String) -> impl IntoView {
    let app = state();
    let build = load::<Build, _>("learn_build", move || {
        app.revision.track();
        json!({ "id": id.clone() })
    });
    let error = RwSignal::new(None::<String>);
    move || match build.data.get() {
        None => view! { <Skeleton class="h-72 rounded-xl" /> }.into_any(),
        Some(Err(why)) => view! { <Unavailable why /> }.into_any(),
        Some(Ok(build)) => {
            let done = build
                .milestones
                .iter()
                .filter(|m| !m.done_at.is_empty())
                .count();
            let total = build.milestones.len();
            let id = StoredValue::new(build.id.clone());
            // The tutor starts at the milestone the owner is on.
            let asked_about = RwSignal::new(next_milestone(&build.milestones));
            let milestone_names: Vec<(String, String)> = build
                .milestones
                .iter()
                .enumerate()
                .map(|(i, m)| (m.id.clone(), format!("{}. {}", i + 1, m.title)))
                .collect();
            view! {
                <Back to=Place::Course(build.course.clone()) label=build.course_title.clone() />
                <header class="grid gap-2">
                    <span class="inline-flex items-center gap-1.5 text-eyebrow font-bold uppercase tracking-eyebrow text-fg-muted">
                        <Lucide icon=Icon::Hammer size=12 />
                        "The build"
                    </span>
                    <h2 class=PAGE_TITLE>{build.title.clone()}</h2>
                    <p class=MUTED>{build.about.clone()}</p>
                </header>
                <Card>
                    <CardTitle level=Heading::H3>"The brief"</CardTitle>
                    <div class="mt-3"><Rich text=build.brief.clone() /></div>
                    {(!build.path.is_empty()).then(|| view! {
                        <div class="mt-4 grid gap-1">
                            <span class=HINT>"The starter and its tests are in this app's repository. Copy them out to a repository of your own:"</span>
                            <pre class="lesson-pre"><code>{build.path.clone()}</code></pre>
                        </div>
                    })}
                </Card>
                <Card>
                    <CardHeader>
                        <div>
                            <CardTitle level=Heading::H3>"Milestones"</CardTitle>
                            <CardDescription>"Tick one when its check passes on your machine."</CardDescription>
                        </div>
                    </CardHeader>
                    <ProgressBar value=done as f64 max=total.max(1) as f64 label=format!("{done} of {total} done") />
                    <ol class=ROW_LIST>
                        {build.milestones.clone().into_iter().enumerate().map(|(i, m)| {
                            milestone_view(id.get_value(), m, i + 1, error)
                        }).collect_view()}
                    </ol>
                    {move || error.get().map(|why| view! { <p role="alert" class=ERROR_LINE>{why}</p> })}
                </Card>
                {(!build.milestones.is_empty()).then(|| view! {
                    <Field label="The tutor is asked about" id="tutor-milestone" class="max-w-md">
                        <Select value=asked_about options=milestone_names.clone() id="tutor-milestone" />
                    </Field>
                    <TutorPanel spot=Signal::derive(move || Spot::Build {
                        build: id.get_value(),
                        milestone: asked_about.get(),
                    }) />
                })}
                {(!build.measures.is_empty()).then(|| view! {
                    <Card>
                        <CardHeader>
                            <div>
                                <CardTitle level=Heading::H3>"Measured"</CardTitle>
                                <CardDescription>"Your own numbers, on your own machine. Write down what changed each time."</CardDescription>
                            </div>
                        </CardHeader>
                        <div class=ROW_LIST>
                            {build.measures.clone().into_iter().map(|measure| view! {
                                <MeasureCard project=id.get_value() measure />
                            }).collect_view()}
                        </div>
                    </Card>
                })}
                <Published project=build.id.clone() url=build.published.clone() />
                <div class=ACTIONS>
                    <Button variant=Variant::Ghost on_click=Callback::new({
                        let course = build.course.clone();
                        move |_| app.go(Place::Course(course.clone()))
                    })>
                        <Lucide icon=Icon::ArrowLeft size=14 />
                        "Back to the course"
                    </Button>
                </div>
            }
            .into_any()
        }
    }
}

#[cfg(test)]
mod tests {
    use learn_types::Entry;

    use super::*;

    #[test]
    fn the_best_entry_depends_on_the_measure() {
        let entry = |value| Entry {
            value,
            ..Entry::default()
        };
        let mut measure = Measure {
            unit: "ms".into(),
            lower_is_better: true,
            entries: vec![entry(12.5), entry(9.0), entry(30.0)],
            ..Measure::default()
        };
        assert_eq!(best(&measure).as_deref(), Some("9 ms"));
        measure.lower_is_better = false;
        assert_eq!(best(&measure).as_deref(), Some("30 ms"));
        measure.entries.clear();
        assert_eq!(best(&measure), None);
    }

    #[test]
    fn the_tutor_starts_at_the_milestone_the_owner_is_on() {
        let milestone = |id: &str, done_at: &str| Milestone {
            id: id.into(),
            done_at: done_at.into(),
            ..Milestone::default()
        };
        let mut all = vec![
            milestone("m1", "2026-12-01"),
            milestone("m2", ""),
            milestone("m3", ""),
        ];
        assert_eq!(next_milestone(&all), "m2");
        for m in &mut all {
            m.done_at = "2026-12-02".into();
        }
        assert_eq!(next_milestone(&all), "m3");
        assert_eq!(next_milestone(&[]), "");
    }
}
