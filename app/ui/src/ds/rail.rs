//! The black rail the apps are on: round icon buttons, each with its name
//! beside it while it is pointed at or has the focus.

use leptos::ev;
use leptos::html;
use leptos::prelude::*;

use super::{Icon, Lucide, cn};

const BUTTON: &str = "group/rail relative flex size-11 shrink-0 items-center justify-center rounded-pill transition-colors hover:bg-rail-fg/10 hover:text-rail-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-rail-fg";
const ON: &str = "bg-rail-fg/15 text-rail-fg";
/// The name: on the page beside the rail, over whatever is there.
const NAME: &str = "pointer-events-none absolute left-full z-50 ml-2.5 whitespace-nowrap rounded-sm bg-contrast px-2.5 py-1.5 text-sm font-semibold text-fg-on-contrast opacity-0 shadow-pop transition-opacity group-hover/rail:opacity-100 group-focus-visible/rail:opacity-100";

/// One place to go, as its icon.
#[component]
pub fn RailButton(
    icon: Icon,
    #[prop(into)] name: String,
    /// It is where the owner is.
    #[prop(optional, into)]
    on: Signal<bool>,
    on_click: Callback<ev::MouseEvent>,
    /// To be dragged to a side of the split.
    #[prop(optional, into)]
    on_hold: Option<Callback<ev::PointerEvent>>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            aria-label=name.clone()
            aria-current=move || on.get().then_some("true")
            class=move || cn([BUTTON, if on.get() { ON } else { "" }])
            on:click=move |e| on_click.run(e)
            on:pointerdown=move |e| {
                if let Some(hold) = on_hold {
                    hold.run(e);
                }
            }
        >
            <Lucide icon=icon size=19 />
            <span aria-hidden="true" class=NAME>{name.clone()}</span>
        </button>
    }
}

/// A button of the rail that opens a short list beside it; Escape or a click
/// elsewhere closes it, and so does `open` set to false.
#[component]
pub fn RailMenu(
    icon: Icon,
    #[prop(into)] name: String,
    open: RwSignal<bool>,
    children: ChildrenFn,
) -> impl IntoView {
    let whole = NodeRef::<html::Div>::new();
    let children = StoredValue::new(children);
    let outside = window_event_listener(ev::pointerdown, move |e| {
        let inside = whole.get_untracked().is_some_and(|el| {
            let node = e.target().and_then(|t| {
                use wasm_bindgen::JsCast;
                t.dyn_into::<web_sys::Node>().ok()
            });
            el.contains(node.as_ref())
        });
        if !inside && open.get_untracked() {
            open.set(false);
        }
    });
    let escape = window_event_listener(ev::keydown, move |e| {
        if e.key() == "Escape" && open.get_untracked() {
            open.set(false);
        }
    });
    on_cleanup(move || {
        outside.remove();
        escape.remove();
    });
    view! {
        <div node_ref=whole class="relative">
            <button
                type="button"
                aria-label=name.clone()
                aria-expanded=move || open.get().to_string()
                class=move || cn([BUTTON, if open.get() { ON } else { "" }])
                on:click=move |_| open.update(|o| *o = !*o)
            >
                <Lucide icon=icon size=19 />
                <span aria-hidden="true" class=move || cn([NAME, if open.get() { "hidden" } else { "" }])>{name.clone()}</span>
            </button>
            {move || open.get().then(|| view! {
                <div class="popup absolute left-full top-0 z-50 ml-2.5 grid w-64 gap-0.5 rounded-lg border border-border bg-card-strong p-2 text-fg shadow-pop">
                    {children.with_value(|c| c())}
                </div>
            })}
        </div>
    }
}
