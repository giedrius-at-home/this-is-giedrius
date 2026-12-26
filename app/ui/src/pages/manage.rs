//! What Settings is made of (`crate::settings`): the banks, the month
//! closing, the import and the status, and the panels of every other section.

mod ai;
mod assistant;
mod banks;
mod brief;
pub(crate) mod calendar;
mod email;
mod import;
mod keys;
mod moves;
mod nudges;
mod push;
mod settings;
mod status;
mod ui;

use crate::layout::PanelDef;

pub use banks::Banks;
pub use import::Import;
pub use settings::{AI, APP, CONNECTIONS, KEYS, MONEY, NOTIFICATIONS, PANELS, WorkspacePage};
pub use status::Status;

/// The panels of the pages of Banks.
pub fn banks_panels() -> impl Iterator<Item = &'static PanelDef> {
    banks::PANELS
        .iter()
        .chain(crate::pages::closure::PANELS)
        .chain(import::PANELS)
        .chain(status::PANELS)
}
