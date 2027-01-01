//! Foldable page panels: the frame that folds one of them to a single row, and
//! the menu that picks one. `board` is where they stand.

use std::sync::atomic::{AtomicU32, Ordering};

use leptos::prelude::*;

use super::{CardTitle, Heading, Icon, Lucide, Size, Variant, button_class, cn};
use crate::browser;

/// The row that picks which of a page's sections is shown.
pub const SWITCHER_ROW: &str = "mb-6 flex justify-center";
/// Its pills wrap rather than scroll, so every section is in sight.
pub const SWITCHER: &str = "max-w-full flex-wrap justify-center rounded-xl";
/// From this window width (1180px) a page with a section menu shows it: below
/// it, the menu and the app sidebar leave the section too little room.
const MENU_FROM: f64 = 1180.0;
/// With the split open the page is this much narrower.
const MENU_FROM_SPLIT: f64 = 1800.0;
/// The menu beside the chosen section.
const MENU_PAGE: &str = "grid grid-cols-[13rem_minmax(0,1fr)] items-start gap-8";
const MENU: &str = "card sticky top-10 grid gap-1";
const MENU_ITEM: &str = "min-h-9 w-full rounded-sm px-3 py-1.5 text-left text-sm text-fg-muted transition-colors hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring data-[state=on]:bg-contrast data-[state=on]:font-medium data-[state=on]:text-fg-on-contrast";
/// Safety net: an open panel whose body rendered nothing takes no room. A
/// panel's `shown` is the primary way to draw nothing.
const EMPTY_OPEN_HIDDEN: &str = "has-[>[aria-expanded=true]+div:empty]:hidden";
/// A panel's own action and Edit layout's controls: on the top edge of its
/// box, left of the fold button.
const PANEL_TOOLS: &str =
    "absolute -top-3 right-12 z-20 flex items-center gap-0.5 rounded-pill bg-card-strong";
/// A word button among the tools ("Edit plot"), as small as the fold button.
const TOOL_WORD: &str = "h-6 px-2";
/// Open: a small round button on the top edge of the panel's box.
const FOLD_BUTTON: &str = "absolute -top-3 right-4 z-20 size-6 border border-border bg-card-strong";
/// Outside Edit layout the fold button waits until the panel is pointed at.
const FOLD_QUIET: &str = "opacity-0 transition-opacity group-hover/panel:opacity-100 focus-visible:opacity-100 [@media(hover:none)]:hidden";
/// Folded: the whole row on the rule is the button.
const FOLDED_ROW: &str = "card flex w-full min-w-0 items-center gap-3 text-left text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";
/// Edit layout, a panel with nothing to show now: one muted row on the rule.
const QUIET_ROW: &str = "card flex w-full min-w-0 items-center gap-3 text-fg-muted";

fn window_from(width: f64) -> bool {
    window()
        .inner_width()
        .ok()
        .and_then(|w| w.as_f64())
        .is_some_and(|w| w >= width)
}

/// The window is wide enough for a section menu; follows its size.
pub fn menu_beside() -> Memo<bool> {
    // A second side takes its share of the window.
    let from = || {
        window_from(if browser::split_open() {
            MENU_FROM_SPLIT
        } else {
            MENU_FROM
        })
    };
    let wide = RwSignal::new(from());
    let handle = window_event_listener(leptos::ev::resize, move |_| {
        wide.set(from());
    });
    on_cleanup(move || handle.remove());
    Memo::new(move |_| wide.get())
}

/// A page's section menu beside `children` while `on`; else `children` alone,
/// which stay mounted across a change.
#[component]
pub fn SectionMenu(
    #[prop(into)] on: Signal<bool>,
    /// (id, title) of every section.
    #[prop(into)]
    items: Signal<Vec<(String, String)>>,
    #[prop(into)] chosen: Signal<String>,
    on_choose: Callback<String>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class=move || if on.get() { MENU_PAGE } else { "" }>
            {move || on.get().then(|| view! {
                <nav aria-label="Sections" class=MENU>
                    <For each=move || items.get() key=|i| i.clone() children=move |(id, title)| {
                        let id = StoredValue::new(id);
                        let here = move || id.with_value(|id| chosen.with(|c| c == id));
                        view! {
                            <button
                                type="button"
                                class=MENU_ITEM
                                aria-current=move || here().then_some("true")
                                data-state=move || if here() { "on" } else { "off" }
                                on:click=move |_| on_choose.run(id.get_value())
                            >
                                {title}
                            </button>
                        }
                    } />
                </nav>
            })}
            <div class="min-w-0">{children()}</div>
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
    /// On a page with a section menu: whether this is the chosen section. The
    /// others are not drawn, and the chosen one has no fold button.
    #[prop(optional, into)]
    in_menu: Signal<Option<bool>>,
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
    /// Edit layout, nothing to show now: a muted row with `title`, no body.
    #[prop(optional)]
    quiet: bool,
    children: ChildrenFn,
) -> impl IntoView {
    let class = move || {
        cn([
            "group/panel relative min-w-0",
            if editing.get() { "" } else { EMPTY_OPEN_HIDDEN },
            if in_menu.get() == Some(false) {
                "hidden"
            } else {
                ""
            },
        ])
    };
    let edit = move || {
        (editing.get() || has_action.get())
            .then(|| view! { <div class=PANEL_TOOLS>{action.run()}{edit.run()}</div> })
    };
    if quiet {
        return view! {
            <section class=class data-panel=panel.clone()>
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
        <section class=class data-panel=panel.clone()>
            {edit.clone()}
            // One button for both states, so focus stays on it across a toggle.
            <button
                type="button"
                hidden=move || in_menu.get().is_some()
                class=move || match (folded.get(), editing.get()) {
                    (true, _) => FOLDED_ROW.to_owned(),
                    (false, true) => open_class.clone(),
                    (false, false) => cn([open_class.as_str(), FOLD_QUIET]),
                }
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
