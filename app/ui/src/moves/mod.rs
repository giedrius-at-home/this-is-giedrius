//! Move: what the owner eats, lifts and measures. The second app of "This
//! is Giedrius", built from Money's design system: the same header, tab bar
//! and flat sections, in the site's "personal" accent.

mod body;
mod dash;
mod food;
mod gym;
mod next;
mod nutrition;
pub(crate) mod plan;
mod today;
mod viz;
mod watch;

use leptos::prelude::*;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::api;
use crate::api::Loaded;
pub(crate) use crate::browser as js;
pub use crate::dates::{day_label, shift_day};
use crate::ds::{Icon, Pages};
use crate::layout::tabs::{Tabs, own_or_built_in, page_key};
use crate::layout::{App, LayoutState, PageView, PanelDef};
use crate::shell::AppFrame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Today,
    Gym,
    Food,
    Body,
    Plan,
}

impl Tab {
    const ALL: [Self; 5] = [Self::Today, Self::Gym, Self::Food, Self::Body, Self::Plan];

    /// Its id in the saved layout; its page has the same one.
    pub fn id(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Gym => "gym",
            Self::Food => "food",
            Self::Body => "body",
            Self::Plan => "plan",
        }
    }
}

/// Where the tab on screen is kept across a reload.
const TAB_KEPT: &str = "move.tab";
/// Where the owner's own tab on screen is kept; empty for a built-in one.
const OWN_TAB_KEPT: &str = "move.own-tab";

/// Move opens at `tab` the next time it is drawn.
pub fn keep_tab(tab: Tab) {
    let at = Tab::ALL.iter().position(|t| *t == tab).unwrap_or(0);
    js::session_set(TAB_KEPT, &at.to_string());
    js::session_set(OWN_TAB_KEPT, "");
}

/// Move, as the owner may arrange it.
pub static MOVE: App = App {
    tabs: &[
        ("today", "Today"),
        ("gym", "Gym"),
        ("food", "Food & drink"),
        ("body", "Body"),
        ("plan", "Plan & watch"),
    ],
    icon: |tab| match tab {
        "today" => Icon::Sun,
        "gym" => Icon::Dumbbell,
        "food" => Icon::Utensils,
        "body" => Icon::Ruler,
        "plan" => Icon::ListChecks,
        _ => Icon::Layers,
    },
    aside: &[],
    keep: "today",
    panels,
    read: "move_layout",
    save: "move_save_layout",
    plots: false,
};

/// Every page's panels, in registry order.
fn panels() -> Vec<&'static PanelDef> {
    today::PANELS
        .iter()
        .chain(gym::PANELS)
        .chain(food::PANELS)
        .chain(body::PANELS)
        .chain(plan::PANELS)
        .collect()
}

/// What every Move screen can reach.
#[derive(Clone, Copy, Debug)]
pub struct MoveState {
    pub tab: RwSignal<Tab>,
    /// Some(id): a tab the owner added is shown instead of `tab`.
    pub own_tab: RwSignal<Option<String>>,
    /// Bumped after every write so screens reload their data.
    pub revision: RwSignal<u32>,
    /// Today on this device.
    pub today: StoredValue<String>,
}

impl MoveState {
    pub fn go(&self, tab: Tab) {
        self.own_tab.set(None);
        self.tab.set(tab);
    }
}

pub fn state() -> MoveState {
    expect_context::<MoveState>()
}

/// Run a write: on success `done` gets the answer and every screen
/// reloads; a refusal shows in `error`.
pub fn send<T: DeserializeOwned + 'static>(
    cmd: &'static str,
    args: impl Serialize + 'static,
    error: RwSignal<Option<String>>,
    done: impl FnOnce(T) + 'static,
) {
    api::send(cmd, args, state().revision, error, done);
}

/// "12,5" or "12.5" as a number; blank is `None`.
pub fn number(text: &str) -> Result<Option<f64>, String> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .map(Some)
        .ok_or_else(|| format!("\"{text}\" is not a number."))
}

/// A refused write, under the form that sent it.
#[component]
pub fn Refusal(error: RwSignal<Option<String>>) -> impl IntoView {
    move || {
        error
            .get()
            .map(|why| view! { <p role="alert" class=crate::ds::patterns::ERROR_LINE>{why}</p> })
    }
}

