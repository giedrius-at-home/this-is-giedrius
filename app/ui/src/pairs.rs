//! Saved pairs: two pages that are looked at together, kept under a name in
//! the sidebar so both open at once. A pair is saved from the header of the
//! second side and lives on this device.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use crate::browser;
use crate::ds::{Button, Icon, Lucide, Size, Variant, cn};
use crate::sidebar::{self, Nav};
use crate::split::Split;
use crate::{Apps, Which};

/// Where the pairs are kept.
const KEPT: &str = "page-pairs";
/// Where the second side says what it is showing, for the first to read.
const NOW: &str = "split.now";
/// The same value as the first side reads it: what the second side keeps is
/// marked as its own (`browser::session_set`).
pub const FROM_SIDE: &str = "side:split.now";

/// One side of a pair.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    /// The app's address fragment.
    pub app: String,
    /// The page's id, as the sidebar lists it; empty for none.
    pub page: String,
    pub name: String,
}

impl Page {
    /// What a window shows; nothing on the home screen.
    fn shown(app: Which, page: Option<(String, String)>) -> Option<Self> {
        (app != Which::Home).then(|| {
            let (page, name) =
                page.unwrap_or_else(|| (String::new(), sidebar::name_of(app).to_owned()));
            Self {
                app: app.hash().to_owned(),
                page,
                name,
            }
        })
    }

    pub fn app(&self) -> Which {
        Which::from_address(&self.app, "")
    }

    pub fn from_kept(kept: &str) -> Option<Self> {
        serde_json::from_str(kept).ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Pair {
    first: Page,
    second: Page,
}

impl Pair {
    fn name(&self) -> String {
        format!("{} + {}", self.first.name, self.second.name)
    }

    fn whole_name(&self) -> String {
        let side = |p: &Page| format!("{}: {}", sidebar::name_of(p.app()), p.name);
        format!("{} + {}", side(&self.first), side(&self.second))
    }
}

/// Save `pair`, or forget it when it is already there.
fn toggle(pairs: &mut Vec<Pair>, pair: Pair) {
    match pairs.iter().position(|p| *p == pair) {
        Some(at) => {
            pairs.remove(at);
        }
        None => pairs.push(pair),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pairs(RwSignal<Vec<Pair>>);

impl Pairs {
    pub fn new() -> Self {
        let kept = serde_json::from_str(&browser::remembered(KEPT)).unwrap_or_default();
        let pairs = RwSignal::new(kept);
        Effect::new(move |_| {
            if let Ok(kept) = pairs.with(serde_json::to_string) {
                browser::remember(KEPT, &kept);
            }
        });
        Self(pairs)
    }
}

/// In the second side: keep telling the first what is on screen.
pub fn report(nav: Nav, which: RwSignal<Which>) {
    Effect::new(move |_| {
        let (app, page) = (which.get(), nav.page_on());
        // On the way to the page asked for: not there yet.
        if nav.on_the_way() {
            return;
        }
        let now = Page::shown(app, page).and_then(|p| serde_json::to_string(&p).ok());
        browser::session_set(NOW, &now.unwrap_or_default());
    });
}

/// In the second side's header: keep the two pages on screen as a pair.
#[component]
pub fn SavePair() -> impl IntoView {
    let Apps(which, nav) = expect_context::<Apps>();
    let split = expect_context::<Split>();
    let pairs = expect_context::<Pairs>().0;
    let on_screen = Memo::new(move |_| {
        Some(Pair {
            first: Page::shown(which.get(), nav.page_on())?,
            second: split.now()?,
        })
    });
    let saved = move || {
        on_screen
            .get()
            .is_some_and(|pair| pairs.with(|p| p.contains(&pair)))
    };
    view! {
        <Button
            variant=Variant::Ghost
            size=Size::Sm
            title="Keep these two pages in the sidebar, to open both at once"
            attr:aria-pressed=move || saved().to_string()
            disabled=Signal::derive(move || on_screen.with(Option::is_none))
            on_click=Callback::new(move |_| {
                if let Some(pair) = on_screen.get_untracked() {
                    pairs.update(|p| toggle(p, pair));
                }
            })
        >
            {move || if saved() { "Saved" } else { "Save pair" }}
        </Button>
    }
}

/// The sidebar's list of pairs; nothing until one is saved.
#[component]
pub fn SavedPairs() -> impl IntoView {
    let Apps(which, nav) = expect_context::<Apps>();
    let split = expect_context::<Split>();
    let pairs = expect_context::<Pairs>().0;
    let open = move |pair: &Pair| {
        sidebar::ask(nav, pair.first.app(), &pair.first.page);
        which.set(pair.first.app());
        split.open(pair.second.app(), pair.second.page.clone());
    };
    move || {
        let all = pairs.get();
        (!all.is_empty()).then(|| {
            view! {
                <div role="group" aria-label="Saved pairs" class="hidden gap-0.5 lg:grid">
                    <span class="px-3 pb-1 text-xs font-semibold text-fg-muted">"Saved pairs"</span>
                    {all
                        .into_iter()
                        .map(|pair| {
                            let (name, title) = (pair.name(), pair.whole_name());
                            let forget = pair.clone();
                            view! {
                                <div class="group flex min-w-0 items-center rounded-md hover:bg-border dark:hover:bg-fg/10">
                                    <button
                                        type="button"
                                        title=title
                                        class="min-h-9 min-w-0 flex-1 truncate rounded-md px-3 text-left text-sm font-medium focus-visible:outline-2 focus-visible:outline-ring"
                                        on:click=move |_| open(&pair)
                                    >
                                        {name.clone()}
                                    </button>
                                    <button
                                        type="button"
                                        aria-label=format!("Remove the pair {name}")
                                        title="Remove pair"
                                        class=cn([
                                            "mr-1 flex size-6 shrink-0 items-center justify-center rounded-md opacity-0 hover:bg-border",
                                            "group-hover:opacity-100 focus-visible:opacity-100 focus-visible:outline-2 focus-visible:outline-ring",
                                        ])
                                        on:click=move |_| pairs.update(|p| toggle(p, forget.clone()))
                                    >
                                        <Lucide icon=Icon::X size=13 />
                                    </button>
                                </div>
                            }
                        })
                        .collect_view()}
                </div>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_a_saved_pair_forgets_it() {
        let page = |name: &str| Page {
            app: "#money".into(),
            page: name.into(),
            name: name.into(),
        };
        let pair = Pair {
            first: page("Transactions"),
            second: page("Plan"),
        };
        assert_eq!(pair.name(), "Transactions + Plan");
        let mut pairs = Vec::new();
        toggle(&mut pairs, pair.clone());
        assert_eq!(pairs, [pair.clone()]);
        toggle(&mut pairs, pair);
        assert!(pairs.is_empty());
    }
}
