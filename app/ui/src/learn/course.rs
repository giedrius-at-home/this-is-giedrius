//! A course opened: what it gives, its lessons in order, its build and
//! what to read beside it. A course not written yet shows its plan.

use learn_types::{Course, LessonCard, LessonKind};
use leptos::prelude::*;
use serde_json::json;

use super::{Back, Place, Unavailable, state};
use crate::api::load;
use crate::ds::charts::ProgressBar;
use crate::ds::patterns::{ACTIONS, HINT, MUTED, PAGE_TITLE, ROW_LIST};
use crate::ds::{
    Badge, Button, Card, CardDescription, CardHeader, CardTitle, Heading, Icon, Lucide, Skeleton,
    StepState, Tone, Variant, cn, step_class,
};

/// How a lesson stands in its course's list.
fn stands(lesson: &LessonCard) -> StepState {
    if lesson.done {
        StepState::Done
    } else if lesson.reached > 0 {
        StepState::Current
    } else {
        StepState::Upcoming
    }
}

fn lesson_row(lesson: LessonCard, number: usize) -> impl IntoView {
    let app = state();
    let id = lesson.id.clone();
    let state = stands(&lesson);
    let note = match state {
        StepState::Done => "Done".to_owned(),
        StepState::Current => format!("Step {} of {}", lesson.reached + 1, lesson.steps),
        StepState::Upcoming => format!("{} min", lesson.minutes),
    };
    view! {
        <li>
            <button
                type="button"
                class="group flex w-full items-start gap-3 rounded-lg px-2 py-3 text-left transition-colors hover:bg-soft focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
                on:click=move |_| app.go(Place::Lesson(id.clone()))
            >
                <span class=cn([step_class(state).as_str(), "mt-0.5 w-8 shrink-0 justify-center px-0 tabular-nums"])>
                    {if state == StepState::Done {
                        view! { <Lucide icon=Icon::Check size=13 /> }.into_any()
                    } else {
                        number.to_string().into_any()
                    }}
                </span>
                <span class="grid min-w-0 flex-1 gap-0.5">
                    <span class="flex flex-wrap items-center gap-2 font-semibold">
                        {lesson.title}
                        {(lesson.kind == LessonKind::Lab).then(|| view! { <Badge tone=Tone::Accent>"Lab"</Badge> })}
                    </span>
                    <span class=MUTED>{lesson.summary}</span>
                </span>
                <span class="shrink-0 whitespace-nowrap pt-0.5 text-xs text-fg-muted">{note}</span>
            </button>
        </li>
    }
}

