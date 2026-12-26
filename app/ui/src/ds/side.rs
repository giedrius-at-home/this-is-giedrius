//! The side panel: where things are edited, beside the page instead of over
//! it. The page behind it stays in use, so other figures can be looked up
//! halfway through a form. [`super::Popup`] stays for what only shows
//! something.
//!
//! The panel is drawn on the document's body, out of any glass card (which
//! would hold a fixed box inside itself) and out of the page: with
//! [`Pages`], a page whose panel is open lives on while another tab is
//! looked at, and so does what is typed in the panel.
//!
//! How it lies on the page is in `styles/side.css`: beside it on a wide
//! window, over a part of it on a narrower one, over all of it on a phone.

use std::time::Duration;

use leptos::ev::KeyboardEvent;
use leptos::html;
use leptos::leptos_dom::helpers::TimeoutHandle;
use leptos::portal::Portal;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::{Icon, Lucide, Size, Variant, button_class};

/// How long the panel takes to slide out (`side-panel-out` in `side.css`).
const SLIDE_OUT: Duration = Duration::from_millis(180);

/// Marks the panel's element, for the styles and for Escape.
const PANEL: &str = "[data-side-panel]";

/// The open side panels of a set of [`Pages`]: the page of each.
#[derive(Clone, Copy, Debug)]
struct OpenPanels {
    pages: RwSignal<Vec<String>>,
}

/// The page a panel is opened from, in the nearest [`Pages`], and the page
/// that set of pages is itself on, if any.
#[derive(Clone, Copy, Debug)]
struct OnPage {
    id: StoredValue<String>,
    panels: OpenPanels,
    outer: StoredValue<Option<OnPage>>,
}

impl OnPage {
    fn opened(self) {
        let id = self.id.get_value();
        self.panels.pages.update(|p| p.push(id));
        if let Some(outer) = self.outer.get_value() {
            outer.opened();
        }
    }

    /// The signals may be gone already: the whole app was left.
    fn closed(self) {
        if let Some(id) = self.id.try_get_value() {
            self.panels.pages.try_update(|p| {
                if let Some(at) = p.iter().position(|page| *page == id) {
                    p.remove(at);
                }
            });
        }
        if let Some(Some(outer)) = self.outer.try_get_value() {
            outer.closed();
        }
    }
}

/// The pages to keep drawn: the one shown, and those already drawn that have
/// a side panel open.
fn drawn_pages(drawn: &[String], shown: &str, with_panel: &[String]) -> Vec<String> {
    let mut pages: Vec<String> = drawn
        .iter()
        .filter(|id| *id == shown || with_panel.contains(id))
        .cloned()
        .collect();
    if !pages.iter().any(|id| id == shown) {
        pages.push(shown.to_owned());
    }
    pages
}

/// Whether the page this is drawn on is the one shown: a page kept for its
/// open panel is not.
#[derive(Clone, Copy)]
struct OnScreen(Memo<bool>);

/// Ask where a page is set up; call what comes back later, from a listener on
/// the window, which a page that is not shown must leave alone.
pub fn on_screen() -> impl Fn() -> bool + Copy {
    let here = use_context::<OnScreen>();
    move || here.is_none_or(|h| h.0.try_get_untracked().unwrap_or(false))
}

/// The page `shown`, drawn by `page` from its id. A page left with a side
/// panel open is hidden, not dropped, until the panel closes.
#[component]
pub fn Pages(
    #[prop(into)] shown: Signal<String>,
    page: Callback<String, AnyView>,
    /// The classes of the box each page is drawn in.
    #[prop(default = "page-stack min-w-0")]
    class: &'static str,
) -> impl IntoView {
    let above = use_context::<OnScreen>();
    let panels = OpenPanels {
        pages: RwSignal::new(Vec::new()),
    };
    let outer = StoredValue::new(use_context::<OnPage>());
    let drawn = Memo::new(move |before: Option<&Vec<String>>| {
        let before = before.map_or(&[][..], Vec::as_slice);
        shown.with(|shown| panels.pages.with(|open| drawn_pages(before, shown, open)))
    });
    view! {
        <For
            each=move || drawn.get()
            key=Clone::clone
            children=move |id| {
                provide_context(OnPage { id: StoredValue::new(id.clone()), panels, outer });
                let here = {
                    let id = id.clone();
                    Memo::new(move |_| shown.with(|s| *s == id))
                };
                let visible = Memo::new(move |_| here.get() && above.is_none_or(|a| a.0.get()));
                provide_context(OnScreen(visible));
                view! {
                    <div class=class style:display=move || (!here.get()).then_some("none")>
                        {page.run(id)}
                    </div>
                }
            }
        />
    }
}

/// Whether Escape, pressed with focus on `tag`, is for a field: it leaves
/// the field, and what is typed there stays.
fn is_field(tag: &str) -> bool {
    matches!(tag, "INPUT" | "TEXTAREA" | "SELECT")
}

fn focused() -> Option<web_sys::HtmlElement> {
    document().active_element()?.dyn_into().ok()
}

