//! Foldable page panels: the list a page's panels sit in, and the frame that
//! folds one of them to a single row.

use std::sync::atomic::{AtomicU32, Ordering};

use leptos::prelude::*;

use super::arrange::{DROP_TARGET, DropTarget, drag_after, drag_left};
use super::{CardTitle, Heading, Icon, Lucide, Size, Variant, button_class, cn};

/// Two columns from `md`, one below; the gap is `.page-stack`'s 1.5rem.
const PANEL_LIST: &str = "grid min-w-0 gap-6 md:grid-cols-2";
/// From this window width (1200px) a page has room for a side column.
/// `SIDE_LIST`, `SIDE_MAIN` and `SIDE_COLUMN` say it as `min-[75rem]`.
const SIDE_FROM: f64 = 1200.0;
/// A page with a side column: the main column and a 20rem one beside it.
const SIDE_LIST: &str =
    "min-[75rem]:grid-cols-[minmax(0,1fr)_20rem] min-[75rem]:items-start min-[75rem]:gap-x-8";
/// The two columns. Below `SIDE_FROM` they are no boxes at all: their panels
/// are the list's own, in the saved order (`order`).
const COLUMN: &str = "contents";
const SIDE_MAIN: &str = "min-w-0 gap-6 min-[75rem]:grid min-[75rem]:grid-cols-2";
const SIDE_COLUMN: &str = "min-w-0 gap-6 min-[75rem]:grid min-[75rem]:grid-cols-1";
/// Safety net: an open panel whose body rendered nothing takes no room. A
/// panel's `shown` is the primary way to draw nothing.
const EMPTY_OPEN_HIDDEN: &str = "has-[>[aria-expanded=true]+div:empty]:hidden";
/// A full-width panel spans both columns; a half one takes one.
const PANEL_FULL: &str = "relative min-w-0 md:col-span-2";
const PANEL_HALF: &str = "relative min-w-0";
/// In the side column a panel has the column's width.
const PANEL_SIDE: &str = "relative min-w-0 col-span-full";
/// A panel's own action and Edit layout's controls: in the gap above the
/// section's top rule, left of the fold button.
const PANEL_TOOLS: &str = "absolute bottom-full right-7 flex items-center gap-0.5";
/// A word button among the tools ("Edit plot"), as small as the fold button.
const TOOL_WORD: &str = "h-6 px-2";
/// Open: a small button at the right end of the section's top rule, in the gap above it.
const FOLD_BUTTON: &str = "absolute bottom-full right-0 size-6";
/// Folded: the whole row on the rule is the button.
const FOLDED_ROW: &str = "flat-section flex w-full min-w-0 items-center gap-3 text-left text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";
/// Edit layout, a panel with nothing to show now: one muted row on the rule.
const QUIET_ROW: &str = "flat-section flex w-full min-w-0 items-center gap-3 text-fg-muted";

/// The window is wide enough for the side column to stand beside the main one.
pub fn side_beside() -> bool {
    window()
        .inner_width()
        .ok()
        .and_then(|w| w.as_f64())
        .is_some_and(|w| w >= SIDE_FROM)
}

/// A page's panels: `main`, and `side` beside it on a wide window while
/// `columns` (both have a panel). Each panel says its place in the saved
/// order (`PanelFrame`'s `order`).
#[component]
pub fn PanelList(
    #[prop(into)] columns: Signal<bool>,
    main: Children,
    side: Children,
) -> impl IntoView {
    let class =
        move |on: &'static str, base: &'static str| cn([base, if columns.get() { on } else { "" }]);
    view! {
        <div class=move || class(SIDE_LIST, PANEL_LIST)>
            <div class=move || class(SIDE_MAIN, COLUMN)>{main()}</div>
            <div class=move || class(SIDE_COLUMN, COLUMN)>{side()}</div>
        </div>
    }
}

