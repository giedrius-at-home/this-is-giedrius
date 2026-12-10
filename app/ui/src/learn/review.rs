//! Learn → Review: the questions that are due today, one at a time. A
//! right first try sends a question further off; a miss brings it back
//! tomorrow.

use learn_types::Review;
use leptos::prelude::*;
use serde_json::json;

use super::question::QuestionView;
use super::{Place, Unavailable, send, state};
use crate::api::load;
use crate::ds::patterns::{ACTIONS, ERROR_LINE, HINT};
use crate::ds::{Button, Card, EmptyState, Icon, Lucide, Skeleton, Variant};

#[component]
pub fn ReviewPage() -> impl IntoView {
    let app = state();
    // Loaded once a sitting: answering must not reshuffle the queue.
    let due = load::<Vec<Review>, _>("learn_reviews", move || json!({ "today": app.today() }));
    move || {
        match due.data.get() {
        None => view! { <Skeleton class="h-56 rounded-xl" /> }.into_any(),
        Some(Err(why)) => view! { <Unavailable why /> }.into_any(),
        Some(Ok(due)) if due.is_empty() => view! {
            <EmptyState
                icon=Icon::RotateCcw
                title="Nothing to review today"
                description="Questions from the lessons you finish come back here: after a day, then three, a week, and further off each time you get them right."
                action=Box::new(move || view! {
                    <Button variant=Variant::Secondary on_click=Callback::new(move |_| app.go(Place::Map))>
                        "Back to the map"
                    </Button>
                }.into_any())
            />
        }
        .into_any(),
        Some(Ok(due)) => view! { <Sitting due /> }.into_any(),
    }
    }
}

#[component]
fn Sitting(due: Vec<Review>) -> impl IntoView {
    let app = state();
    let total = due.len();
    let due = StoredValue::new(due);
    let at = RwSignal::new(0_usize);
    let answered = RwSignal::new(false);
    let right = RwSignal::new(0_u32);
    let error = RwSignal::new(None::<String>);
    move || {
        let now = at.get();
        let Some(review) = due.with_value(|d| d.get(now).cloned()) else {
            return view! {
                <EmptyState
                    icon=Icon::Check
                    title="Review done"
                    description=format!("{} of {total} right first time. What you missed comes back tomorrow.", right.get_untracked())
                    action=Box::new(move || view! {
                        <Button variant=Variant::Secondary on_click=Callback::new(move |_| app.go(Place::Map))>
                            "Back to the map"
                        </Button>
                    }.into_any())
                />
            }
            .into_any();
        };
        let qid = review.question.id.clone();
        let lesson = review.lesson.clone();
        view! {
            <Card class="mx-auto grid w-full max-w-3xl gap-4">
                <div class="flex flex-wrap items-baseline justify-between gap-2">
                    <span class="text-eyebrow font-bold uppercase tracking-eyebrow text-fg-muted">
                        {format!("Question {} of {total}", now + 1)}
                    </span>
                    <button
                        type="button"
                        class="text-xs text-fg-muted underline decoration-border underline-offset-4 hover:text-fg"
                        on:click=move |_| app.go(Place::Lesson(lesson.clone()))
                    >
                        {format!("{} · {}", review.course_title, review.lesson_title)}
                    </button>
                </div>
                <QuestionView
                    question=review.question
                    on_first=Callback::new(move |correct: bool| {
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
                    on_done=Callback::new(move |()| answered.set(true))
                />
                {move || error.get().map(|why| view! { <p role="alert" class=ERROR_LINE>{why}</p> })}
                <Show when=move || answered.get()>
                    <div class=ACTIONS>
                        <Button
                            variant=Variant::Primary
                            on_click=Callback::new(move |_| {
                                answered.set(false);
                                at.update(|n| *n += 1);
                            })
                        >
                            {if now + 1 >= total { "Finish" } else { "Next" }}
                            <Lucide icon=Icon::ArrowRight size=15 />
                        </Button>
                    </div>
                </Show>
                <p class=HINT>"Only the first try counts towards when it comes back."</p>
            </Card>
        }
        .into_any()
    }
}
