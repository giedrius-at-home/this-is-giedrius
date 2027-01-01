//! The way around "This is Giedrius": a black rail of icons beside every app,
//! with the apps, the saved pairs and Settings; on a phone it is a bar at the
//! bottom. An app's own tab bar shows its pages.

use leptos::prelude::*;

use crate::ds::{Icon, Lucide, RailButton, cn};
use crate::pairs::SavedPairs;
use crate::split::Split;
use crate::{Apps, Which};

/// A page of the app on screen, as the tabs over it name it.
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

/// The rail, from `sm` up. Below the window's own buttons in the app window.
#[component]
pub fn Sidebar() -> impl IntoView {
    let which = expect_context::<Apps>().0;
    let nav = expect_context::<Nav>();
    let split = expect_context::<Split>();
    let go = move |to: Which| {
        nav.wanted.set(None);
        which.set(to);
    };
    let app = move |(to, icon, name): (Which, Icon, &'static str)| {
        view! {
            <RailButton
                icon
                name
                on=Signal::derive(move || which.get() == to)
                // ⌘-click opens it on the right, as dragging it there does.
                on_click=Callback::new(move |e: leptos::ev::MouseEvent| {
                    if e.meta_key() || e.ctrl_key() {
                        split.open(to, String::new());
                    } else {
                        go(to);
                    }
                })
                on_hold=Callback::new(move |e| split.hold(&e, to, String::new(), name.to_owned(), false))
            />
        }
    };
    view! {
        <nav
            aria-label="Apps"
            class="relative z-[43] hidden h-full w-17 shrink-0 flex-col items-center gap-2 py-4 text-rail-fg/65 sm:flex [.glass_&]:pt-12"
        >
            <RailButton
                icon=Icon::House
                name="All apps"
                on=Signal::derive(move || which.get() == Which::Home)
                on_click=Callback::new(move |_| go(Which::Home))
            />
            <span class="h-3 shrink-0"></span>
            {APPS.map(app).collect_view()}
            <span class="flex-1"></span>
            <SavedPairs />
            <RailButton
                icon=Icon::Settings
                name=name_of(Which::Settings)
                on=Signal::derive(move || which.get() == Which::Settings)
                on_click=Callback::new(move |_| go(Which::Settings))
            />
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
                    "grid min-h-13 justify-items-center gap-1 rounded-lg py-1.5 text-xs font-medium focus-visible:outline-2 focus-visible:outline-rail-fg",
                    if on() { "bg-rail-fg/15 text-rail-fg" } else { "" },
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
            class="grid shrink-0 auto-cols-fr grid-flow-col gap-1 px-2 pt-1.5 text-rail-fg/65 pb-[calc(0.375rem+env(safe-area-inset-bottom))] sm:hidden"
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
