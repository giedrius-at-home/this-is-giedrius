//! The way around "This is Giedrius": a sidebar beside every app with the
//! apps and the pages of the one on screen. Between a phone and a
//! wide window, or folded by the owner, it is a rail of icons and the app's
//! own tab bar shows its pages; on a phone it is a bar at the bottom.

use leptos::prelude::*;

use crate::browser;
use crate::ds::{Icon, Lucide, cn};
use crate::pairs::SavedPairs;
use crate::split::Split;
use crate::{Apps, Which};

/// A page of the app on screen, as the sidebar lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageLink {
    pub id: String,
    pub name: String,
    pub icon: Icon,
    /// It is the one on screen.
    pub on: bool,
}

/// What the app on screen told the sidebar. Plain values, not the app's own
/// signals: those end with the app, the sidebar does not.
#[derive(Clone, Copy, Debug)]
pub struct Nav {
    pages: RwSignal<Vec<PageLink>>,
    choose: RwSignal<Option<Callback<String>>>,
    /// A page to go to once its app has listed it.
    wanted: RwSignal<Option<(Which, String)>>,
}

impl Nav {
    pub fn new() -> Self {
        Self {
            pages: RwSignal::new(Vec::new()),
            choose: RwSignal::new(None),
            wanted: RwSignal::new(None),
        }
    }
}

impl Nav {
    /// The name of the page on screen, while the sidebar is open to list it.
    pub fn page_name(&self) -> Option<String> {
        self.pages
            .with(|p| p.iter().find(|p| p.on).map(|p| p.name.clone()))
    }
}

impl Nav {
    /// The id and name of the page on screen.
    pub fn page_on(&self) -> Option<(String, String)> {
        self.pages.with(|p| {
            p.iter()
                .find(|p| p.on)
                .map(|p| (p.id.clone(), p.name.clone()))
        })
    }

    /// A page was asked for and is not on screen yet.
    pub fn on_the_way(&self) -> bool {
        self.wanted.with(Option::is_some)
    }
}

/// How long a page asked for is waited for: one that is gone never comes.
const WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Go to `app`'s page `page` once the app lists it; empty asks for nothing.
/// The caller shows the app.
pub fn ask(nav: Nav, app: Which, page: &str) {
    let asked = (!page.is_empty()).then(|| (app, page.to_owned()));
    nav.wanted.set(asked.clone());
    if asked.is_some() {
        set_timeout(
            move || {
                if nav.wanted.try_get_untracked().flatten() == asked {
                    nav.wanted.try_set(None);
                }
            },
            WAIT,
        );
    }
}

/// Each app lists its pages in a `Nav` of its own, since one kept for its
/// open panel stays drawn; the sidebar shows the list of the one on screen.
pub fn show_while(own: Nav, sidebar: Nav, app: Which, on_screen: impl Fn() -> bool + 'static) {
    Effect::new(move |_| {
        let (pages, choose) = (own.pages.get(), own.choose.get());
        let wanted = sidebar.wanted.get();
        if !on_screen() {
            return;
        }
        let asked = wanted
            .filter(|(to, id)| *to == app && pages.iter().any(|p| p.id == *id))
            .map(|(_, id)| id);
        sidebar.pages.set(pages);
        sidebar.choose.set(choose);
        if let (Some(id), Some(choose)) = (asked, choose) {
            untrack(|| choose.run(id));
            sidebar.wanted.set(None);
        }
    });
}

/// List an app's pages in the sidebar for as long as the app is on screen.
pub fn list_pages(
    pages: impl Fn() -> Vec<PageLink> + 'static,
    choose: impl Fn(String) + Send + Sync + 'static,
) {
    let nav = expect_context::<Nav>();
    nav.choose.set(Some(Callback::new(choose)));
    Effect::new(move |_| {
        let now = pages();
        if nav.pages.with_untracked(|p| *p != now) {
            nav.pages.set(now);
        }
    });
    on_cleanup(move || {
        nav.pages.try_set(Vec::new());
        nav.choose.try_set(None);
    });
}

/// `list_pages` for an app whose pages are a fixed list: the icon and
/// the name of each.
pub fn list_named<T: Copy + PartialEq + Send + Sync + 'static>(
    all: &'static [T],
    shows: fn(T) -> (Icon, &'static str),
    chosen: impl Fn() -> T + 'static,
    choose: impl Fn(T) + Send + Sync + 'static,
) {
    list_pages(
        move || links(all, shows, chosen()),
        move |id| {
            if let Some(t) = all.iter().find(|t| shows(**t).1 == id) {
                choose(*t);
            }
        },
    );
}

