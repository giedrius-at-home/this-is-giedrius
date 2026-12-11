//! A lesson, played a step at a time: each step appears under the last,
//! a question holds the way until it is answered, and what was reached is
//! kept on the server so the lesson opens where it was left.

use learn_types::tutor::Spot;
use learn_types::{Lesson, LessonKind, Step};
use leptos::prelude::*;
use serde_json::json;

use super::figure::FigureView;
use super::question::QuestionView;
use super::rich::Rich;
use super::tutor::{PracticeCard, TutorPanel};
use super::{Back, Place, Unavailable, send, state};
use crate::api::load;
use crate::browser;
use crate::ds::patterns::{ACTIONS, MUTED, PAGE_TITLE};
use crate::ds::{
    Badge, Button, Card, CardTone, Checkbox, Eyebrow, Heading, Icon, Lucide, Skeleton, Tone,
    Variant,
};

/// Whether a step holds the way until the owner has done something.
fn holds(step: &Step) -> bool {
    matches!(step, Step::Question(_) | Step::Do { .. })
}

/// How many steps are on screen for a lesson with `reached` steps done.
fn shown_at_start(reached: usize, total: usize, done: bool) -> usize {
    if done {
        total
    } else {
        (reached + 1).min(total)
    }
}

#[component]
pub fn LessonPage(id: String) -> impl IntoView {
    let lesson = load::<Lesson, _>("learn_lesson", {
        let id = id.clone();
        move || json!({ "id": id })
    });
    move || match lesson.data.get() {
        None => view! { <Skeleton class="h-72 rounded-xl" /> }.into_any(),
        Some(Err(why)) => view! { <Unavailable why /> }.into_any(),
        Some(Ok(lesson)) => view! { <Player lesson /> }.into_any(),
    }
}

