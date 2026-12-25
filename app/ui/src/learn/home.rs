//! Learn → Map: what to do next, how it is going, and the whole road:
//! every stage and its courses.

use learn_types::{CourseCard, Home, Stage};
use leptos::prelude::*;
use serde_json::json;

use super::tutor::{GapsCard, RouteCard};
use super::{Place, Unavailable, state};
use crate::api::load;
use crate::dates::day_label;
use crate::ds::charts::{BarChart, ProgressBar, Series, fmt};
use crate::ds::patterns::{ACTIONS, MUTED, SECTION_GRID};
use crate::ds::{
    Badge, Button, Card, CardDescription, CardHeader, CardTitle, CardTone, Eyebrow, Heading, Icon,
    Lucide, METRIC_STRIP, Metric, Skeleton, Tone, Variant,
};

/// "1 day", "3 days".
fn days(n: u32) -> String {
    if n == 1 {
        "1 day".to_owned()
    } else {
        format!("{n} days")
    }
}

/// A headline figure, with a chip when there is something to say.
fn metric(label: &'static str, value: String, chip: Option<(Tone, String)>) -> AnyView {
    match chip {
        Some(chip) => view! { <Metric label chip>{value}</Metric> }.into_any(),
        None => view! { <Metric label>{value}</Metric> }.into_any(),
    }
}

#[component]
fn CourseTile(course: CourseCard, number: usize) -> impl IntoView {
    let app = state();
    let id = course.id.clone();
    let status = if !course.ready {
        view! { <Badge tone=Tone::Outline>"Planned"</Badge> }.into_any()
    } else if course.lessons_done >= course.lessons && course.lessons > 0 {
        view! { <Badge tone=Tone::Positive><Lucide icon=Icon::Check size=12 />"Lessons done"</Badge> }.into_any()
    } else {
        ().into_any()
    };
    view! {
        <button
            type="button"
            class="glass-card group grid content-start gap-3 rounded-xl border border-border bg-card-muted p-5 text-left transition-colors hover:border-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
            on:click=move |_| app.go(Place::Course(id.clone()))
        >
            <span class="flex items-center justify-between gap-2">
                <span class="text-eyebrow font-bold uppercase tracking-eyebrow text-fg-muted">{format!("Course {number}")}</span>
                {status}
            </span>
            <span class="text-lg font-semibold leading-tight tracking-tight">{course.title.clone()}</span>
            <span class="text-sm text-fg-muted">{course.about.clone()}</span>
            {course.ready.then(|| view! {
                <ProgressBar
                    value=f64::from(course.lessons_done)
                    max=f64::from(course.lessons.max(1))
                    label=format!("{} of {} lessons", course.lessons_done, course.lessons)
                />
            })}
            <span class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-fg-muted">
                <span>{format!("About {} hours", course.hours)}</span>
                {(!course.build.is_empty()).then(|| view! {
                    <span class="inline-flex items-center gap-1">
                        <Lucide icon=Icon::Hammer size=12 />
                        {if course.milestones > 0 {
                            format!("{}: {} of {} milestones", course.build, course.milestones_done, course.milestones)
                        } else {
                            course.build.clone()
                        }}
                    </span>
                })}
            </span>
        </button>
    }
}

fn stage_view(stage: Stage, number: usize, first_course: usize) -> impl IntoView {
    view! {
        <Card>
            <CardHeader>
                <div>
                    <Eyebrow>{format!("Stage {number}")}</Eyebrow>
                    <CardTitle level=Heading::H2 class="mt-1 text-xl">{stage.title}</CardTitle>
                    <CardDescription>{stage.about}</CardDescription>
                </div>
            </CardHeader>
            <div class="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
                {stage.courses.into_iter().enumerate().map(|(i, course)| view! {
                    <CourseTile course number=first_course + i />
                }).collect_view()}
            </div>
        </Card>
    }
}

