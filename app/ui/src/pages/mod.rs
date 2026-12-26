//! One module per primary section, plus what they share.

pub mod adjustments;
pub mod brief_popup;
pub mod category_trends;
pub mod closure;
pub mod design;
pub mod events;
pub mod goals;
pub mod manage;
pub mod organise;
pub mod overview;
pub mod payment_pick;
pub mod plan;
pub mod spending;
pub mod transactions;
pub mod wishes;

use leptos::prelude::*;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use this_is_giedrius_types::report::Dashboard;

use crate::ds::patterns::{CARD_GRID, MUTED, SKELETON_CARD, STACK, TITLE, TITLE_BLOCK};
use crate::ds::{Card, CardTone, Icon, Skeleton};
use crate::layout::{App, PanelDef};
use crate::state;

/// Money, as the owner may arrange it.
pub static MONEY: App = App {
    tabs: &[
        ("overview", "Overview"),
        ("transactions", "Transactions"),
        ("spending", "Spending"),
        ("plan", "Plan"),
        ("wishes", "Wishes"),
        ("events", "Events"),
    ],
    icon: |tab| match tab {
        "overview" => Icon::LayoutDashboard,
        "transactions" => Icon::ArrowLeftRight,
        "spending" => Icon::ChartPie,
        "plan" => Icon::ListChecks,
        "wishes" => Icon::Heart,
        "events" => Icon::CalendarDays,
        _ => Icon::Layers,
    },
    // Settings' pages, whose folds are saved here since they were Money's
    // Manage tab.
    aside: &["manage"],
    keep: "overview",
    panels,
    read: "ui_layout",
    save: "save_ui_layout",
    plots: true,
};

/// Every page's panels, in registry order.
fn panels() -> Vec<&'static PanelDef> {
    overview::PANELS
        .iter()
        .chain(transactions::PANELS)
        .chain(spending::PANELS)
        .chain(organise::PANELS)
        .chain(plan::PANELS)
        .chain(wishes::PANELS)
        .chain(events::PANELS)
        .chain(crate::settings::panels())
        .collect()
}

/// Render `f` with the current dashboard; a skeleton while it first loads
/// and the error when it fails.
pub fn with_report<V: IntoView + 'static>(
    f: impl Fn(&Dashboard) -> V + Send + Sync + 'static,
) -> impl IntoView {
    let app = state();
    move || {
        app.report.data.with(|data| match data {
            None => view! {
                <div class=STACK>
                    <Skeleton class="h-11 w-full max-w-md rounded-pill" />
                    <div class=CARD_GRID>
                        <Skeleton class=SKELETON_CARD />
                        <Skeleton class=SKELETON_CARD />
                    </div>
                </div>
            }
            .into_any(),
            Some(Err(e)) => view! { <Problem error=e.clone() /> }.into_any(),
            Some(Ok(report)) => f(report).into_any(),
        })
    }
}

/// Whether the loaded report passes `f`; nothing that asks draws before it loads.
pub fn report_is(f: impl FnOnce(&Dashboard) -> bool) -> bool {
    crate::state()
        .report
        .data
        .with(|d| matches!(d, Some(Ok(r)) if f(r)))
}

/// What `f` says of the loaded report, for a folded panel's summary.
pub fn of_report(f: impl FnOnce(&Dashboard) -> Option<String>) -> Option<String> {
    crate::state()
        .report
        .data
        .with(|d| d.as_ref()?.as_ref().ok().and_then(f))
}

/// Explains a failed load in plain words.
#[component]
pub fn Problem(#[prop(into)] error: String) -> impl IntoView {
    let (title, detail) = if error == "no-data" {
        (
            "No finance data yet",
            "Copy your data once with finance-migrate, then reopen this window.".to_owned(),
        )
    } else {
        ("Could not load this view", error)
    };
    view! {
        <Card tone=CardTone::Muted class=TITLE_BLOCK>
            <h2 class=TITLE>{title}</h2>
            <p role="alert" class=MUTED>{detail}</p>
        </Card>
    }
}

/// A decimal as `f64` for chart geometry only (never for money arithmetic).
pub fn f(value: Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

/// `n record` / `n records`.
pub fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Initial;

    /// The page ids of every tab.
    const PAGES: [&str; 18] = [
        "overview",
        "transactions",
        "spending.habits",
        "spending.organise",
        "spending.history",
        "plan",
        "wishes",
        "events",
        "settings.banks",
        "settings.close",
        "settings.import",
        "settings.status",
        "settings.keys",
        "settings.ai",
        "settings.notifications",
        "settings.connections",
        "settings.money",
        "settings.app",
    ];

    #[test]
    fn registry_is_sound() {
        let defs = panels();
        let ids: std::collections::HashSet<_> = defs.iter().map(|d| d.id).collect();
        assert_eq!(ids.len(), defs.len()); // ids are unique
        assert_eq!(defs.len(), 66); // Money's own 33 and Settings' 33
        for d in &defs {
            assert!(
                d.id.starts_with(d.page) && PAGES.contains(&d.page),
                "{}",
                d.id
            );
        }
        for page in PAGES {
            assert!(
                defs.iter()
                    .any(|d| d.page == page && d.initial == Initial::Open),
                "{page} opens empty"
            );
        }
    }
}
