//! Move: what the owner eats, lifts and measures. The second app of "This
//! is Giedrius", built from Money's design system: the same header, tab bar
//! and flat sections, in the site's "personal" accent.

mod body;
mod dash;
mod food;
mod gym;
mod next;
mod nutrition;
mod plan;
mod today;
mod viz;
mod watch;

use leptos::prelude::*;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::api;
pub(crate) use crate::browser as js;
pub use crate::dates::{day_label, shift_day};
use crate::ds::Pages;
use crate::shell::{AppFrame, AppTabs};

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

    fn label(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Gym => "Gym",
            Self::Food => "Food & drink",
            Self::Body => "Body",
            Self::Plan => "Plan & watch",
        }
    }
}

/// What every Move screen can reach.
#[derive(Clone, Copy, Debug)]
pub struct MoveState {
    pub tab: RwSignal<Tab>,
    /// Bumped after every write so screens reload their data.
    pub revision: RwSignal<u32>,
    /// Today on this device.
    pub today: StoredValue<String>,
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

/// The Move app: header, tabs and the chosen screen.
#[component]
pub fn Move(on_home: Callback<()>) -> impl IntoView {
    let app = MoveState {
        tab: RwSignal::new(Tab::Today),
        revision: RwSignal::new(0),
        today: StoredValue::new(js::local_today()),
    };
    provide_context(app);
    // A reload keeps the section on screen (until the app is closed).
    js::keep_choice("move.tab", app.tab, &Tab::ALL);
    let names = Tab::ALL.iter().map(|t| t.label().to_owned()).collect();
    let chosen = Signal::derive(move || {
        Tab::ALL
            .iter()
            .position(|t| *t == app.tab.get())
            .unwrap_or(0)
    });
    view! {
        <AppFrame name="Move" title="Your body" note=move || day_label(&app.today.get_value()) on_home>
            <AppTabs
                label="Move sections"
                names
                chosen
                on_choose=Callback::new(move |i: usize| app.tab.set(Tab::ALL[i]))
            />
            <div role="tabpanel" class="mt-0 min-w-0">
                <Pages
                    shown=Signal::derive(move || app.tab.get().label().to_owned())
                    page=Callback::new(|label: String| match Tab::ALL.into_iter().find(|t| t.label() == label) {
                        Some(Tab::Today) => today::Today().into_any(),
                        Some(Tab::Gym) => gym::Gym().into_any(),
                        Some(Tab::Food) => food::FoodPage().into_any(),
                        Some(Tab::Body) => body::BodyPage().into_any(),
                        Some(Tab::Plan) => plan::Plan().into_any(),
                        None => ().into_any(),
                    })
                />
            </div>
        </AppFrame>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_take_a_comma() {
        assert_eq!(number(" 82,5 "), Ok(Some(82.5)));
        assert_eq!(number(""), Ok(None));
        assert!(number("lots").is_err());
    }
}
