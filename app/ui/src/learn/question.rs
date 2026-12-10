//! A question: asked, checked, and explained. The owner may try again
//! after a miss; only the first try is told to the caller, since that is
//! what decides when the question comes back for review.

use learn_types::{Answer, Given, Question};
use leptos::prelude::*;

use super::figure::FigureView;
use super::rich::Rich;
use crate::ds::patterns::{ACTIONS, HINT, INSET};
use crate::ds::{Badge, Button, Icon, Input, Lucide, Size, Tone, Variant, cn};

/// How a question stands.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Stand {
    Open,
    /// A miss, or an answer that could not be read: what to say about it.
    Again(String),
    Right,
    /// Given up: the answer is shown.
    Shown,
}

impl Stand {
    fn over(&self) -> bool {
        matches!(self, Self::Right | Self::Shown)
    }
}

/// The class of one option of a choice.
fn option_class(picked: bool, right: bool, over: bool) -> String {
    let state = match (over, right, picked) {
        (true, true, _) => "border-positive bg-positive/10 text-fg",
        (true, false, true) => "border-negative/60 bg-negative/10 text-fg",
        (false, _, true) => "border-accent bg-accent-soft text-fg",
        _ => "border-border bg-card-strong text-fg hover:border-accent",
    };
    cn([
        "flex w-full items-center gap-3 rounded-lg border px-4 py-3 text-left text-sm transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:cursor-default",
        state,
    ])
}

