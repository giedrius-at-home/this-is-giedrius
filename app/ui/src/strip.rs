//! The page tabs over the page, as a browser's: each remembers an app and
//! one of its pages. The tab on screen follows wherever the owner goes; the
//! others wait where they were left. They are kept on this device.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use crate::browser;
use crate::ds::{Icon, Lucide, cn};
use crate::sidebar;
use crate::split::Split;
use crate::{Apps, Which};

/// Where the tabs are kept.
const KEPT: &str = "page-tabs";

/// One tab: where it was left.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Spot {
    /// The app's address fragment; empty for the home screen.
    app: String,
    /// The page's id, as the sidebar lists it; empty for none.
    page: String,
    name: String,
}

impl Spot {
    fn home() -> Self {
        Self {
            app: String::new(),
            page: String::new(),
            name: "All apps".into(),
        }
    }

    fn app(&self) -> Which {
        Which::from_address(&self.app, "")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Strip {
    tabs: Vec<Spot>,
    on: usize,
}

impl Strip {
    fn from_kept(kept: &str) -> Self {
        let mut strip = serde_json::from_str::<Self>(kept)
            .ok()
            .filter(|s| !s.tabs.is_empty())
            .unwrap_or_else(|| Self {
                tabs: vec![Spot::home()],
                on: 0,
            });
        strip.on = strip.on.min(strip.tabs.len() - 1);
        strip
    }

    fn open(&mut self) {
        self.tabs.push(Spot::home());
        self.on = self.tabs.len() - 1;
    }

    /// Close the tab at `at`, never the last one. True when the one on screen
    /// went, so another has to be shown.
    fn close(&mut self, at: usize) -> bool {
        if self.tabs.len() < 2 || at >= self.tabs.len() {
            return false;
        }
        let was_on = at == self.on;
        self.tabs.remove(at);
        if at < self.on {
            self.on -= 1;
        }
        self.on = self.on.min(self.tabs.len() - 1);
        was_on
    }
}

/// The strip of tabs, from `sm` up.
#[component]
pub fn TabStrip() -> impl IntoView {
    let Apps(which, nav) = expect_context::<Apps>();
    let split = expect_context::<Split>();
    let strip = RwSignal::new(Strip::from_kept(&browser::remembered(KEPT)));
    // The tab on screen is wherever the owner is.
    Effect::new(move |_| {
        let app = which.get();
        let page = nav.page_on();
        // On the way to another tab's page: not there yet.
        if nav.on_the_way() {
            return;
        }
        let spot = match (app, page) {
            (Which::Home, _) => Spot::home(),
            (_, Some((page, name))) => Spot {
                app: app.hash().into(),
                page,
                name,
            },
            (_, None) => Spot {
                app: app.hash().into(),
                page: String::new(),
                name: sidebar::name_of(app).into(),
            },
        };
        if strip.with_untracked(|s| s.tabs[s.on] != spot) {
            strip.update(|s| s.tabs[s.on] = spot);
        }
    });
    Effect::new(move |_| {
        if let Ok(kept) = strip.with(serde_json::to_string) {
            browser::remember(KEPT, &kept);
        }
    });
    let show = move || {
        let spot = strip.with_untracked(|s| s.tabs[s.on].clone());
        sidebar::ask(nav, spot.app(), &spot.page);
        which.set(spot.app());
    };
    let choose = move |at: usize| {
        strip.update(|s| s.on = at.min(s.tabs.len() - 1));
        show();
    };
    let close = move |at: usize| {
        if strip.try_update(|s| s.close(at)).unwrap_or(false) {
            show();
        }
    };
    let open = move |_| {
        strip.update(Strip::open);
        show();
    };
    let tabs = move || {
        let Strip { tabs, on } = strip.get();
        let many = tabs.len() > 1;
        tabs.into_iter()
            .enumerate()
            .map(|(at, spot)| {
                let app = spot.app();
                let title = match app {
                    Which::Home => spot.name.clone(),
                    _ => format!("{}: {}", sidebar::name_of(app), spot.name),
                };
                let here = at == on;
                let (page, name) = (spot.page.clone(), spot.name.clone());
                view! {
                    <div class=cn([
                        "flex min-w-24 max-w-52 shrink items-center rounded-md",
                        if here { "bg-card-strong shadow-xs dark:border dark:border-fg/10 dark:bg-fg/10" } else { "text-fg-muted hover:bg-border" },
                    ])>
                        <button
                            type="button"
                            title=title
                            aria-current=here.then_some("page")
                            class="flex min-h-8 min-w-0 flex-1 items-center gap-2 px-3 text-left text-sm font-medium focus-visible:outline-2 focus-visible:outline-ring"
                            on:click=move |_| choose(at)
                            on:pointerdown=move |e| {
                                if app != Which::Settings {
                                    split.hold(&e, app, page.clone(), name.clone(), true);
                                }
                            }
                        >
                            <span aria-hidden="true" data-accent=sidebar::accent(app) class="size-2 shrink-0 rounded-pill bg-accent"></span>
                            <span class="truncate">{spot.name.clone()}</span>
                        </button>
                        {many.then(|| view! {
                            <button
                                type="button"
                                aria-label=format!("Close the tab {}", spot.name)
                                title="Close tab"
                                class="mr-1 flex size-6 shrink-0 items-center justify-center rounded-md hover:bg-border focus-visible:outline-2 focus-visible:outline-ring"
                                on:click=move |_| close(at)
                            >
                                <Lucide icon=Icon::X size=13 />
                            </button>
                        })}
                    </div>
                }
            })
            .collect_view()
    };
    view! {
        // Over the window's drag strip, which would take the clicks.
        <nav
            aria-label="Open tabs"
            class="tab-strip relative z-[41] hidden shrink-0 items-center gap-1 overflow-x-auto px-6 pt-2 sm:flex"
            data-tauri-drag-region=""
        >
            {tabs}
            <button
                type="button"
                aria-label="New tab"
                title="New tab"
                class="flex size-7 shrink-0 items-center justify-center rounded-md hover:bg-border focus-visible:outline-2 focus-visible:outline-ring"
                on:click=open
            >
                <Lucide icon=Icon::Plus size=15 />
            </button>
        </nav>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_keeps_the_tab_on_screen_and_never_the_last() {
        let mut strip = Strip::from_kept("");
        assert!(!strip.close(0));
        strip.open();
        strip.open();
        assert_eq!((strip.tabs.len(), strip.on), (3, 2));
        assert!(!strip.close(0));
        assert_eq!(strip.on, 1);
        assert!(strip.close(1));
        assert_eq!((strip.tabs.len(), strip.on), (1, 0));
    }

    #[test]
    fn what_cannot_be_read_back_is_one_tab_at_home() {
        let one = Strip::from_kept("");
        assert_eq!(one.tabs, [Spot::home()]);
        assert_eq!(Strip::from_kept("{\"tabs\":[],\"on\":3}"), one);
    }
}
