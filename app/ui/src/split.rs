//! The split screen: a second page beside the one on screen, so
//! transactions can stay in view while the plan is edited.
//!
//! The second side is the app itself in a frame (`?pane=side`). That gives
//! it a window of its own: it lays itself out to its own width, as on a
//! phone when narrow, and keeps its own tabs, filters and open panels. It
//! says when something was changed (`browser::changed`) so that the other
//! side reads again.

use leptos::ev;
use leptos::prelude::*;

use crate::browser;
use crate::ds::{Button, Icon, Lucide, Size, Variant};
use crate::pairs::{self, Page, SavePair};
use crate::sidebar::{self, Nav};
use crate::{Apps, Which};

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

    /// The address with the load's number in it: the frame stays the same
    /// element, and only a new address loads it again.
    fn address_on(&self, turn: u32) -> String {
        match turn {
            0 => self.address(),
            n => self.address().replacen('?', &format!("?turn={n}&"), 1),
        }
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

/// Where the owner's own width of the second side is kept, in pixels.
const WIDTH: &str = "split.width";
/// A press becomes a drag once the pointer has moved this far.
const SLACK: i32 = 6;
/// Neither side gets narrower than this.
const NARROWEST: i32 = 320;
/// One step of the arrow keys on the divider.
const STEP: i32 = 40;

/// Something pressed that may be dragged to a side.
#[derive(Clone, Debug)]
struct Held {
    view: SideView,
    name: String,
    /// A tab is already on the first side, so it only goes to the second.
    tab: bool,
    from: (i32, i32),
}

/// Where letting go would put what is dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    First,
    Second,
}

/// The zone at `x`: the first side from `left` to `middle`, the second from
/// there to `right`; none beside them, or below `lg`, where there are no edges.
fn zone(edges: &[f64], x: i32) -> Option<Zone> {
    let [left, middle, right] = *edges else {
        return None;
    };
    let x = f64::from(x);
    (x >= left && x <= right).then_some(if x < middle {
        Zone::First
    } else {
        Zone::Second
    })
}

/// The second side, when there is one.
#[derive(Clone, Copy, Debug)]
pub struct Split {
    shown: RwSignal<Option<SideView>>,
    held: RwSignal<Option<Held>>,
    /// Set once what is held has moved: where the pointer is over.
    over: RwSignal<Option<Option<Zone>>>,
    /// What the second side says it is showing: the owner moves about in it.
    now: RwSignal<Option<Page>>,
    /// Bumped to load the second side again.
    turn: RwSignal<u32>,
}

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
        Self {
            shown,
            held: RwSignal::new(None),
            over: RwSignal::new(None),
            now: heard(),
            turn: RwSignal::new(0),
        }
    }

    pub fn open(self, app: Which, page: String) {
        let asked = Some(SideView { app, page });
        if self.shown.get_untracked() == asked {
            // The same as last asked for, but the side has moved on since.
            let moved = self.now.with_untracked(|n| {
                n.as_ref().is_some_and(|n| {
                    asked.as_ref().is_some_and(|a| {
                        n.app() != a.app || (!a.page.is_empty() && n.page != a.page)
                    })
                })
            });
            if moved {
                self.turn.update(|t| *t += 1);
            }
        }
        self.shown.set(asked);
    }

    /// What the second side shows now, once it has said so.
    pub fn now(self) -> Option<Page> {
        self.now.get()
    }

    /// The pointer went down on a page: moved far enough, it is dragged.
    /// Fingers scroll instead.
    pub fn hold(self, e: &ev::PointerEvent, app: Which, page: String, name: String, tab: bool) {
        if e.button() != 0 || e.pointer_type() == "touch" || app == Which::Home {
            return;
        }
        self.held.set(Some(Held {
            view: SideView { app, page },
            name,
            tab,
            from: (e.client_x(), e.client_y()),
        }));
    }

    fn let_go(self) {
        self.held.set(None);
        self.over.set(None);
        browser::set_carrying("");
    }
}