#[component]
pub fn CoursePage(id: String) -> impl IntoView {
    let app = state();
    let course = load::<Course, _>("learn_course", move || {
        app.revision.track();
        json!({ "id": id.clone() })
    });
    move || match course.data.get() {
        None => view! { <Skeleton class="h-72 rounded-xl" /> }.into_any(),
        Some(Err(why)) => view! { <Unavailable why /> }.into_any(),
        Some(Ok(course)) => {
            let done = course.lessons.iter().filter(|l| l.done).count();
            let total = course.lessons.len();
            let build = course.build.clone().map(|build| {
                let id = build.id.clone();
                view! {
                    <Card>
                        <CardHeader>
                            <div>
                                <span class="inline-flex items-center gap-1.5 text-eyebrow font-bold uppercase tracking-eyebrow text-fg-muted">
                                    <Lucide icon=Icon::Hammer size=12 />
                                    "The build"
                                </span>
                                <CardTitle level=Heading::H3 class="mt-1">{build.title}</CardTitle>
                                <CardDescription>{build.about}</CardDescription>
                            </div>
                        </CardHeader>
                        {(build.milestones > 0).then(|| view! {
                            <ProgressBar
                                value=f64::from(build.milestones_done)
                                max=f64::from(build.milestones)
                                label=format!("{} of {} milestones", build.milestones_done, build.milestones)
                                class="mb-4"
                            />
                        })}
                        {if build.id.is_empty() {
                            view! { <p class=HINT>"Its spec and tests come with the course."</p> }.into_any()
                        } else {
                            view! {
                                <div class=ACTIONS>
                                    <Button
                                        variant=Variant::Secondary
                                        on_click=Callback::new(move |_| app.go(Place::Build(id.clone())))
                                    >
                                        "Open the build"
                                        <Lucide icon=Icon::ArrowRight size=15 />
                                    </Button>
                                </div>
                            }.into_any()
                        }}
                    </Card>
                }
            });
            view! {
                <Back to=Place::Map label="Map" />
                <header class="grid gap-2">
                    <div class="flex flex-wrap items-center gap-2">
                        <span class="text-eyebrow font-bold uppercase tracking-eyebrow text-fg-muted">{course.stage.clone()}</span>
                        {(!course.ready).then(|| view! { <Badge tone=Tone::Outline>"Planned"</Badge> })}
                    </div>
                    <h2 class=PAGE_TITLE>{course.title.clone()}</h2>
                    <p class=MUTED>{course.about.clone()}</p>
                    <p class=HINT>{format!("About {} hours with its labs and build.", course.hours)}</p>
                </header>
                {(!course.outcomes.is_empty()).then(|| view! {
                    <Card>
                        <CardTitle level=Heading::H3>"After it you can"</CardTitle>
                        <ul class="mt-3 grid gap-2 text-sm">
                            {course.outcomes.iter().map(|o| view! {
                                <li class="flex items-start gap-2.5">
                                    <span class="mt-0.5 text-accent"><Lucide icon=Icon::Check size=14 /></span>
                                    <span>{o.clone()}</span>
                                </li>
                            }).collect_view()}
                        </ul>
                    </Card>
                })}
                {if course.ready {
                    view! {
                        <Card>
                            <CardHeader>
                                <div>
                                    <CardTitle level=Heading::H3>"Lessons"</CardTitle>
                                    <CardDescription>{format!("{done} of {total} done")}</CardDescription>
                                </div>
                            </CardHeader>
                            <ol class=ROW_LIST>
                                {course.lessons.clone().into_iter().enumerate().map(|(i, l)| lesson_row(l, i + 1)).collect_view()}
                            </ol>
                        </Card>
                    }.into_any()
                } else {
                    view! {
                        <Card>
                            <CardHeader>
                                <div>
                                    <CardTitle level=Heading::H3>"What it will cover"</CardTitle>
                                    <CardDescription>"This course is planned. Its lessons are not written yet."</CardDescription>
                                </div>
                            </CardHeader>
                            <ul class="grid gap-2 text-sm">
                                {course.topics.iter().map(|t| view! {
                                    <li class="flex items-start gap-2.5">
                                        <span class="mt-2 size-1.5 shrink-0 rounded-pill bg-fg-muted"></span>
                                        <span>{t.clone()}</span>
                                    </li>
                                }).collect_view()}
                            </ul>
                        </Card>
                    }.into_any()
                }}
                {build}
                {(!course.reading.is_empty()).then(|| view! {
                    <Card>
                        <CardHeader>
                            <div>
                                <span class="inline-flex items-center gap-1.5 text-eyebrow font-bold uppercase tracking-eyebrow text-fg-muted">
                                    <Lucide icon=Icon::BookOpen size=12 />
                                    "Reading"
                                </span>
                                <CardDescription>"The primary sources. Read them beside the lessons, not instead."</CardDescription>
                            </div>
                        </CardHeader>
                        <ul class=ROW_LIST>
                            {course.reading.iter().map(|r| view! {
                                <li class="grid gap-0.5 py-3">
                                    <a
                                        href=r.url.clone()
                                        target="_blank"
                                        rel="noopener noreferrer"
                                        class="font-semibold underline decoration-border underline-offset-4 hover:decoration-accent"
                                    >
                                        {r.title.clone()}
                                    </a>
                                    <span class=HINT>{r.by.clone()}</span>
                                    <span class=MUTED>{r.why.clone()}</span>
                                </li>
                            }).collect_view()}
                        </ul>
                    </Card>
                })}
            }
            .into_any()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lesson_stands_by_what_was_reached() {
        let mut lesson = LessonCard {
            steps: 10,
            ..LessonCard::default()
        };
        assert_eq!(stands(&lesson), StepState::Upcoming);
        lesson.reached = 3;
        assert_eq!(stands(&lesson), StepState::Current);
        lesson.done = true;
        assert_eq!(stands(&lesson), StepState::Done);
    }
}
