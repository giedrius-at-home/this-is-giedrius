//! The split screen: a second page beside the one on screen, so
//! transactions can stay in view while the plan is edited.
//!
//! The second side is the app itself in a frame (`?pane=side`). That gives
//! it a window of its own: it lays itself out to its own width, as on a
//! phone when narrow, and keeps its own tabs, filters and open panels. It
//! says when something was changed (`browser::changed`) so that the other
//! side reads again.

use leptos::prelude::*;

use crate::Which;
use crate::browser;
use crate::ds::{Icon, Lucide, Size, Variant, button_class};
use crate::sidebar::{self, Nav};

/// Where the open split is kept across a reload.
const KEPT: &str = "split";

/// What the second side was asked to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideView {
    app: Which,
    /// A page's id, as the sidebar lists it; empty for where the app opens.
    page: String,
}

impl SideView {
    /// The frame's address, relative to this page's own.
    fn address(&self) -> String {
        format!("?pane=side&page={}{}", self.page, self.app.hash())
    }

    fn kept(&self) -> String {
        format!("{}|{}", self.app.hash(), self.page)
    }

    fn from_kept(kept: &str) -> Option<Self> {
        let (app, page) = kept.split_once('|')?;
        let app = Which::from_address(app, "");
        (app != Which::Home).then(|| Self {
            app,
            page: page.to_owned(),
        })
    }
}

/// The second side, when there is one.
#[derive(Clone, Copy, Debug)]
pub struct Split(RwSignal<Option<SideView>>);

impl Split {
    /// Open as it was left.
    pub fn new() -> Self {
        let shown = RwSignal::new(SideView::from_kept(&browser::session_get(KEPT)));
        Effect::new(move |_| {
            let (kept, state) = shown.with(|s| match s {
                Some(s) => (s.kept(), "open"),
                None => (String::new(), ""),
            });
            browser::session_set(KEPT, &kept);
            browser::set_split(state);
        });
        Self(shown)
    }

    pub fn open(self, app: Which, page: String) {
        self.0.set(Some(SideView { app, page }));
    }
}

/// Whether this window is the second side of a split.
pub fn embedded() -> bool {
    browser::side_page().is_some()
}

/// In the second side: go to the page it was opened for, once the app on
/// screen has listed its pages.
pub fn go_to_asked_page(nav: Nav) {
    let asked = StoredValue::new(browser::side_page().filter(|p| !p.is_empty()));
    Effect::new(move |_| {
        if nav.listed()
            && let Some(page) = asked.try_update_value(Option::take).flatten()
        {
            sidebar::go(nav, page);
        }
    });
}

/// Read again (by bumping `revision`) when the other side changed something.
pub fn read_again_on_change(revision: RwSignal<u32>) {
    let handle = window_event_listener_untyped("side-changed", move |_| {
        revision.try_update(|n| *n += 1);
    });
    on_cleanup(move || handle.remove());
}

/// The second side, on a wide window.
#[component]
pub fn SplitPane() -> impl IntoView {
    let split = expect_context::<Split>();
    let shown = Memo::new(move |_| split.0.get());
    move || {
        shown.get().map(|view| {
            let name = sidebar::name_of(view.app);
            view! {
                <aside aria-label="Second side" class="split-pane hidden min-h-0 shrink-0 flex-col border-l border-border lg:flex">
                    <div class="flex items-center justify-between gap-2 border-b border-border bg-card-muted px-3 py-1.5 [.glass_&]:pt-10">
                        <span class="truncate text-sm font-semibold">{name}</span>
                        <button
                            type="button"
                            aria-label="Close the second side"
                            title="Close the second side"
                            class=button_class(Variant::Ghost, Size::IconSm)
                            on:click=move |_| split.0.set(None)
                        >
                            <Lucide icon=Icon::X size=16 />
                        </button>
                    </div>
                    <iframe title=format!("{name}, second side") src=view.address() class="min-h-0 w-full flex-1 border-0"></iframe>
                </aside>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_split_is_kept_and_read_back() {
        let view = SideView {
            app: Which::Money,
            page: "transactions".into(),
        };
        assert_eq!(view.address(), "?pane=side&page=transactions#money");
        assert_eq!(SideView::from_kept(&view.kept()), Some(view));
        assert_eq!(SideView::from_kept(""), None);
        assert_eq!(SideView::from_kept("|"), None);
    }
}
