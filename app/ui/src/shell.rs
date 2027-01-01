//! What every app of "This is Giedrius" is drawn in: the page surface with
//! the window's drag strip, the header (the app's name, its title and a
//! note), the way to Settings, and a plain tab bar. The way to the other apps is
//! `sidebar`. Every app shares it, so an app is only its own screens.

use leptos::prelude::*;

use crate::ds::patterns::PHONE_TAB_BAR;
use crate::ds::{EmptyState, Eyebrow, Heading, Icon, Lucide, TABS_LIST, TABS_TRIGGER, cn};
use crate::settings::SettingsButton;

/// What a page is drawn in: one centred column on the panel.
const PAGE: &str = "mx-auto w-full min-w-0 max-w-[80rem] px-4 pb-12 pt-[calc(1.5rem+env(safe-area-inset-top))] sm:px-8 sm:pb-14 sm:pt-6";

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
    /// The header's buttons, before the one to Settings.
    #[prop(optional)]
    actions: Option<Children>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="app-surface h-full overflow-y-auto font-sans text-fg">
            // The window's drag strip: only in the app window, or it would take taps on a phone's tab bar.
            <div class="fixed inset-x-0 top-0 z-40 hidden h-10 [.glass_&]:block" data-tauri-drag-region=""></div>
                <main class=PAGE>
                <div class="mb-7 flex items-start justify-between gap-4 sm:items-center" data-tauri-drag-region="">
                    <div class="min-w-0" data-tauri-drag-region="">
                        <Eyebrow level=Heading::P>{name}</Eyebrow>
                        <h1 class="mt-1.5 text-display font-medium leading-none tracking-tight">{title}</h1>
                        <div class="mt-2 text-xs text-fg-muted">{note.run()}</div>
                    </div>
                    <div class="flex shrink-0 items-center gap-2">
                        {actions.map(|a| a())}
                        <SettingsButton />
                    </div>
                </div>
                {children()}
                </main>
        </div>
    }
}

/// An app's tab bar: an icon and a name per tab, the chosen one by its place.
#[component]
pub fn AppTabs(
    /// What the tabs are, for a screen reader ("Move sections").
    #[prop(into)]
    label: String,
    tabs: Vec<(Icon, String)>,
    #[prop(into)] chosen: Signal<usize>,
    on_choose: Callback<usize>,
) -> impl IntoView {
    view! {
        <div class="tab-row contents sm:mb-6 sm:flex">
            <div role="tablist" aria-label=label class=cn([TABS_LIST, PHONE_TAB_BAR])>
                {tabs
                    .into_iter()
                    .enumerate()
                    .map(|(i, (icon, name))| {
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
                                <Lucide icon=icon size=16 />
                                {name}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
        </div>
    }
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
