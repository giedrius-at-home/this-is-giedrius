//! A figure on the page: `learn-content` draws it and decides what a press
//! does; this puts the drawing and its controls on screen and passes on
//! what the owner does.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use learn_content::kit::{Action, Control, Figure};
use learn_types::FigureSpec;
use leptos::prelude::*;

use crate::browser;
use crate::ds::patterns::{ACTIONS, CHIPS, HINT, SWITCH_FIELD};
use crate::ds::{
    Button, SegmentedControl, Size, Slider, StepState, Switch, Variant, cn, step_class,
};

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

/// The figure `spec` names, live. With a `goal`, `reached` follows whether
/// the figure is in that state.
#[component]
pub fn FigureView(
    spec: FigureSpec,
    #[prop(optional_no_strip)] goal: Option<String>,
    #[prop(optional)] reached: Option<RwSignal<bool>>,
    /// The owner may no longer change it (a question already answered).
    #[prop(optional, into)]
    frozen: Signal<bool>,
) -> impl IntoView {
    let Some(figure) = learn_content::figure(&spec) else {
        return view! { <p class=HINT>{format!("The figure \"{}\" is missing.", spec.id)}</p> }
            .into_any();
    };
    let id = format!("figure-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed));
    let (width, height) = figure.size();
    let figure = StoredValue::new(figure);
    // Bumped after every action: the drawing and the controls read it.
    let version = RwSignal::new(0_u32);
    let goal = StoredValue::new(goal);
    let act = move |action: Action| {
        if frozen.get_untracked() {
            return;
        }
        let known = figure.try_update_value(|f| f.act(&action));
        if known.is_none() {
            return;
        }
        version.update(|v| *v += 1);
        if let (Some(reached), Some(goal)) = (reached, goal.get_value()) {
            reached.set(figure.with_value(|f| f.reached(&goal)));
        }
    };
    // A figure that plays by itself asks for a tick; one timer at a time.
    let waiting = StoredValue::new(false);
    Effect::new(move |_| {
        version.track();
        let every = figure.with_value(|f| f.ticking());
        if let Some(ms) = every
            && !waiting.get_value()
        {
            waiting.set_value(true);
            set_timeout(
                move || {
                    if waiting.try_set_value(false).is_none() {
                        act(Action::Tick);
                    }
                },
                Duration::from_millis(u64::from(ms)),
            );
        }
    });
    let drawing = move || {
        version.track();
        figure.with_value(|f| f.draw())
    };
    let readout = move || {
        version.track();
        figure.with_value(|f| f.readout())
    };
    let controls = Memo::new(move |_| {
        version.track();
        figure.with_value(|f| f.controls())
    });
    let count = controls.with_untracked(Vec::len);
    let stage = StoredValue::new(id.clone());
    let on_hit = move |hit: String, refocus: bool| {
        if hit.is_empty() {
            return;
        }
        act(Action::Hit(hit.clone()));
        if refocus {
            browser::focus_hit(&stage.get_value(), &hit);
        }
    };
    view! {
        <div class="grid gap-3">
            <div
                id=id
                class="lf-stage"
                on:click=move |e| on_hit(browser::hit_of(&e), false)
                on:keydown=move |e| {
                    if e.key() == "Enter" || e.key() == " " {
                        let hit = browser::hit_of(&e);
                        if !hit.is_empty() {
                            e.prevent_default();
                            on_hit(hit, true);
                        }
                    }
                }
            >
                <svg
                    xmlns="http://www.w3.org/2000/svg"
                    viewBox=format!("0 0 {width} {height}")
                    class="lf-svg"
                    style=format!("max-width:{}px", width * 3 / 2)
                    role="group"
                    aria-label=readout
                    inner_html=drawing
                ></svg>
            </div>
            <p class="text-center text-sm text-fg-muted" aria-live="polite">{readout}</p>
            {(count > 0).then(|| view! {
                <div class=cn([ACTIONS, "justify-center gap-x-4 gap-y-3"])>
                    {(0..count).map(|i| view! { <ControlView controls at=i act=Callback::new(act) /> }).collect_view()}
                </div>
            })}
        </div>
    }
    .into_any()
}

/// One control of a figure. Its kind and id never change; what it shows is
/// read from the figure each time.
#[component]
fn ControlView(controls: Memo<Vec<Control>>, at: usize, act: Callback<Action>) -> impl IntoView {
    let now = move || controls.with(|c| c.get(at).cloned());
    let Some(first) = controls.with_untracked(|c| c.get(at).cloned()) else {
        return ().into_any();
    };
    let id = first.id();
    match first {
        Control::Slider {
            label,
            min,
            max,
            step,
            ..
        } => {
            let value = Signal::derive(move || match now() {
                Some(Control::Slider { value, .. }) => value,
                _ => min,
            });
            let shown = Signal::derive(move || match now() {
                Some(Control::Slider { shown, .. }) => shown,
                _ => String::new(),
            });
            view! {
                <Slider
                    label
                    min
                    max
                    step
                    value
                    shown
                    class="w-full max-w-sm"
                    on_change=Callback::new(move |v| act.run(Action::Set(id.to_owned(), v)))
                />
            }
            .into_any()
        }
        Control::Toggle { label, .. } => {
            let on =
                Signal::derive(move || matches!(now(), Some(Control::Toggle { on: true, .. })));
            view! {
                <label class=SWITCH_FIELD>
                    <Switch checked=on on_change=Callback::new(move |_| act.run(Action::Press(id.to_owned()))) />
                    {label}
                </label>
            }
            .into_any()
        }
        Control::Button { .. } => {
            let label = move || match now() {
                Some(Control::Button { label, .. }) => label,
                _ => String::new(),
            };
            let off = Signal::derive(move || {
                !matches!(now(), Some(Control::Button { enabled: true, .. }))
            });
            view! {
                <Button
                    variant=Variant::Secondary
                    size=Size::Sm
                    disabled=off
                    on_click=Callback::new(move |_| act.run(Action::Press(id.to_owned())))
                >
                    {label}
                </Button>
            }
            .into_any()
        }
        Control::Pick { label, options, .. } => {
            let chosen = Signal::derive(move || match now() {
                Some(Control::Pick { chosen, .. }) => chosen,
                _ => usize::MAX,
            });
            let pick = Callback::new(move |i: usize| act.run(Action::Pick(id.to_owned(), i)));
            if options.len() <= 4 {
                // A few options: the design system's segmented control.
                view! {
                    <div class="flex flex-wrap items-center justify-center gap-2 text-sm">
                        <span class="font-medium">{label.clone()}</span>
                        <SegmentedControl
                            label
                            small=true
                            class="max-w-full flex-wrap"
                            value=Signal::derive(move || chosen.get().to_string())
                            on_change=Callback::new(move |v: String| {
                                if let Ok(i) = v.parse() {
                                    pick.run(i);
                                }
                            })
                            items=options.into_iter().enumerate().map(|(i, o)| (i.to_string(), o)).collect()
                        />
                    </div>
                }
                .into_any()
            } else {
                // Many: chips that wrap.
                view! {
                    <div class="grid justify-items-center gap-1.5 text-sm">
                        <span class="font-medium">{label.clone()}</span>
                        <div class=cn([CHIPS, "justify-center"]) role="group" aria-label=label>
                            {options.into_iter().enumerate().map(|(i, option)| view! {
                                <button
                                    type="button"
                                    aria-pressed=move || (chosen.get() == i).to_string()
                                    class=move || step_class(if chosen.get() == i { StepState::Current } else { StepState::Upcoming })
                                    on:click=move |_| pick.run(i)
                                >
                                    {option}
                                </button>
                            }).collect_view()}
                        </div>
                    </div>
                }
                .into_any()
            }
        }
    }
}

/// Kept so a figure can be made without the page (tests of this module's
/// callers build one).
#[allow(dead_code)]
pub fn exists(spec: &FigureSpec) -> bool {
    learn_content::figure(spec).is_some_and(|f: Box<dyn Figure>| f.size().0 > 0)
}