/// The panels of `tab`'s page.
fn page_panels(tab: Tab) -> impl IntoView {
    let id = tab.id();
    let name = MOVE.tabs.iter().find(|(t, _)| *t == id).map_or(id, |t| t.1);
    // Today is all in sight; the others are long, one section at a time.
    view! { <PageView tab=id tab_name=name page=id board=tab == Tab::Today /> }
}

/// The panels of `tab`'s page; while `data`, which they show, cannot be read,
/// the reason instead. They stay behind it, with what was typed in them.
fn panels_of<T: Send + Sync + 'static>(tab: Tab, data: Loaded<T>) -> impl IntoView {
    let why = Memo::new(move |_| data.data.with(|d| d.as_ref()?.as_ref().err().cloned()));
    view! {
        {move || why.get().map(|why| view! { <today::Unavailable why /> })}
        <div class=move || if why.with(Option::is_some) { "hidden" } else { "contents" }>
            {page_panels(tab)}
        </div>
    }
}

/// The Move app: header, tabs and the chosen screen.
#[component]
pub fn Move() -> impl IntoView {
    let app = MoveState {
        tab: RwSignal::new(Tab::Today),
        own_tab: RwSignal::new(None),
        revision: RwSignal::new(0),
        today: StoredValue::new(js::local_today()),
    };
    provide_context(app);
    crate::split::read_again_on_change(app.revision);
    provide_context(LayoutState::load(&MOVE));
    // A reload keeps the section on screen (until the app is closed).
    js::keep_choice(TAB_KEPT, app.tab, &Tab::ALL);
    view! {
        <AppFrame name="Move" title="Your body" note=move || day_label(&app.today.get_value())>
            <Tabs
                label="Move sections"
                keep=OWN_TAB_KEPT
                own=app.own_tab
                chosen=Signal::derive(move || app.tab.get().id().to_owned())
                on_choose=Callback::new(move |id: String| {
                    if let Some(tab) = Tab::ALL.into_iter().find(|t| t.id() == id) {
                        app.go(tab);
                    }
                })
                page_of=Callback::new(|id: String| id)
            />
            <div role="tabpanel" class="page-stack mt-0 min-w-0">
                <Pages
                    shown=Signal::derive(move || page_key(app.own_tab.get(), app.tab.get().id()))
                    page=Callback::new(|key: String| own_or_built_in(key, |id| match Tab::ALL.into_iter().find(|t| t.id() == id) {
                        Some(Tab::Today) => today::Today().into_any(),
                        Some(Tab::Gym) => gym::Gym().into_any(),
                        Some(Tab::Food) => food::FoodPage().into_any(),
                        Some(Tab::Body) => body::BodyPage().into_any(),
                        Some(Tab::Plan) => plan::Plan().into_any(),
                        None => ().into_any(),
                    }))
                />
            </div>
        </AppFrame>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Initial;

    #[test]
    fn the_tabs_are_the_ones_the_layout_knows() {
        assert!(
            MOVE.tabs
                .iter()
                .map(|(id, _)| *id)
                .eq(Tab::ALL.map(Tab::id))
        );
        assert!(MOVE.shipped().has_tab(MOVE.keep));
    }

    #[test]
    fn registry_is_sound() {
        let defs = panels();
        let ids: std::collections::HashSet<_> = defs.iter().map(|d| d.id).collect();
        assert_eq!(ids.len(), defs.len()); // ids are unique
        for d in &defs {
            // An id starts with its page's, which is its tab's.
            assert!(d.id.starts_with(&format!("{}.", d.page)), "{}", d.id);
            assert!(MOVE.shipped().has_tab(d.page), "{}", d.id);
        }
        for (page, _) in MOVE.tabs {
            assert!(
                defs.iter()
                    .any(|d| d.page == *page && d.initial == Initial::Open),
                "{page} opens empty"
            );
        }
    }

    #[test]
    fn numbers_take_a_comma() {
        assert_eq!(number(" 82,5 "), Ok(Some(82.5)));
        assert_eq!(number(""), Ok(None));
        assert!(number("lots").is_err());
    }
}