#[component]
pub fn Map() -> impl IntoView {
    let app = state();
    let home = load::<Home, _>("learn_home", move || {
        app.revision.track();
        json!({ "today": app.today() })
    });
    move || match home.data.get() {
        None => view! { <Skeleton class="h-72 rounded-xl" /> }.into_any(),
        Some(Err(why)) => view! { <Unavailable why /> }.into_any(),
        Some(Ok(home)) => {
            let next = home.next.clone().map(|next| {
                let lesson = next.lesson.clone();
                let started = next.reached > 0;
                view! {
                    <Card tone=CardTone::Contrast class="grid gap-4 sm:grid-cols-[1fr_auto] sm:items-center">
                        <div class="grid gap-1">
                            <span class="text-eyebrow font-bold uppercase tracking-eyebrow opacity-75">
                                {if started { "Carry on" } else { "Next up" }}
                            </span>
                            <strong class="text-2xl font-semibold tracking-tight">{next.lesson_title}</strong>
                            <span class="text-sm opacity-80">
                                {if started {
                                    format!("{} · step {} of {}", next.course_title, next.reached + 1, next.steps)
                                } else {
                                    next.course_title
                                }}
                            </span>
                        </div>
                        <div class=ACTIONS>
                            <Button
                                variant=Variant::Accent
                                on_click=Callback::new(move |_| app.go(Place::Lesson(lesson.clone())))
                            >
                                <Lucide icon=Icon::Play size=14 />
                                {if started { "Continue" } else { "Start" }}
                            </Button>
                        </div>
                    </Card>
                }
            });
            // Fourteen bars fit a phone only with the day's number under
            // each; the months are in the line above the chart.
            let dated = |d: &learn_types::Day| {
                let label = day_label(&d.date);
                label
                    .split_once(' ')
                    .map_or(label.clone(), |(_, rest)| rest.to_owned())
            };
            let categories: Vec<String> = home
                .days
                .iter()
                .map(|d| dated(d).split(' ').next().unwrap_or_default().to_owned())
                .collect();
            let span = match (home.days.first(), home.days.last()) {
                (Some(first), Some(last)) => format!(
                    "Steps finished and questions answered a day, {} to {}.",
                    dated(first),
                    dated(last)
                ),
                _ => String::new(),
            };
            let steps = home.days.iter().map(|d| Some(f64::from(d.steps))).collect();
            let any = home.days.iter().any(|d| d.steps > 0);
            let due = home.due;
            let mut first = 1;
            let stages = home
                .stages
                .into_iter()
                .enumerate()
                .map(|(i, stage)| {
                    let start = first;
                    first += stage.courses.len();
                    stage_view(stage, i + 1, start)
                })
                .collect_view();
            view! {
                <div class=SECTION_GRID>
                    {next}
                    <div class=METRIC_STRIP>
                        <Metric label="Lessons done">{format!("{} of {}", home.lessons_done, home.lessons)}</Metric>
                        {metric("Streak", days(home.streak), (home.streak > 0).then(|| (Tone::Accent, if home.away.is_some() { "Kept while away" } else { "Going" }.to_owned())))}
                        {metric(
                            "To review",
                            if due == 1 { "1 question".to_owned() } else { format!("{due} questions") },
                            (due > 0).then(|| (Tone::Warning, "Due today".to_owned())),
                        )}
                    </div>
                    {(due > 0).then(|| view! {
                        <div class=ACTIONS>
                            <Button variant=Variant::Secondary on_click=Callback::new(move |_| app.go(Place::Review))>
                                <Lucide icon=Icon::RotateCcw size=14 />
                                "Review now"
                            </Button>
                        </div>
                    })}
                </div>
                <Card>
                    <CardHeader>
                        <div>
                            <CardTitle level=Heading::H2>"The last two weeks"</CardTitle>
                            <CardDescription>{span}</CardDescription>
                        </div>
                    </CardHeader>
                    {if any {
                        view! {
                            <BarChart
                                categories
                                series=vec![Series::new(0, "steps", "Steps", steps)]
                                // Steps are whole: a grid line between two of
                                // them (0.25 when the most is 1) gets no label.
                                format=fmt(|v| if v.fract() == 0.0 { format!("{v:.0}") } else { String::new() })
                                height=160
                                y_axis_width=32
                                label="Steps a day over the last two weeks"
                                table=true
                            />
                        }.into_any()
                    } else {
                        view! { <p class=MUTED>"Nothing yet. The first lesson takes about twelve minutes."</p> }.into_any()
                    }}
                </Card>
                <RouteCard />
                <GapsCard />
                {stages}
                <p class=MUTED>
                    {format!("The whole road is about {} hours: lessons, labs and builds.", home.hours)}
                </p>
            }
            .into_any()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_counted_in_words() {
        assert_eq!(days(0), "0 days");
        assert_eq!(days(1), "1 day");
        assert_eq!(days(12), "12 days");
    }
}