fn links<T: Copy + PartialEq>(
    all: &[T],
    shows: fn(T) -> (Icon, &'static str),
    now: T,
) -> Vec<PageLink> {
    all.iter()
        .map(|t| {
            let (icon, name) = shows(*t);
            PageLink {
                id: name.to_owned(),
                name: name.to_owned(),
                icon,
                on: *t == now,
            }
        })
        .collect()
}

/// The apps, as the sidebar and the phone's bar show them.
const APPS: [(Which, Icon, &str); 4] = [
    (Which::Day, Icon::CalendarDays, "My day"),
    (Which::Money, Icon::Wallet, "Money"),
    (Which::Move, Icon::Activity, "Move"),
    (Which::Learn, Icon::GraduationCap, "Learn"),
];

/// Where the fold is kept on this device.
const FOLDED: &str = "sidebar.folded";

const ROW: &str = "flex w-full min-w-0 items-center rounded-md text-left transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";

/// The colour of an app (`data-accent` in the design tokens).
pub fn accent(app: Which) -> &'static str {
    match app {
        Which::Day => "day",
        Which::Move => "personal",
        Which::Learn => "learn",
        _ => "finance",
    }
}

pub fn name_of(app: Which) -> &'static str {
    if app == Which::Settings {
        return "Settings";
    }
    APPS.iter().find(|a| a.0 == app).map_or("", |a| a.2)
}

/// The sidebar, from `sm` up.
#[component]
pub fn Sidebar() -> impl IntoView {
    let which = expect_context::<Apps>().0;
    let nav = expect_context::<Nav>();
    let folded = RwSignal::new(browser::remembered(FOLDED) == "yes");
    // The app's own tab bar hides while the sidebar lists the pages (glass.css).
    Effect::new(move |_| browser::set_sidebar(if folded.get() { "folded" } else { "open" }));
    // Words show only in the open sidebar, which is only from `lg`.
    let words = move |class: &'static str| {
        move || {
            cn([
                class,
                if folded.get() {
                    "sr-only"
                } else {
                    "sr-only lg:not-sr-only"
                },
            ])
        }
    };
    let fold = move |_| {
        folded.update(|f| *f = !*f);
        browser::remember(FOLDED, if folded.get_untracked() { "yes" } else { "" });
    };
    let fold_label = move || {
        if folded.get() {
            "Open the sidebar"
        } else {
            "Fold the sidebar"
        }
    };
    let split = expect_context::<Split>();
    let app = move |(to, icon, name): (Which, Icon, &'static str)| {
        let on = move || which.get() == to;
        view! {
            <button
                type="button"
                title=name
                aria-current=move || on().then_some("true")
                class=move || cn([
                    ROW,
                    "min-h-12 gap-3 px-1.5",
                    if on() { "bg-card-strong shadow-xs dark:bg-accent-soft" } else { "hover:bg-border dark:hover:bg-fg/10" },
                ])
                // ⌘-click opens it on the right, as dragging it there does.
                on:click=move |e| {
                    if e.meta_key() || e.ctrl_key() {
                        split.open(to, String::new());
                    } else {
                        nav.wanted.set(None);
                        which.set(to);
                    }
                }
                on:pointerdown=move |e| split.hold(&e, to, String::new(), name.to_owned(), false)
            >
                <span
                    data-accent=accent(to)
                    class=move || cn([
                        "flex size-9 shrink-0 items-center justify-center rounded-md",
                        if on() { "bg-accent text-page" } else { "bg-border text-fg" },
                    ])
                >
                    <Lucide icon=icon size=18 />
                </span>
                <span class=words("truncate text-lg font-semibold")>{name}</span>
            </button>
        }
    };
    view! {
        <nav
            aria-label="Apps and pages"
            class=move || cn([
                "hidden h-full shrink-0 flex-col gap-5 overflow-y-auto border-r border-border bg-card-muted px-2 dark:border-fg/10 dark:bg-fg/[0.03] pb-3 pt-3 sm:flex [.glass_&]:pt-12",
                if folded.get() { "w-16" } else { "w-16 lg:w-56" },
            ])
        >
            <div class=move || cn([
                "flex items-center justify-center gap-2",
                if folded.get() { "" } else { "lg:justify-between" },
            ])>
                <button
                    type="button"
                    title="All apps"
                    aria-label="All apps"
                    class=move || cn([
                        "min-h-9 min-w-0 truncate rounded-md px-2.5 text-left text-sm font-bold hover:bg-border focus-visible:outline-2 focus-visible:outline-ring",
                        if folded.get() { "hidden" } else { "hidden lg:block" },
                    ])
                    on:click=move |_| which.set(Which::Home)
                >
                    "This is Giedrius"
                </button>
                <button
                    type="button"
                    title="All apps"
                    aria-label="All apps"
                    class=move || cn([
                        "flex size-9 shrink-0 items-center justify-center rounded-md hover:bg-border focus-visible:outline-2 focus-visible:outline-ring",
                        if folded.get() { "" } else { "lg:hidden" },
                    ])
                    on:click=move |_| which.set(Which::Home)
                >
                    <Lucide icon=Icon::House size=17 />
                </button>
                <button
                    type="button"
                    aria-label=fold_label
                    title=fold_label
                    class=move || cn([
                        "hidden size-9 shrink-0 items-center justify-center rounded-md hover:bg-border focus-visible:outline-2 focus-visible:outline-ring lg:flex",
                        if folded.get() { "lg:hidden" } else { "" },
                    ])
                    on:click=fold
                >
                    <Lucide icon=Icon::PanelLeft size=17 />
                </button>
            </div>
            <div class="grid gap-1">{APPS.map(app).collect_view()}</div>
            {move || (!folded.get() && nav.pages.with(|p| !p.is_empty())).then(|| view! {
                <div role="group" aria-label=move || name_of(which.get()) class="hidden gap-0.5 lg:grid">
                    // The apps have a row of their own above; Settings does not.
                    {move || (which.get() == Which::Settings).then(|| view! {
                        <span class="flex items-center gap-3 px-3 pb-2 text-lg font-semibold">
                            <Lucide icon=Icon::Settings size=18 />
                            {name_of(Which::Settings)}
                        </span>
                    })}
                    <For each=move || nav.pages.get() key=|p| (p.id.clone(), p.name.clone(), p.on) let:page>
                        <button
                            type="button"
                            aria-current=page.on.then_some("page")
                            class=cn([
                                ROW,
                                "min-h-9 gap-3 px-3 text-sm",
                                if page.on { "bg-border font-semibold" } else { "font-medium hover:bg-border" },
                            ])
                            on:pointerdown={
                                let (id, name) = (page.id.clone(), page.name.clone());
                                move |e| {
                                    let app = which.get_untracked();
                                    if app != Which::Settings {
                                        split.hold(&e, app, id.clone(), name.clone(), false);
                                    }
                                }
                            }
                            on:click={
                                let id = page.id.clone();
                                move |e| {
                                    let app = which.get_untracked();
                                    if (e.meta_key() || e.ctrl_key()) && app != Which::Settings {
                                        split.open(app, id.clone());
                                        return;
                                    }
                                    nav.wanted.set(None);
                                    if let Some(go) = nav.choose.get_untracked() {
                                        go.run(id.clone());
                                    }
                                }
                            }
                        >
                            <Lucide icon=page.icon size=16 />
                            <span class="truncate">{page.name.clone()}</span>
                        </button>
                    </For>
                </div>
            })}
            {move || (!folded.get()).then(|| view! { <SavedPairs /> })}
            <div class="mt-auto grid gap-1">
                {move || folded.get().then(|| view! {
                    <button
                        type="button"
                        aria-label=fold_label
                        title=fold_label
                        class=cn([ROW, "hidden min-h-10 justify-center hover:bg-border lg:flex"])
                        on:click=fold
                    >
                        <Lucide icon=Icon::PanelLeft size=17 />
                    </button>
                })}
            </div>
        </nav>
    }
}