/// One question. `on_first` hears whether the first try was right;
/// `on_done` runs once it is answered or the answer is shown.
#[component]
pub fn QuestionView(
    question: Question,
    #[prop(optional, into)] on_first: Option<Callback<bool>>,
    #[prop(optional, into)] on_done: Option<Callback<()>>,
) -> impl IntoView {
    let stand = RwSignal::new(Stand::Open);
    let misses = RwSignal::new(0_u32);
    let told = StoredValue::new(false);
    let picked = RwSignal::new(None::<usize>);
    let many = RwSignal::new(Vec::<usize>::new());
    let typed = RwSignal::new(String::new());
    let reached = RwSignal::new(false);
    let order = RwSignal::new(match &question.answer {
        Answer::Order { shown, .. } => shown.clone(),
        _ => Vec::new(),
    });
    let over = Signal::derive(move || stand.with(Stand::over));
    let answer = StoredValue::new(question.answer.clone());
    let hint = StoredValue::new(question.hint.clone());
    let finish = move |to: Stand| {
        stand.set(to);
        if let Some(done) = on_done {
            done.run(());
        }
    };
    let check = move || {
        if over.get_untracked() {
            return;
        }
        let given = answer.with_value(|a| match a {
            Answer::Choice { .. } => picked.get_untracked().map(Given::Choice),
            Answer::Multi { .. } => Some(Given::Multi(many.get_untracked())),
            Answer::Number { .. } | Answer::Word { .. } => Some(Given::Text(typed.get_untracked())),
            Answer::Order { .. } => Some(Given::Order(order.get_untracked())),
            Answer::Goal { .. } => Some(Given::Goal(reached.get_untracked())),
        });
        let Some(given) = given else {
            stand.set(Stand::Again("Pick an answer first.".to_owned()));
            return;
        };
        match answer.with_value(|a| a.check(&given)) {
            // Not an answer yet: it does not count as a try.
            Err(why) => stand.set(Stand::Again(why)),
            Ok(right) => {
                if !told.get_value() {
                    told.set_value(true);
                    if let Some(first) = on_first {
                        first.run(right);
                    }
                }
                if right {
                    finish(Stand::Right);
                } else {
                    misses.update(|n| *n += 1);
                    let hint = hint.get_value();
                    stand.set(Stand::Again(if hint.is_empty() {
                        "Not yet. Look again and have another go.".to_owned()
                    } else {
                        format!("Not yet. {hint}")
                    }));
                }
            }
        }
    };
    let figure = question.figure.clone().map(|spec| {
        let goal = match &question.answer {
            Answer::Goal { goal } => Some(goal.clone()),
            _ => None,
        };
        view! {
            <div class="-mx-2 rounded-lg bg-card-muted px-1 py-4 sm:mx-0 sm:p-5">
                <FigureView spec goal=goal reached=reached frozen=over />
            </div>
        }
    });
    let inputs = match question.answer.clone() {
        Answer::Choice { options, correct } => view! {
            <div class="grid gap-2" role="radiogroup">
                {options.into_iter().enumerate().map(|(i, option)| view! {
                    <button
                        type="button"
                        role="radio"
                        aria-checked=move || (picked.get() == Some(i)).to_string()
                        disabled=move || over.get()
                        class=move || option_class(picked.get() == Some(i), i == correct, over.get())
                        on:click=move |_| picked.set(Some(i))
                    >
                        <span class="flex-1"><Rich text=option class="!text-sm" /></span>
                        {move || (over.get() && i == correct).then(|| view! { <Lucide icon=Icon::Check size=16 /> })}
                    </button>
                }).collect_view()}
            </div>
        }
        .into_any(),
        Answer::Multi { options, correct } => view! {
            <div class="grid gap-2" role="group" aria-label="Pick every one that holds">
                <p class=HINT>"Pick every one that holds."</p>
                {options.into_iter().enumerate().map(|(i, option)| {
                    let right = correct.contains(&i);
                    let on = move || many.with(|m| m.contains(&i));
                    view! {
                        <button
                            type="button"
                            role="checkbox"
                            aria-checked=move || on().to_string()
                            disabled=move || over.get()
                            class=move || option_class(on(), right, over.get())
                            on:click=move |_| many.update(|m| {
                                if m.contains(&i) { m.retain(|x| *x != i) } else { m.push(i) }
                            })
                        >
                            <span class="flex-1"><Rich text=option class="!text-sm" /></span>
                            {move || (over.get() && right).then(|| view! { <Lucide icon=Icon::Check size=16 /> })}
                        </button>
                    }
                }).collect_view()}
            </div>
        }
        .into_any(),
        Answer::Number { unit, .. } => view! {
            <div class="flex items-center gap-2">
                <Input
                    value=typed
                    label="Your answer"
                    placeholder="Your answer"
                    class="max-w-48 tabular-nums"
                    disabled=over
                />
                {(!unit.is_empty()).then(|| view! { <span class="text-sm text-fg-muted">{unit}</span> })}
            </div>
        }
        .into_any(),
        Answer::Word { .. } => view! {
            <Input
                value=typed
                label="Your answer"
                placeholder="Your answer"
                class="max-w-64 font-mono"
                disabled=over
            />
        }
        .into_any(),
        Answer::Order { items, .. } => {
            let items = StoredValue::new(items);
            let shift = move |at: usize, by: isize| {
                order.update(|o| {
                    if let Some(to) = at.checked_add_signed(by).filter(|to| *to < o.len()) {
                        o.swap(at, to);
                    }
                });
            };
            view! {
                <ol class="grid gap-2">
                    {move || order.get().into_iter().enumerate().map(|(at, item)| {
                        let text = items.with_value(|i| i.get(item).cloned().unwrap_or_default());
                        let last = order.with_untracked(Vec::len) - 1;
                        view! {
                            <li class="flex items-center gap-2 rounded-lg border border-border bg-card-strong px-3 py-2 text-sm">
                                <span class="w-5 tabular-nums text-fg-muted">{at + 1}</span>
                                <span class="flex-1">{text}</span>
                                <Button
                                    variant=Variant::Ghost
                                    size=Size::IconSm
                                    label="Move up"
                                    disabled=Signal::derive(move || over.get() || at == 0)
                                    on_click=Callback::new(move |_| shift(at, -1))
                                >
                                    <Lucide icon=Icon::ArrowUp size=14 />
                                </Button>
                                <Button
                                    variant=Variant::Ghost
                                    size=Size::IconSm
                                    label="Move down"
                                    disabled=Signal::derive(move || over.get() || at == last)
                                    on_click=Callback::new(move |_| shift(at, 1))
                                >
                                    <Lucide icon=Icon::ArrowDown size=14 />
                                </Button>
                            </li>
                        }
                    }).collect_view()}
                </ol>
            }
            .into_any()
        }
        Answer::Goal { .. } => ().into_any(),
    };
    let explain = StoredValue::new(question.explain.clone());
    let shown = StoredValue::new(question.answer.shown());
    view! {
        <form
            class="grid gap-4"
            on:submit=move |e| {
                e.prevent_default();
                check();
            }
        >
            <Rich text=question.prompt.clone() class="font-medium" />
            {figure}
            {inputs}
            {move || match stand.get() {
                Stand::Open => ().into_any(),
                Stand::Again(why) => view! {
                    <div role="status" class=cn([INSET, "flex items-start gap-2.5 text-sm"])>
                        <span class="mt-0.5 text-warning-fg"><Lucide icon=Icon::Lightbulb size=15 /></span>
                        // A hint is lesson markup too: it may name code.
                        <div class="min-w-0 flex-1"><Rich text=why class="!text-sm" /></div>
                    </div>
                }
                .into_any(),
                Stand::Right | Stand::Shown => {
                    let right = stand.get_untracked() == Stand::Right;
                    let answer = shown.get_value();
                    view! {
                        <div role="status" class="grid gap-2 rounded-lg border border-border bg-card-muted px-4 py-3">
                            <div class="flex flex-wrap items-center gap-2">
                                {if right {
                                    view! { <Badge tone=Tone::Positive><Lucide icon=Icon::Check size=12 />"Correct"</Badge> }.into_any()
                                } else {
                                    view! { <Badge tone=Tone::Outline>"The answer"</Badge> }.into_any()
                                }}
                                {(!right && !answer.is_empty()).then(|| view! { <strong class="text-sm">{answer}</strong> })}
                            </div>
                            <Rich text=explain.get_value() class="!text-sm" />
                        </div>
                    }
                    .into_any()
                }
            }}
            <Show when=move || !over.get()>
                <div class=ACTIONS>
                    <Button variant=Variant::Primary submit=true>"Check"</Button>
                    <Show when=move || { misses.get() >= 2 }>
                        <Button
                            variant=Variant::Ghost
                            on_click=Callback::new(move |_| finish(Stand::Shown))
                        >
                            "Show the answer"
                        </Button>
                    </Show>
                </div>
            </Show>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_shows_how_it_stands() {
        assert!(option_class(true, false, false).contains("border-accent"));
        assert!(option_class(false, true, true).contains("border-positive"));
        assert!(option_class(true, false, true).contains("border-negative"));
        assert!(option_class(false, false, true).contains("border-border"));
        assert!(Stand::Shown.over() && !Stand::Again(String::new()).over());
    }
}