/// Something edited beside the page. Like [`super::Popup`], the caller
/// renders it only while it is open; what is in it may change while it stays
/// open. `on_close` runs on the close button and on Escape, once the panel
/// has slid out.
///
/// Escape in one of the panel's fields first leaves the field, and in a
/// field of the page it is not the panel's. Of several panels only the last
/// one opened takes it, and none does under a popup.
#[component]
pub fn SidePanel(
    #[prop(into)] title: Signal<String>,
    #[prop(optional, into)] description: MaybeProp<String>,
    on_close: Callback<()>,
    children: Children,
) -> impl IntoView {
    if let Some(page) = use_context::<OnPage>() {
        page.opened();
        on_cleanup(move || page.closed());
    }
    let panel = NodeRef::<html::Div>::new();
    let enlarged = RwSignal::new(false);
    let leaving = StoredValue::new(None::<TimeoutHandle>);
    let is_leaving = RwSignal::new(false);
    let stay = move || {
        if let Some(Some(timer)) = leaving.try_update_value(Option::take) {
            timer.clear();
        }
    };
    let close = move || {
        if is_leaving.get_untracked() {
            return;
        }
        is_leaving.set(true);
        let timer = set_timeout_with_handle(move || on_close.run(()), SLIDE_OUT);
        leaving.set_value(timer.ok());
    };
    // Something else was opened in it while it slid out: it stays.
    Effect::new(move |before: Option<String>| {
        let title = title.get();
        if before.is_some_and(|b| b != title) {
            stay();
            is_leaving.set(false);
        }
        title
    });
    // Focus goes to the panel, and back to what opened it. Not to a field:
    // on a phone that would bring the keyboard up.
    let opener = StoredValue::new_local(focused());
    Effect::new(move |_| {
        if let Some(el) = panel.get() {
            let inside = focused().is_some_and(|f| el.contains(Some(&f)));
            if !inside {
                let _ = el.focus();
            }
        }
    });
    let handle = window_event_listener(leptos::ev::keydown, move |e: KeyboardEvent| {
        if e.key() != "Escape" || e.default_prevented() {
            return;
        }
        let doc = document();
        let popup = doc.query_selector("[role=dialog][aria-modal=true]");
        let last = doc
            .query_selector_all(PANEL)
            .ok()
            .and_then(|all| all.item(all.length().checked_sub(1)?));
        let Some(el) = panel.get_untracked() else {
            return;
        };
        let mine = last.is_some_and(|last| last.is_same_node(Some(&el)));
        if popup.ok().flatten().is_some() || !mine {
            return;
        }
        if let Some(field) = focused().filter(|f| is_field(&f.tag_name())) {
            if el.contains(Some(&field)) {
                e.prevent_default();
                let _ = el.focus();
            }
            return;
        }
        e.prevent_default();
        close();
    });
    on_cleanup(move || {
        handle.remove();
        stay();
        // Once the panel is gone the focus goes back, unless something else
        // has taken it.
        let opener = opener.try_get_value().flatten();
        set_timeout(
            move || {
                let free = focused().is_none_or(|f| f.tag_name() == "BODY");
                if let Some(opener) = opener.filter(|o| free && o.is_connected()) {
                    let _ = opener.focus();
                }
            },
            Duration::ZERO,
        );
    });
    let children = StoredValue::new_local(Some(children));
    view! {
        <Portal>
            <div
                node_ref=panel
                role="dialog"
                aria-label=move || title.get()
                tabindex="-1"
                data-side-panel=""
                data-enlarged=move || enlarged.get().then_some("")
                data-leaving=move || is_leaving.get().then_some("")
                class="side-panel font-sans text-fg"
            >
                <div class="side-panel-head" data-tauri-drag-region="">
                    <div class="grid min-w-0 flex-1 gap-1">
                        <h2 class="text-lg font-semibold break-words">{move || title.get()}</h2>
                        {move || description.get().map(|d| view! { <p class="text-sm text-fg-muted">{d}</p> })}
                    </div>
                    <div class="flex shrink-0 gap-1">
                        <button
                            type="button"
                            aria-label=move || if enlarged.get() { "Back to the side" } else { "Enlarge" }
                            title=move || if enlarged.get() { "Back to the side" } else { "Enlarge" }
                            class=format!("side-panel-enlarge {}", button_class(Variant::Ghost, Size::IconSm))
                            on:click=move |_| enlarged.update(|e| *e = !*e)
                        >
                            {move || view! { <Lucide icon=if enlarged.get() { Icon::Minimize2 } else { Icon::Maximize2 } size=16 /> }}
                        </button>
                        <button
                            type="button"
                            aria-label="Close"
                            title="Close"
                            class=button_class(Variant::Ghost, Size::IconSm)
                            on:click=move |_| close()
                        >
                            <Lucide icon=Icon::X size=16 />
                        </button>
                    </div>
                </div>
                <div class="side-panel-body">
                    {children.try_update_value(Option::take).flatten().map(|children| children())}
                </div>
            </div>
        </Portal>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn a_page_is_dropped_when_it_is_left() {
        assert_eq!(drawn_pages(&[], "wishes", &[]), ids(&["wishes"]));
        assert_eq!(drawn_pages(&ids(&["wishes"]), "plan", &[]), ids(&["plan"]));
    }

    #[test]
    fn a_page_with_an_open_panel_is_kept() {
        let open = ids(&["wishes"]);
        let drawn = drawn_pages(&ids(&["wishes"]), "plan", &open);
        assert_eq!(drawn, ids(&["wishes", "plan"]));
        // Back on it, the other one goes and it is not drawn anew.
        assert_eq!(drawn_pages(&drawn, "wishes", &open), ids(&["wishes"]));
        // Closed from another tab, it goes.
        assert_eq!(drawn_pages(&drawn, "plan", &[]), ids(&["plan"]));
    }

    #[test]
    fn escape_leaves_a_field_first() {
        assert!(is_field("TEXTAREA") && is_field("SELECT"));
        assert!(!is_field("BUTTON"));
    }
}