/// The apps on a phone: a bar under the page.
#[component]
pub fn PhoneBar() -> impl IntoView {
    let which = expect_context::<Apps>().0;
    let app = move |(to, icon, name): (Which, Icon, &'static str)| {
        let on = move || which.get() == to;
        view! {
            <button
                type="button"
                aria-current=move || on().then_some("true")
                class=move || cn([
                    "grid min-h-13 justify-items-center gap-1 rounded-md py-1.5 text-xs font-semibold focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring",
                    if on() { "bg-contrast text-fg-on-contrast" } else { "text-fg" },
                ])
                on:click=move |_| which.set(to)
            >
                <Lucide icon=icon size=18 />
                {name}
            </button>
        }
    };
    view! {
        <nav
            aria-label="Apps"
            class="grid shrink-0 auto-cols-fr grid-flow-col gap-1 border-t border-border bg-card-muted px-2 pt-1.5 pb-[calc(0.375rem+env(safe-area-inset-bottom))] sm:hidden"
        >
            {APPS.map(app).collect_view()}
        </nav>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_link_per_page_and_the_chosen_one_is_on() {
        let shows = |n: u8| (Icon::Check, if n == 1 { "One" } else { "Two" });
        let got = links(&[1_u8, 2], shows, 2);
        let names: Vec<_> = got.iter().map(|l| (l.name.as_str(), l.on)).collect();
        assert_eq!(names, [("One", false), ("Two", true)]);
    }
}