/// One panel. `children` mount the first time it is open and stay mounted,
/// hidden, when it folds again; a panel folded from the start loads nothing.
#[component]
pub fn PanelFrame(
    /// The panel's id, as `data-panel`, so focus can find its controls when titles repeat.
    #[prop(optional, into)]
    panel: Option<String>,
    /// Reactive, so a rename redraws the title without remounting the body.
    #[prop(into)]
    title: Signal<String>,
    #[prop(into)] summary: Signal<Option<String>>,
    #[prop(into)] folded: Signal<bool>,
    on_toggle: Callback<()>,
    #[prop(optional, into)] half: Signal<bool>,
    /// In the page's side column.
    #[prop(optional)]
    side: bool,
    /// Its place in the page's saved order.
    #[prop(optional, into)]
    order: Signal<usize>,
    /// Edit layout is on: an open panel with an empty body stays drawn, so it can be edited.
    #[prop(optional, into)]
    editing: Signal<bool>,
    /// Edit layout's controls, drawn above the top rule; empty outside it.
    #[prop(optional, into)]
    edit: ViewFn,
    /// The panel's own action (a [`PanelAction`]), left of Edit layout's controls.
    #[prop(optional, into)]
    action: ViewFn,
    /// `action` draws something now; with Edit layout off and no action,
    /// no tools are drawn at all.
    #[prop(optional, into)]
    has_action: Signal<bool>,
    /// A dragged panel may be let go here.
    #[prop(optional)]
    drop: Option<DropTarget>,
    /// Edit layout, nothing to show now: a muted row with `title`, no body.
    #[prop(optional)]
    quiet: bool,
    children: ChildrenFn,
) -> impl IntoView {
    let over = move || drop.is_some_and(|d| d.over.get());
    let class = move || {
        cn([
            if side {
                PANEL_SIDE
            } else if half.get() {
                PANEL_HALF
            } else {
                PANEL_FULL
            },
            if editing.get() { "" } else { EMPTY_OPEN_HIDDEN },
            if over() { DROP_TARGET } else { "" },
        ])
    };
    let accepts = move || drop.is_some_and(|d| d.accepts.get_untracked());
    let on_dragover = move |e: leptos::ev::DragEvent| {
        let Some(d) = drop.filter(|_| accepts()) else {
            return;
        };
        e.prevent_default();
        if let Some(after) = drag_after(&e, false) {
            d.on_over.run(after);
        }
    };
    let on_dragleave = move |e: leptos::ev::DragEvent| {
        if let Some(d) = drop.filter(|_| accepts())
            && drag_left(&e)
        {
            d.on_leave.run(());
        }
    };
    let on_drop = move |e: leptos::ev::DragEvent| {
        if let Some(d) = drop.filter(|_| accepts()) {
            e.prevent_default();
            d.on_drop.run(());
        }
    };
    let edit = move || {
        (editing.get() || has_action.get())
            .then(|| view! { <div class=PANEL_TOOLS>{action.run()}{edit.run()}</div> })
    };
    if quiet {
        return view! {
            <section class=class style:order=move || order.get().to_string() data-panel=panel.clone() on:dragover=on_dragover on:dragleave=on_dragleave on:drop=on_drop>
                {edit.clone()}
                <div class=QUIET_ROW>
                    <CardTitle level=Heading::Span class="min-w-0 truncate">{move || title.get()}</CardTitle>
                    <span class="ml-auto truncate text-sm">"Nothing to show now"</span>
                </div>
            </section>
        }
        .into_any();
    }
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let body_id = format!("panel-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let mounted =
        Memo::new(move |was: Option<&bool>| was.copied().unwrap_or(false) || !folded.get());
    let open_class = cn([
        button_class(Variant::Ghost, Size::IconSm).as_str(),
        FOLD_BUTTON,
    ]);
    view! {
        <section class=class style:order=move || order.get().to_string() data-panel=panel.clone() on:dragover=on_dragover on:dragleave=on_dragleave on:drop=on_drop>
            {edit.clone()}
            // One button for both states, so focus stays on it across a toggle.
            <button
                type="button"
                class=move || if folded.get() { FOLDED_ROW.to_owned() } else { open_class.clone() }
                aria-expanded=move || (!folded.get()).to_string()
                aria-controls=body_id.clone()
                aria-label=move || (!folded.get()).then(|| format!("Fold {}", title.get()))
                on:click=move |_| on_toggle.run(())
            >
                {move || {
                    folded
                        .get()
                        .then(move || {
                            view! {
                                <span class="flex min-w-0 flex-1 flex-col gap-0.5 sm:flex-row sm:items-center sm:gap-3">
                                    <CardTitle level=Heading::Span class="min-w-0 truncate">{move || title.get()}</CardTitle>
                                    <span class="truncate text-sm text-fg-muted sm:ml-auto">{move || summary.get()}</span>
                                </span>
                            }
                        })
                }}
                {move || {
                    let icon = if folded.get() { Icon::ChevronDown } else { Icon::ChevronUp };
                    view! { <span class="inline-flex shrink-0 text-fg-muted"><Lucide icon=icon size=16 /></span> }
                }}
            </button>
            <div id=body_id hidden=move || folded.get()>
                {move || mounted.get().then(|| children())}
            </div>
        </section>
    }
    .into_any()
}

/// A small word button among a panel's tools, such as "Edit plot".
#[component]
pub fn PanelAction(
    #[prop(into)] text: String,
    /// The `aria-label`: the text plus what it acts on.
    #[prop(into)]
    aria: String,
    on_click: Callback<()>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class=cn([button_class(Variant::Ghost, Size::Sm).as_str(), TOOL_WORD])
            aria-label=aria
            on:click=move |_| on_click.run(())
        >
            {text}
        </button>
    }
}
