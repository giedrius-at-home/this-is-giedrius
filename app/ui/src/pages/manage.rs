//! The Manage section: banks, month closing, import and status; and the
//! Money and General pages of the Settings app.

mod ai;
mod assistant;
mod banks;
mod brief;
pub(crate) mod calendar;
mod email;
mod import;
mod nudges;
mod push;
mod settings;
mod status;
mod ui;

use leptos::prelude::*;

use crate::layout::PanelDef;

pub use settings::{GENERAL as GENERAL_PAGE, PAGE as MONEY_PAGE};

/// Every Manage section's panels, in section order.
pub fn panels() -> impl Iterator<Item = &'static PanelDef> {
    banks::PANELS
        .iter()
        .chain(crate::pages::closure::PANELS)
        .chain(import::PANELS)
        .chain(status::PANELS)
        .chain(settings::PANELS)
}

#[component]
pub fn Banks() -> impl IntoView {
    banks::Banks()
}

#[component]
pub fn CloseMonth() -> impl IntoView {
    crate::pages::closure::MonthClosure()
}

#[component]
pub fn Import() -> impl IntoView {
    import::Import()
}

#[component]
pub fn Status() -> impl IntoView {
    status::Status()
}

/// Settings → Money.
#[component]
pub fn MoneySettings() -> impl IntoView {
    view! { <settings::Settings page=settings::PAGE /> }
}

/// Settings → General: what every app shares.
#[component]
pub fn GeneralSettings() -> impl IntoView {
    view! { <settings::Settings page=settings::GENERAL /> }
}