#[component]
fn Player(lesson: Lesson) -> impl IntoView {
    let app = state();
    let total = lesson.steps.len();
    let id = StoredValue::new(lesson.id.clone());
    let steps = StoredValue::new(lesson.steps.clone());
    let start = shown_at_start(lesson.reached as usize, total, lesson.done);
    let shown = RwSignal::new(start.max(1));
    // The last step on screen is cleared: the way on is open.
    let open = RwSignal::new(
        lesson.done
            || steps.with_value(|s| s.get(start.saturating_sub(1)).is_none_or(|s| !holds(s))),
    );
    let finished = RwSignal::new(lesson.done);
    // Questions answered this sitting, and how many right first time.
    let asked = RwSignal::new(0_u32);
    let right = RwSignal::new(0_u32);
    let error = RwSignal::new(None::<String>);
    let reach = move |count: usize| {
        send::<()>(
            "learn_reach",
            json!({ "lesson": id.get_value(), "steps": count, "today": app.today() }),
            error,
            |()| {},
        );
    };
    let go_on = move |_| {
        let now = shown.get_untracked();
        reach(now);
        if now >= total {
            finished.set(true);
            browser::scroll_into_view("lesson-end");
        } else {
            open.set(steps.with_value(|s| s.get(now).is_none_or(|s| !holds(s))));
            shown.set(now + 1);
            browser::scroll_into_view(&format!("step-{now}"));
        }
    };
    let cleared = move |at: usize| {
        if at + 1 == shown.get_untracked() {
            open.set(true);
        }
    };
    let step_view = move |at: usize| {
        let step = steps.with_value(|s| s[at].clone());
        let body = match step {
            Step::Text { body } => view! { <Rich text=body /> }.into_any(),
            Step::Figure { figure, caption } => view! {
                <div class="grid gap-4 rounded-xl bg-card-muted px-2 py-4 sm:p-6">
                    <div class="flex items-start gap-2 px-2 sm:px-0">
                        <span class="mt-0.5 text-accent"><Lucide icon=Icon::Sparkles size=15 /></span>
                        // A caption is lesson markup too: it may name code.
                        <div class="min-w-0 flex-1"><Rich text=caption class="!text-sm font-medium" /></div>
                    </div>
                    <FigureView spec=figure />
                </div>
            }
            .into_any(),
            Step::Question(question) => {
                let qid = question.id.clone();
                view! {
                    <div class="grid gap-3 rounded-xl border border-border bg-card p-4 sm:p-6">
                        <Eyebrow level=Heading::P>"Question"</Eyebrow>
                        <QuestionView
                            question
                            on_first=Callback::new(move |correct: bool| {
                                asked.update(|n| *n += 1);
                                if correct {
                                    right.update(|n| *n += 1);
                                }
                                send::<()>(
                                    "learn_answer",
                                    json!({ "question": qid.clone(), "correct": correct, "today": app.today() }),
                                    error,
                                    |()| {},
                                );
                            })
                            on_done=Callback::new(move |()| cleared(at))
                        />
                    </div>
                }
                .into_any()
            }
            Step::Do { body } => {
                let done = RwSignal::new(at + 1 < shown.get_untracked() || finished.get_untracked());
                view! {
                    <div class="grid gap-3 rounded-xl border border-border bg-card p-4 sm:p-6">
                        <Eyebrow level=Heading::P>
                            <span class="inline-flex items-center gap-1.5"><Lucide icon=Icon::Terminal size=12 />"In your terminal"</span>
                        </Eyebrow>
                        <Rich text=body />
                        <label class="flex items-center gap-2.5 text-sm font-medium">
                            <Checkbox
                                checked=Signal::from(done)
                                on_change=Callback::new(move |on: bool| {
                                    done.set(on);
                                    if on {
                                        cleared(at);
                                    }
                                })
                            />
                            "Done"
                        </label>
                    </div>
                }
                .into_any()
            }
        };
        view! { <section id=format!("step-{at}") class="scroll-mt-24">{body}</section> }
    };
    let course = StoredValue::new(lesson.course.clone());
    let next = StoredValue::new(lesson.next.clone());
    let title = StoredValue::new(lesson.title.clone());
    let kind = lesson.kind;
    let again = move |_| {
        asked.set(0);
        right.set(0);
        finished.set(false);
        open.set(steps.with_value(|s| s.first().is_none_or(|s| !holds(s))));
        shown.set(1);
        browser::scroll_to_top();
    };
    view! {
        <Back to=Place::Course(course.get_value()) label=lesson.course_title.clone() />
        <header class="grid gap-2">
            <div class="flex flex-wrap items-center gap-2">
                {(kind == LessonKind::Lab).then(|| view! { <Badge tone=Tone::Accent>"Lab"</Badge> })}
                <span class="text-xs text-fg-muted">{format!("About {} minutes", lesson.minutes)}</span>
            </div>
            <h2 class=PAGE_TITLE>{lesson.title.clone()}</h2>
            <p class=MUTED>{lesson.summary.clone()}</p>
        </header>
        <div class="glass-bar sticky top-[max(0.5rem,env(safe-area-inset-top))] z-20 -mx-1 rounded-pill px-1 py-1 [.glass_&]:top-10">
            <div
                role="progressbar"
                aria-label="Steps done"
                aria-valuemin="0"
                aria-valuemax=total
                aria-valuenow=move || if finished.get() { total } else { shown.get() - 1 }
                class="h-1.5 overflow-hidden rounded-pill bg-soft"
            >
                <div
                    class="h-full rounded-pill bg-accent transition-[width] duration-300"
                    style:width=move || {
                        let done = if finished.get() { total } else { shown.get() - 1 };
                        format!("{:.1}%", done as f64 * 100.0 / total.max(1) as f64)
                    }
                ></div>
            </div>
        </div>
        <div class="grid gap-6">
            <For each=move || 0..shown.get() key=|at| *at children=step_view />
            {move || error.get().map(|why| view! { <p role="alert" class="text-sm text-negative-fg">{why}</p> })}
            <Show when=move || !finished.get()>
                <div class=ACTIONS>
                    <Button
                        variant=Variant::Primary
                        disabled=Signal::derive(move || !open.get())
                        on_click=Callback::new(go_on)
                    >
                        {move || if shown.get() >= total { "Finish" } else { "Continue" }}
                        <Lucide icon=Icon::ArrowRight size=15 />
                    </Button>
                    <Show when=move || !open.get()>
                        <span class="text-xs text-fg-muted">"Answer to go on."</span>
                    </Show>
                </div>
            </Show>
            // The tutor, about the step in front of the owner.
            <TutorPanel spot=Signal::derive(move || Spot::Lesson {
                lesson: id.get_value(),
                step: u32::try_from(shown.get().saturating_sub(1)).unwrap_or(0),
            }) />
            // Practice the model writes, when the rules find this lesson a gap.
            <PracticeCard lesson=id.get_value() shown=shown />
            <Show when=move || finished.get()>
                <div id="lesson-end" class="scroll-mt-24">
                    <Card tone=CardTone::Contrast class="grid gap-4">
                        <div class="grid gap-1">
                            <span class="text-eyebrow font-bold uppercase tracking-eyebrow opacity-75">"Lesson done"</span>
                            <strong class="text-2xl font-semibold tracking-tight">{title.get_value()}</strong>
                            {move || (asked.get() > 0).then(|| view! {
                                <span class="text-sm opacity-80">
                                    {format!("{} of {} right first time. The rest come back in Review.", right.get(), asked.get())}
                                </span>
                            })}
                        </div>
                        <div class=ACTIONS>
                            {next.get_value().map(|(next_id, title)| view! {
                                <Button
                                    variant=Variant::Accent
                                    on_click=Callback::new(move |_| app.go(Place::Lesson(next_id.clone())))
                                >
                                    {format!("Next: {title}")}
                                    <Lucide icon=Icon::ArrowRight size=15 />
                                </Button>
                            })}
                            <Button
                                variant=Variant::Secondary
                                on_click=Callback::new(move |_| app.go(Place::Course(course.get_value())))
                            >
                                "Back to the course"
                            </Button>
                            <Button variant=Variant::Ghost class="text-fg-on-contrast" on_click=Callback::new(again)>
                                <Lucide icon=Icon::RotateCcw size=14 />
                                "Go through it again"
                            </Button>
                        </div>
                    </Card>
                </div>
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use learn_types::fig;

    use super::*;

    #[test]
    fn a_lesson_opens_where_it_was_left() {
        assert_eq!(shown_at_start(0, 10, false), 1);
        assert_eq!(shown_at_start(4, 10, false), 5);
        assert_eq!(shown_at_start(10, 10, false), 10);
        assert_eq!(shown_at_start(3, 10, true), 10);
        assert!(!holds(&Step::Text { body: "a".into() }));
        assert!(!holds(&Step::Figure {
            figure: fig("bit-register"),
            caption: "a".into()
        }));
        assert!(holds(&Step::Do { body: "a".into() }));
    }
}
