//! What every app of "This is Giedrius" is drawn in: the page surface with
//! the window's drag strip, the header (the app's name, its title, a note
//! and the way back to all apps) and a plain tab bar. Money, Move,
//! Settings and Learn share it, so an app is only its own screens.

use leptos::prelude::*;
use leptos::tachys::reactive_graph::OwnedView;

use crate::ds::patterns::PHONE_TAB_BAR;
use crate::ds::{
    EmptyState, Eyebrow, Heading, Icon, Lucide, Size, TABS_LIST, TABS_TRIGGER, Variant,
    button_class, cn,
};

/// A header button: an icon alone on a phone, with its words from `sm`.
pub fn header_button() -> String {
    cn([
        button_class(Variant::Secondary, Size::Md).as_str(),
        "size-9 px-0 sm:size-auto sm:h-10 sm:px-4",
    ])
}

/// An app's page: its header over its screens.
#[component]
pub fn AppFrame(
    /// The app's name, over the title ("Move").
    #[prop(into)]
    name: String,
    #[prop(into)] title: String,
    /// The small line under the title.
    #[prop(optional, into)]
    note: ViewFn,
    /// Back to the home screen.
    on_home: Callback<()>,
    /// More header buttons, after "All apps".
    #[prop(optional)]
    actions: Option<Children>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="app-surface h-full overflow-y-auto font-sans text-fg">
            // The window's drag strip: only in the app window, or it would take taps on a phone's tab bar.
            <div class="fixed inset-x-0 top-0 z-40 hidden h-10 [.glass_&]:block" data-tauri-drag-region=""></div>
            <div class="w-full min-w-0 px-4 pb-[calc(3rem+env(safe-area-inset-bottom))] pt-[calc(3rem+env(safe-area-inset-top))] sm:px-8 sm:pt-[calc(3.5rem+env(safe-area-inset-top))] xl:px-12">
                <div class="mb-6 flex items-start justify-between gap-4 sm:mb-7 sm:items-center" data-tauri-drag-region="">
                    <div class="min-w-0" data-tauri-drag-region="">
                        <Eyebrow level=Heading::P>{name}</Eyebrow>
                        <h1 class="mt-1.5 text-display font-semibold leading-none tracking-tight">{title}</h1>
                        <div class="mt-2 text-xs text-fg-muted">{note.run()}</div>
                    </div>
                    <div class="flex shrink-0 items-center gap-2">
                        <button
                            type="button"
                            class=header_button()
                            aria-label="All apps"
                            on:click=move |_| on_home.run(())
                        >
                            <Lucide icon=Icon::House size=15 />
                            <span class="sr-only sm:not-sr-only">"All apps"</span>
                        </button>
                        {actions.map(|a| a())}
                    </div>
                </div>
                {children()}
            </div>
        </div>
    }
}

/// An app's tab bar: one tab per name, the chosen one by its place.
#[component]
pub fn AppTabs(
    /// What the tabs are, for a screen reader ("Move sections").
    #[prop(into)]
    label: String,
    names: Vec<String>,
    #[prop(into)] chosen: Signal<usize>,
    on_choose: Callback<usize>,
) -> impl IntoView {
    view! {
        <div class="contents sm:mb-6 sm:flex">
            <div role="tablist" aria-label=label class=cn([TABS_LIST, PHONE_TAB_BAR])>
                {names
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| {
                        let on = move || chosen.get() == i;
                        view! {
                            <button
                                type="button"
                                role="tab"
                                aria-selected=move || on().to_string()
                                data-state=move || if on() { "active" } else { "inactive" }
                                class=cn([TABS_TRIGGER, "shrink-0 justify-center px-3 sm:px-4"])
                                on:click=move |_| on_choose.run(i)
                            >
                                {name}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
        </div>
    }
}

/// Renders `f` under its own owner: the contexts a page provides (Overview's
/// `PanelState`, …) end with it instead of reaching the next page.
pub fn owned<V>(f: impl FnOnce() -> V) -> OwnedView<V> {
    let owner = Owner::new();
    let view = owner.with(f);
    OwnedView::new_with_owner(view, owner)
}

/// Shown when an app's commands do not answer: the Mac app on its own data
/// has only Money; the other apps live on the server.
#[component]
pub fn ServerOnly(
    /// The app's name ("Move").
    app: &'static str,
    why: String,
) -> impl IntoView {
    view! {
        <EmptyState
            title=format!("{app} is not available here")
            icon=Icon::CircleAlert
            description=format!("{app}'s data lives on the server. {why}")
        />
    }
}