/// Listens for the second side saying what it shows (`pairs::report`).
fn heard() -> RwSignal<Option<Page>> {
    let now = RwSignal::new(None);
    // Forget what an earlier frame said, so that saying it again is news.
    browser::session_set(pairs::FROM_SIDE, "");
    let handle = window_event_listener_untyped("storage", move |_| {
        let said = Page::from_kept(&browser::session_get(pairs::FROM_SIDE));
        if now.try_get_untracked().is_some_and(|was| was != said) {
            now.try_set(said);
        }
    });
    on_cleanup(move || handle.remove());
    now
}

/// Whether this window is the second side of a split.
pub fn embedded() -> bool {
    browser::side_page().is_some()
}

/// In the second side: go to the page it was opened for.
pub fn go_to_asked_page(nav: Nav, app: Which) {
    let page = browser::side_page().unwrap_or_default();
    sidebar::ask(nav, app, &page);
}

/// Read again (by bumping `revision`) when the other side changed something.
pub fn read_again_on_change(revision: RwSignal<u32>) {
    let handle = window_event_listener_untyped("side-changed", move |_| {
        revision.try_update(|n| *n += 1);
    });
    on_cleanup(move || handle.remove());
}

/// Follows a page being dragged and shows where it would land, as an editor
/// does: drop it on the right to split, on the left to open it there.
#[component]
pub fn DropZones() -> impl IntoView {
    let split = expect_context::<Split>();
    let Apps(which, nav) = expect_context::<Apps>();
    let moved = window_event_listener(ev::pointermove, move |e| {
        let Some(held) = split.held.get_untracked() else {
            return;
        };
        // Let go where no event reached us.
        if e.buttons() & 1 == 0 {
            split.let_go();
            return;
        }
        let far = (e.client_x() - held.from.0).abs() + (e.client_y() - held.from.1).abs() > SLACK;
        if split.over.get_untracked().is_none() {
            if !far {
                return;
            }
            browser::set_carrying("page");
        }
        let at = zone(&browser::split_edges(), e.client_x())
            .filter(|z| !(held.tab && *z == Zone::First));
        if split.over.get_untracked() != Some(at) {
            split.over.set(Some(at));
        }
    });
    let dropped = window_event_listener(ev::pointerup, move |_| {
        let Some(held) = split.held.get_untracked() else {
            return;
        };
        match split.over.get_untracked().flatten() {
            Some(Zone::Second) => split.open(held.view.app, held.view.page),
            Some(Zone::First) => {
                sidebar::ask(nav, held.view.app, &held.view.page);
                which.set(held.view.app);
            }
            None => {}
        }
        split.let_go();
    });
    let cancelled = window_event_listener(ev::pointercancel, move |_| split.let_go());
    let escaped = window_event_listener(ev::keydown, move |e| {
        if e.key() == "Escape" && split.over.get_untracked().is_some() {
            e.prevent_default();
            split.let_go();
        }
    });
    on_cleanup(move || {
        moved.remove();
        dropped.remove();
        cancelled.remove();
        escaped.remove();
    });
    move || {
        let zone = split.over.get()??;
        let name = split.held.with(|h| h.as_ref().map(|h| h.name.clone()))?;
        let edges = browser::split_edges();
        let [left, middle, right] = edges[..] else {
            return None;
        };
        let (from, to, says) = match zone {
            Zone::First => (left, middle, format!("Open {name} here")),
            Zone::Second => (middle, right, format!("Open {name} on the right")),
        };
        Some(view! {
            <div
                aria-hidden="true"
                class="pointer-events-none fixed inset-y-0 z-50 flex items-center justify-center border-2 border-accent bg-accent-soft opacity-75"
                style:left=format!("{from}px")
                style:width=format!("{}px", to - from)
            >
                <span class="rounded-md bg-card-strong px-3 py-1.5 text-sm font-semibold shadow-pop">{says}</span>
            </div>
        })
    }
}

/// The line between the sides, dragged to give either more room.
#[component]
fn Divider(width: RwSignal<i32>) -> impl IntoView {
    let dragging = StoredValue::new(false);
    let set = move |wanted: i32| {
        let widest = browser::split_room()
            .saturating_sub(NARROWEST)
            .max(NARROWEST);
        width.set(wanted.clamp(NARROWEST, widest));
    };
    let stop = move || {
        if dragging.get_value() {
            dragging.set_value(false);
            browser::set_carrying("");
            browser::remember(WIDTH, &width.get_untracked().to_string());
        }
    };
    let moved = window_event_listener(ev::pointermove, move |e| {
        if dragging.get_value() {
            if e.buttons() & 1 == 0 {
                stop();
            } else {
                set(browser::window_width() - e.client_x());
            }
        }
    });
    let up = window_event_listener(ev::pointerup, move |_| stop());
    on_cleanup(move || {
        moved.remove();
        up.remove();
        browser::set_carrying("");
    });
    let now = move || {
        let kept = width.get();
        if kept > 0 {
            kept
        } else {
            browser::split_width()
        }
    };
    view! {
        <div
            role="separator"
            aria-label="Resize the sides"
            aria-orientation="vertical"
            aria-valuenow=now
            tabindex="0"
            title="Drag to resize; double-click for the usual width"
            class="split-divider"
            on:pointerdown=move |e: ev::PointerEvent| {
                e.prevent_default();
                dragging.set_value(true);
                browser::set_carrying("divider");
            }
            on:dblclick=move |_| {
                width.set(0);
                browser::remember(WIDTH, "");
            }
            on:keydown=move |e| {
                let step = match e.key().as_str() {
                    "ArrowLeft" => STEP,
                    "ArrowRight" => -STEP,
                    _ => return,
                };
                e.prevent_default();
                set(browser::split_width() + step);
                browser::remember(WIDTH, &width.get_untracked().to_string());
            }
        ></div>
    }
}

/// The second side, on a wide window.
#[component]
pub fn SplitPane() -> impl IntoView {
    let split = expect_context::<Split>();
    let shown = Memo::new(move |_| (split.shown.get(), split.turn.get()));
    // A closed or newly loaded side has said nothing yet.
    Effect::new(move |_| {
        shown.track();
        browser::session_set(pairs::FROM_SIDE, "");
        split.now.set(None);
    });
    // 0 is the usual width, from the styles.
    let width = RwSignal::new(browser::remembered(WIDTH).parse::<i32>().unwrap_or(0));
    move || {
        let (view, turn) = shown.get();
        view.map(|view| {
            let name = sidebar::name_of(view.app);
            view! {
                <aside
                    aria-label="Second side"
                    class="split-pane relative my-2 mr-2 hidden min-h-0 shrink-0 flex-col lg:flex"
                    style:width=move || (width.get() > 0).then(|| format!("{}px", width.get()))
                >
                    <Divider width />
                    <div class="split-page flex min-h-0 flex-1 flex-col">
                    <div class="flex items-center justify-between gap-2 px-4 py-1.5 [.glass_&]:pt-10">
                        <span class="truncate text-sm font-semibold">{name}</span>
                        <span class="ml-auto shrink-0"><SavePair /></span>
                        <Button
                            variant=Variant::Ghost
                            size=Size::IconSm
                            label="Close the second side"
                            title="Close the second side"
                            on_click=Callback::new(move |_| split.shown.set(None))
                        >
                            <Lucide icon=Icon::X size=16 />
                        </Button>
                    </div>
                    <iframe title=format!("{name}, second side") src=view.address_on(turn) class="min-h-0 w-full flex-1 border-0"></iframe>
                    </div>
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
        assert_eq!(
            view.address_on(2),
            "?turn=2&pane=side&page=transactions#money"
        );
        assert_eq!(SideView::from_kept(&view.kept()), Some(view));
        assert_eq!(SideView::from_kept(""), None);
        assert_eq!(SideView::from_kept("|"), None);
    }

    #[test]
    fn a_drop_lands_on_the_side_under_the_pointer() {
        let edges = [200.0, 800.0, 1400.0];
        assert_eq!(zone(&edges, 100), None);
        assert_eq!(zone(&edges, 500), Some(Zone::First));
        assert_eq!(zone(&edges, 900), Some(Zone::Second));
        assert_eq!(zone(&[], 900), None);
    }
}
