//! What makes an app's pages the owner's to arrange: the panel and tab types an
//! app lists itself with ([`App`]), the pure logic that turns a saved layout into
//! the panels a page shows, and [`PageView`], which draws them.

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Serialize;
use this_is_giedrius_types::plot::{PlotSpec, ready_made};
use this_is_giedrius_types::ui::{COLUMNS, PageLayout, PanelItem, Place, SavedPlot, UiLayout};

use crate::api::{self, NoArgs};
use crate::browser;
use crate::ds::arrange::{Edited, Placed, focus_after, focus_on, in_panel};
use crate::ds::patterns::{ACTIONS, PLOT_UNREADABLE};
use crate::ds::{
    Block, Board, BoardArea, Button, Card, CardHeader, CardTitle, Confirm, EditBar, EmptyState,
    Gallery, Icon, PanelAction, PanelFrame, SWITCHER, SWITCHER_ROW, SectionMenu, SegmentedControl,
    Size, Variant, menu_beside,
};
use crate::plots::PlotView;
use crate::plots::builder::{FilterOptions, PlotBuilder, Saving};
use crate::plots::choice::{Closed, NEW_PLOT, copy_title, edit_label, focus_after_builder};
use edit::PageRef;

pub mod edit;
pub mod tabs;

/// An app whose tabs and panels the owner may arrange.
#[derive(Debug)]
pub struct App {
    /// The built-in tabs (id, name), in default order.
    pub tabs: &'static [(&'static str, &'static str)],
    /// The icon of a tab in the sidebar, the owner's own tabs included.
    pub icon: fn(&str) -> Icon,
    /// Tabs saved with its layout that its tab bar never shows: their pages
    /// are drawn elsewhere.
    pub aside: &'static [&'static str],
    /// The built-in tab that cannot be hidden, so one always shows.
    pub keep: &'static str,
    /// Every page's panels, in registry order.
    pub panels: fn() -> Vec<&'static PanelDef>,
    /// The commands that read and save its layout.
    pub read: &'static str,
    pub save: &'static str,
    /// The owner may add plots of their own (they are drawn from Money's data).
    pub plots: bool,
}

impl App {
    /// What the edits of a layout take.
    pub fn shipped(&self) -> Shipped<'static> {
        Shipped {
            defs: (self.panels)(),
            tabs: self.tabs,
            aside: self.aside,
            keep: self.keep,
        }
    }

    fn panel(&self, id: &str) -> Option<&'static PanelDef> {
        (self.panels)().into_iter().find(|d| d.id == id)
    }

    /// A panel's `shown` answer; an unknown panel is not drawn anyway.
    fn is_shown(&self, id: &str) -> bool {
        self.panel(id).and_then(|d| d.shown).is_none_or(|f| f())
    }

    /// A registry panel's title, or a saved plot's.
    fn panel_title(&self, l: &UiLayout, panel: &str) -> Option<String> {
        match edit::plot_id_of(panel) {
            Some(id) => l.plots.iter().find(|p| p.id == id).map(|p| p.title.clone()),
            None => self.panel(panel).map(|d| d.title.into()),
        }
    }
}

/// An app as it ships: its panels, in registry order, and its tabs (see [`App`]).
pub struct Shipped<'a> {
    pub defs: Vec<&'a PanelDef>,
    pub tabs: &'static [(&'static str, &'static str)],
    pub aside: &'static [&'static str],
    pub keep: &'static str,
}

impl<'a> Shipped<'a> {
    pub fn def(&self, panel: &str) -> Option<&'a PanelDef> {
        self.defs.iter().copied().find(|d| d.id == panel)
    }

    /// `id` is one of the built-in tabs.
    pub fn has_tab(&self, id: &str) -> bool {
        self.tabs.iter().any(|(t, _)| *t == id)
    }

    /// `id` is a tab saved here but drawn elsewhere (see [`App::aside`]).
    pub fn is_aside(&self, id: &str) -> bool {
        self.aside.contains(&id)
    }
}

/// State of a panel on its home page on first run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Initial {
    Open,
    Folded,
    Absent,
}

pub struct PanelDef {
    pub id: &'static str,
    pub title: &'static str,
    /// Home page id.
    pub page: &'static str,
    /// May be added to other tabs.
    pub movable: bool,
    pub initial: Initial,
    pub half: bool,
    /// Starts in the side column of its home page.
    pub side: bool,
    pub render: fn() -> AnyView,
    /// The line a folded panel shows. Runs reactively, as `shown` does.
    pub summary: Option<fn() -> Option<String>>,
    /// False: the panel draws nothing (no row, no button) and keeps its saved
    /// place. Runs reactively; may read signals and `use_context`. None: always.
    pub shown: Option<fn() -> bool>,
}

/// The items to draw: a hidden panel draws nothing but stays in the layout.
fn drawn(items: &[PanelItem], shown: impl Fn(&str) -> bool) -> Vec<PanelItem> {
    items.iter().filter(|i| shown(&i.panel)).cloned().collect()
}

fn item_from_def(d: &PanelDef, folded: bool) -> PanelItem {
    PanelItem {
        panel: d.id.to_string(),
        folded,
        half: d.half,
        side: d.side,
        wide: None,
        narrow: None,
    }
}

/// The panels page `page` shows, in order. `all` is the registry: its entries
/// whose home is `page` are the page's own; a saved guest (a panel from another
/// page) is kept while the registry knows it and it is movable; a saved plot's
/// panel while `plots` has that plot.
pub fn resolve(
    all: &[&PanelDef],
    plots: &[SavedPlot],
    page: &str,
    saved: Option<&PageLayout>,
) -> Vec<PanelItem> {
    let defs: Vec<&PanelDef> = all.iter().copied().filter(|d| d.page == page).collect();
    let Some(saved) = saved else {
        return defs
            .iter()
            .filter(|d| d.initial != Initial::Absent)
            .map(|d| item_from_def(d, d.initial == Initial::Folded))
            .collect();
    };
    let mut items: Vec<PanelItem> = saved
        .items
        .iter()
        .filter(|i| match edit::plot_id_of(&i.panel) {
            Some(id) => edit::has_plot(plots, id),
            None => all
                .iter()
                .any(|d| d.id == i.panel && (d.page == page || d.movable)),
        })
        .cloned()
        .collect();
    for (n, d) in defs.iter().enumerate() {
        let known =
            saved.items.iter().any(|i| i.panel == d.id) || saved.removed.iter().any(|r| r == d.id);
        if d.initial == Initial::Absent || known {
            continue;
        }
        let at = defs[..n]
            .iter()
            .rev()
            .find_map(|e| items.iter().position(|i| i.panel == e.id))
            .map_or(0, |p| p + 1);
        items.insert(at, item_from_def(d, true));
    }
    items
}

/// The columns of a panel that starts at the side of its page.
const SIDE: u8 = 4;

/// Where each of a page's panels stands, in the order of `items`: where the
/// owner put it, or else where it ships. One that is new to an arranged page
/// goes under the rest.
fn places(items: &[PanelItem], narrow: bool) -> Vec<Place> {
    let saved = |i: &PanelItem| if narrow { i.narrow } else { i.wide };
    let next = items
        .iter()
        .filter_map(saved)
        .map(|p| p.at.saturating_add(1))
        .max()
        .unwrap_or_default();
    let main = if items.iter().any(|i| i.side) {
        COLUMNS - SIDE
    } else {
        COLUMNS
    };
    // The second of two halves stands beside the first.
    let mut second = false;
    items
        .iter()
        .enumerate()
        .map(|(n, i)| {
            let (x, w) = if narrow {
                (0, COLUMNS)
            } else if i.side {
                (main, SIDE)
            } else if i.half {
                second = !second;
                (if second { 0 } else { main / 2 }, main / 2)
            } else {
                second = false;
                (0, main)
            };
            saved(i).unwrap_or(Place {
                at: next.saturating_add(n as u16),
                x,
                w,
                h: None,
            })
        })
        .collect()
}

/// The owner arranged the page at this width, so there it is shown as a board.
fn arranged(items: &[PanelItem], narrow: bool) -> bool {
    items
        .iter()
        .any(|i| if narrow { i.narrow } else { i.wide }.is_some())
}

/// Coalesces saves: at most one in flight, the latest state sent after it.
#[derive(Default)]
pub struct SaveQueue {
    in_flight: bool,
    dirty: bool,
}

impl SaveQueue {
    /// True: start a save now.
    pub fn changed(&mut self) -> bool {
        if self.in_flight {
            self.dirty = true;
            false
        } else {
            self.in_flight = true;
            true
        }
    }

    /// True: start another save with the current state.
    pub fn finished(&mut self) -> bool {
        self.in_flight = std::mem::take(&mut self.dirty);
        self.in_flight
    }
}

/// The page's entry. The whole bar is written first when its order is not
/// stored yet or the tab is missing: `page_mut` would append the tab at the end.
fn page_entry<'a>(
    l: &'a mut UiLayout,
    app: &Shipped,
    tab: &str,
    tab_name: &str,
    page: &str,
) -> &'a mut PageLayout {
    if !l.tabs_ordered || !l.tabs.iter().any(|t| t.id == tab) {
        edit::materialised(l, app);
    }
    l.page_mut(tab, tab_name, page)
}

/// Write the page's full resolved list, changed by `f`, into `layout`; nothing
/// when the tab is gone (a fold on a deleted own tab must not recreate it).
fn write_page(
    layout: &mut UiLayout,
    app: &Shipped,
    (tab, tab_name, page): (&str, &str, &str),
    f: impl FnMut(&mut PanelItem),
) {
    if !edit::tab_exists(layout, app, tab) {
        return;
    }
    let mut items = resolve(&app.defs, &layout.plots, page, layout.page(page));
    items.iter_mut().for_each(f);
    page_entry(layout, app, tab, tab_name, page).items = items;
}

/// `layout` with one panel's fold state flipped.
fn toggled(layout: &mut UiLayout, app: &Shipped, at: (&str, &str, &str), panel: &str) {
    write_page(layout, app, at, |i| {
        if i.panel == panel {
            i.folded = !i.folded;
        }
    });
}

/// `layout` with one panel unfolded.
fn opened(layout: &mut UiLayout, app: &Shipped, at: (&str, &str, &str), panel: &str) {
    write_page(layout, app, at, |i| {
        if i.panel == panel {
            i.folded = false;
        }
    });
}

/// `layout` with every panel on the page folded (or opened).
fn all_set(layout: &mut UiLayout, app: &Shipped, at: (&str, &str, &str), folded: bool) {
    write_page(layout, app, at, |i| i.folded = folded);
}

#[derive(Serialize)]
struct SaveArgs {
    layout: UiLayout,
}

/// How far the `ui_layout` read got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Load {
    Loading,
    Loaded,
    /// The saved state is unknown: saving would write over it.
    Failed,
}

impl Load {
    /// A click may change the screen.
    fn may_change(self) -> bool {
        self != Self::Loading
    }

    /// A change may be saved.
    fn may_save(self) -> bool {
        self == Self::Loaded
    }
}

/// The saved layout, shared by every page; changes are saved in the background.
#[derive(Clone, Copy)]
pub struct LayoutState {
    app: &'static App,
    layout: RwSignal<UiLayout>,
    queue: StoredValue<SaveQueue>,
    load: RwSignal<Load>,
    editing: RwSignal<bool>,
    save_failed: RwSignal<bool>,
    /// Why the last save was refused.
    save_error: RwSignal<Option<String>>,
    /// A save is under way.
    busy: RwSignal<bool>,
    /// The panel being dragged, with the page it is on.
    carried: RwSignal<Option<(PageRef, String)>>,
    /// Counts links that asked for a section, so a drawn page shows it.
    asked: RwSignal<u32>,
}

impl LayoutState {
    /// Reads `app`'s layout once. After a failed read the default shows and changes are not saved.
    pub fn load(app: &'static App) -> Self {
        let state = Self {
            app,
            layout: RwSignal::new(UiLayout::default()),
            queue: StoredValue::new(SaveQueue::default()),
            load: RwSignal::new(Load::Loading),
            editing: RwSignal::new(false),
            save_failed: RwSignal::new(false),
            save_error: RwSignal::new(None),
            busy: RwSignal::new(false),
            carried: RwSignal::new(None),
            asked: RwSignal::new(0),
        };
        spawn_local(async move {
            match api::invoke::<UiLayout>(app.read, &NoArgs {}).await {
                Ok(layout) => {
                    state.layout.set(layout);
                    state.load.set(Load::Loaded);
                }
                Err(_) => state.load.set(Load::Failed),
            }
        });
        state
    }

    /// The tab bar's tabs; reactive.
    pub fn tabs(&self) -> Vec<edit::TabView> {
        self.layout.with(|l| edit::tabs(l, &self.app.shipped()))
    }

    /// Edit layout is on.
    pub fn editing(&self) -> ReadSignal<bool> {
        self.editing.read_only()
    }

    pub fn set_editing(&self, on: bool) {
        self.editing.set(on);
    }

    /// The layout was read, so edits can be saved; reactive.
    pub fn editable(&self) -> bool {
        self.load.get().may_save()
    }

    /// Saves a plot over `id`, or as a new one; returns its id (see `edit::plot_saved`).
    pub fn save_plot(
        &self,
        id: Option<String>,
        title: String,
        spec: PlotSpec,
    ) -> Result<String, String> {
        if !self.load.get_untracked().may_change() {
            return Err("The layout is still loading".to_string());
        }
        // Edited on a copy, so a refused save changes and saves nothing.
        let mut next = self.layout.get_untracked();
        let out = edit::plot_saved(&mut next, id.as_deref(), &title, &spec)?;
        self.change(|l| *l = next);
        Ok(out)
    }

    /// Deletes a plot and its panel from every page.
    pub fn delete_plot(&self, id: &str) {
        self.change(|l| edit::plot_deleted(l, id));
    }

    /// Applies `f`, given what the app ships, then saves through the queue
    /// (same rules as `toggle`).
    pub fn edit(&self, f: impl FnOnce(&mut UiLayout, &Shipped)) {
        self.change(|l| f(l, &self.app.shipped()));
    }

    /// True after a save returned Err; cleared by the next Ok.
    pub fn save_failed(&self) -> ReadSignal<bool> {
        self.save_failed.read_only()
    }

    /// A panel is being dragged; reactive.
    pub fn carrying(&self) -> bool {
        self.carried.with(Option::is_some)
    }

    /// The dragged panel may be dropped on the tab whose shown page is `to`; reactive.
    pub fn may_send(&self, to: &PageRef) -> bool {
        self.carried.with(|c| {
            c.as_ref().is_some_and(|(from, panel)| {
                self.layout
                    .with(|l| edit::sendable(l, &self.app.shipped(), from, to, panel))
            })
        })
    }

    /// Sends the dragged panel to `to` and ends the drag.
    pub fn send(&self, to: &PageRef) {
        if let Some((from, panel)) = self.carried.get_untracked() {
            self.edit(|l, app| edit::panel_sent(l, app, &from, to, &panel));
        }
        self.carried.set(None);
    }

    pub fn toggle(&self, tab: &str, tab_name: &str, page: &str, panel: &str) {
        self.change(|l| toggled(l, &self.app.shipped(), (tab, tab_name, page), panel));
    }

    /// Shows `panel`, for a link that points at it.
    pub fn open(&self, tab: &str, tab_name: &str, page: &str, panel: &str) {
        browser::session_set(&menu_key(page), panel);
        self.asked.update(|n| *n += 1);
        let app = self.app.shipped();
        let folded = self.layout.with_untracked(|l| {
            resolve(&app.defs, &l.plots, page, l.page(page))
                .iter()
                .any(|i| i.panel == panel && i.folded)
        });
        if folded {
            self.change(|l| opened(l, &app, (tab, tab_name, page), panel));
        }
    }

    pub fn set_all(&self, tab: &str, tab_name: &str, page: &str, folded: bool) {
        self.change(|l| all_set(l, &self.app.shipped(), (tab, tab_name, page), folded));
    }

    fn change(&self, f: impl FnOnce(&mut UiLayout)) {
        let load = self.load.get_untracked();
        if !load.may_change() {
            return;
        }
        self.layout.update(f);
        if load.may_save()
            && self
                .queue
                .try_update_value(SaveQueue::changed)
                .unwrap_or(false)
        {
            self.save();
        }
    }

    /// A failed save keeps the state as clicked and sets `save_failed`.
    fn save(self) {
        self.busy.set(true);
        spawn_local(async move {
            loop {
                let layout = self.layout.get_untracked();
                let saved = api::invoke::<UiLayout>(self.app.save, &SaveArgs { layout }).await;
                self.save_failed.try_set(saved.is_err());
                self.save_error.try_set(saved.err());
                if !self
                    .queue
                    .try_update_value(SaveQueue::finished)
                    .unwrap_or(false)
                {
                    break;
                }
            }
            self.busy.try_set(false);
        });
    }
}

/// The plot builder is open on a saved plot (its id) or a new one; `opener`
/// is the selector of the control that opened it.
#[derive(Clone)]
struct Building {
    plot: Option<String>,
    opener: String,
}

/// The builder's Save after the saved layout could not be read.
const NOTHING_SAVED: &str =
    "Nothing can be saved right now: your layout could not be read. Restart the app and try again.";

/// What the builder's filters pick from: the categories, groups and accounts
/// the pages already use; reactive, so it follows the report as it loads.
fn filter_options() -> FilterOptions {
    crate::state().report.data.with(|r| {
        let Some(Ok(r)) = r else {
            return FilterOptions::default();
        };
        let mut groups: Vec<String> = r
            .monthly_budgets
            .iter()
            .flat_map(|b| b.plan.groups.iter().map(|g| g.name.clone()))
            .chain(r.custom_spending_groups.iter().cloned())
            .collect();
        groups.sort_by_key(|n| n.to_lowercase());
        groups.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let named = |n: &String| (n.clone(), n.clone());
        FilterOptions {
            categories: r
                .category_catalog
                .entries
                .iter()
                .map(|e| named(&e.name))
                .collect(),
            groups: groups.iter().map(named).collect(),
            accounts: r
                .cash_overview
                .accounts
                .iter()
                .map(|a| (a.account_id.clone(), a.name.clone()))
                .collect(),
            currencies: r
                .time_trends
                .currencies
                .iter()
                .map(|c| c.currency.code.clone())
                .collect(),
        }
    })
}

/// A saved plot's panel body: the plot under its title, or a muted card when
/// this build can't read its spec. Its insight goes to `insight`.
fn plot_body(
    state: LayoutState,
    id: String,
    title: Memo<String>,
    insight: RwSignal<Option<String>>,
) -> AnyView {
    // The raw JSON first, so other layout changes (folds, moves) don't re-parse the spec.
    let raw = Memo::new(move |_| {
        state
            .layout
            .with(|l| l.plots.iter().find(|p| p.id == id).map(|p| p.spec.clone()))
    });
    let spec =
        Memo::new(move |_| raw.with(|r| serde_json::from_value::<PlotSpec>(r.clone()?).ok()));
    let readable = Memo::new(move |_| spec.with(Option::is_some));
    let spec = Signal::derive(move || spec.get().unwrap_or_default());
    (move || {
        let body = if readable.get() {
            view! { <PlotView spec=spec insight=insight title=title /> }.into_any()
        } else {
            view! { <p class=PLOT_UNREADABLE>"This plot can't be drawn in this version"</p> }
                .into_any()
        };
        view! {
            <Card>
                <CardHeader>
                    <CardTitle>{move || title.get()}</CardTitle>
                </CardHeader>
                {body}
            </Card>
        }
    })
    .into_any()
}

/// Where this session keeps the section chosen in `page`'s menu.
fn menu_key(page: &str) -> String {
    format!("menu.{page}")
}

/// The menu of `page` starts at `panel`, for a link to it; empty is its first.
pub fn menu_at(page: &str, panel: &str) {
    browser::session_set(&menu_key(page), panel);
}

/// The section a menu shows: the one picked while the page has it, else the first.
fn menu_choice(items: &[PanelItem], picked: &str) -> String {
    items
        .iter()
        .find(|i| i.panel == picked)
        .or(items.first())
        .map(|i| i.panel.clone())
        .unwrap_or_default()
}

/// A page's panels, as its saved layout says. A page that is a `board`, or one
/// the owner arranged, shows them all, each where it stands; any other shows
/// one at a time, picked above it. In Edit layout every page is a board, with
/// each panel's controls, "Fold all", "Add a panel" and "Reset this tab".
#[component]
pub fn PageView(
    #[prop(into)] tab: String,
    #[prop(into)] tab_name: String,
    #[prop(into)] page: String,
    /// On a wide window the sections are a menu beside the page, not a row
    /// above it.
    #[prop(optional)]
    menu: bool,
    /// Its panels are all shown, as a board, before the owner arranges it.
    #[prop(optional)]
    board: bool,
) -> impl IntoView {
    let state = expect_context::<LayoutState>();
    let app = state.app;
    // An own tab (not a built-in one) is emptied rather than reset.
    let own = !app.shipped().has_tab(&tab);
    let at = StoredValue::new(PageRef {
        tab,
        tab_name,
        page,
    });
    let items = Memo::new(move |_| {
        at.with_value(|a| {
            state
                .layout
                .with(|l| resolve(&(app.panels)(), &l.plots, &a.page, l.page(&a.page)))
        })
    });
    let editing = state.editing;
    let narrow = RwSignal::new(false);
    let stands = Memo::new(move |_| {
        editing.get() || (!menu && (board || items.with(|v| arranged(v, narrow.get()))))
    });
    // One section at a time, unless the page is a board.
    let single = Signal::derive(move || !stands.get());
    let wide_menu = menu.then(menu_beside);
    let in_menu = Signal::derive(move || single.get() && wide_menu.is_some_and(|w| w.get()));
    // The section the menu shows. A reload keeps it, as it keeps the page.
    let picked = RwSignal::new(at.with_value(|a| browser::session_get(&menu_key(&a.page))));
    Effect::new(move |_| {
        state.asked.track();
        picked.set(at.with_value(|a| browser::session_get(&menu_key(&a.page))));
    });
    // Read inside reactive closures, so `shown` may track signals.
    let visible = move || items.with(|v| drawn(v, |id| app.is_shown(id)));
    // Edit layout lists every item: one with nothing to show is a muted row.
    let listed = move || {
        if editing.get() {
            items.get()
        } else {
            visible()
        }
    };
    // The picked section while it draws something, else the first that does.
    let chosen = Memo::new(move |_| {
        let drawn = visible();
        picked.with(|p| menu_choice(&drawn, p))
    });
    let all_folded = move || visible().iter().all(|i| i.folded);
    // Nothing drawn (e.g. Settings' workspace still loading): no "Fold all".
    // A memo, so only the control redraws when the first panel shows.
    let any_drawn = Memo::new(move |_| !visible().is_empty());
    let edit = move |f: &dyn Fn(&mut UiLayout, &Shipped, &PageRef)| {
        at.with_value(|a| state.edit(|l, app| f(l, app, a)));
    };
    let position = move |id: &str| items.with(|v| v.iter().position(|i| i.panel == id));
    // Focus goes back to a control after the edit redraws, disables or removes the pressed one.
    let refocus = move |edited: Edited, id: &str| {
        let shown = items.get_untracked();
        let (title, after) = state.layout.with_untracked(|l| {
            let after: Vec<(String, String)> = shown
                .iter()
                .filter_map(|i| Some((i.panel.clone(), app.panel_title(l, &i.panel)?)))
                .collect();
            (app.panel_title(l, id).unwrap_or_default(), after)
        });
        let after: Vec<Placed<'_>> = after
            .iter()
            .map(|(i, t)| (i.as_str(), t.as_str()))
            .collect();
        focus_on(focus_after(edited, id, &title, &after));
    };
    // The panels drawn, in the order they stand.
    let blocks = Memo::new(move |_| {
        let at = places(&items.get(), narrow.get());
        let drawn = listed();
        let mut blocks: Vec<(String, Place)> = items.with(|v| {
            v.iter()
                .zip(at)
                .filter(|(i, _)| drawn.iter().any(|d| d.panel == i.panel))
                .map(|(i, p)| {
                    // Folded it is a row, whatever height it was set to.
                    let h = p.h.filter(|_| !i.folded);
                    (i.panel.clone(), Place { h, ..p })
                })
                .collect()
        });
        blocks.sort_by_key(|(_, p)| p.at);
        blocks
    });
    let grid = Board::new(
        narrow,
        blocks.into(),
        Callback::new(move |blocks: Vec<(String, Place)>| {
            let narrow = narrow.get_untracked();
            edit(&|l, d, a| edit::panels_placed(l, d, a, narrow, &blocks));
        }),
        // In hand it may also go to another tab, whose chip takes it.
        Callback::new(move |held: Option<String>| {
            state.carried.set(held.map(|id| (at.get_value(), id)));
        }),
    );
    // The plot builder, while open.
    let building = RwSignal::new(None::<Building>);
    // Why "Add a panel" refused the last pick.
    let gallery_error = RwSignal::new(None::<String>);
    let panel = move |panel: String| {
        let def = app.panel(&panel);
        let plot = edit::plot_id_of(&panel).map(str::to_owned);
        if def.is_none() && plot.is_none() {
            return None;
        }
        let id = StoredValue::new(panel);
        let is = move |panel: &str| id.with_value(|id| id == panel);
        let title = Memo::new(move |_| {
            id.with_value(|id| state.layout.with(|l| app.panel_title(l, id)))
                .unwrap_or_default()
        });
        let menu_place = Signal::derive(move || single.get().then(|| chosen.with(|c| is(c))));
        let folded = Signal::derive(move || match menu_place.get() {
            Some(chosen) => !chosen,
            None => items.with(|v| v.iter().any(|i| is(&i.panel) && i.folded)),
        });
        // A plot's summary is its insight, once its data has loaded.
        let insight = RwSignal::new(None::<String>);
        let summary = Signal::derive(move || match def {
            Some(def) => def.summary.and_then(|f| f()),
            None => insight.get(),
        });
        let fixed =
            Signal::derive(move || blocks.with(|b| b.iter().any(|(b, p)| is(b) && p.h.is_some())));
        let bar = move || {
            editing.get().then(|| {
                view! {
                    <EditBar
                        title=title.get()
                        fixed=fixed
                        on_grab=Callback::new(move |e| id.with_value(|id| grid.grab(id, &e, false)))
                        on_key=Callback::new(move |e| {
                            id.with_value(|id| {
                                if grid.key(id, &e) {
                                    refocus(Edited::Placed, id);
                                }
                            });
                        })
                        on_fit=Callback::new(move |()| {
                            id.with_value(|id| {
                                grid.fit(id);
                                refocus(Edited::Placed, id);
                            });
                        })
                        on_remove=Callback::new(move |()| {
                            id.with_value(|id| {
                                let Some(at) = position(id) else { return };
                                edit(&|l, d, a| edit::panel_removed(l, d, a, id));
                                refocus(Edited::Removed(at), id);
                            });
                        })
                    />
                }
            })
        };
        // Only Edit layout makes a panel quiet, so outside it a frame is never redrawn.
        let quiet = Memo::new(move |_| editing.get() && !id.with_value(|id| app.is_shown(id)));
        let plot = StoredValue::new(plot);
        // A plot this build can read: only it can be edited.
        let readable = Memo::new(move |_| {
            plot.with_value(|p| {
                p.as_ref().is_some_and(|id| {
                    state.layout.with(|l| {
                        l.plots.iter().any(|p| {
                            p.id == *id
                                && serde_json::from_value::<PlotSpec>(p.spec.clone()).is_ok()
                        })
                    })
                })
            })
        });
        // A plot's "Edit plot", in and out of Edit layout, while the layout can be saved.
        let editable_plot = Signal::derive(move || state.editable() && readable.get());
        let action = move || {
            let plot = plot.get_value().filter(|_| editable_plot.get())?;
            let aria = edit_label(&title.get());
            let opener = id.with_value(|panel| in_panel(panel, &aria));
            Some(view! {
                <PanelAction
                    text="Edit plot"
                    aria=aria
                    on_click=Callback::new(move |()| {
                        building.set(Some(Building { plot: Some(plot.clone()), opener: opener.clone() }));
                    })
                />
            })
        };
        let frame = move || {
            view! {
                <PanelFrame
                    panel=id.get_value()
                    title=title
                    summary=summary
                    folded=folded
                    on_toggle=Callback::new(move |()| {
                        id.with_value(|id| at.with_value(|a| state.toggle(&a.tab, &a.tab_name, &a.page, id)))
                    })
                    in_menu=menu_place
                    editing=editing
                    edit=bar
                    action=action
                    has_action=editable_plot
                    quiet=quiet.get()
                >
                    {match def {
                        Some(def) => (def.render)(),
                        None => plot_body(state, plot.get_value().unwrap_or_default(), title, insight),
                    }}
                </PanelFrame>
            }
        };
        Some(view! {
            <Block board=grid id=id.get_value() on=stands editing=editing>
                {frame}
            </Block>
        })
    };
    let addable = Signal::derive(move || {
        at.with_value(|a| state.layout.with(|l| edit::addable(l, &app.shipped(), a)))
    });
    let own_plots = Signal::derive(move || {
        at.with_value(|a| state.layout.with(|l| edit::own_plots(l, &app.shipped(), a)))
    });
    let ready_plots = Signal::derive(move || {
        if app.plots && state.editable() {
            ready_made()
                .into_iter()
                .map(|(name, _)| name.to_owned())
                .collect()
        } else {
            Vec::new()
        }
    });
    let builder = move || {
        let b = building.get()?;
        let saved = b.plot.as_ref().and_then(|id| {
            state.layout.with_untracked(|l| {
                l.plots.iter().find(|p| p.id == *id).map(|p| {
                    let spec =
                        serde_json::from_value::<PlotSpec>(p.spec.clone()).unwrap_or_default();
                    (p.title.clone(), spec)
                })
            })
        });
        let existing = saved.is_some();
        let options = Memo::new(move |_| filter_options());
        let (name, spec) = saved.unwrap_or_default();
        let heading = if existing {
            name.clone()
        } else {
            NEW_PLOT.to_owned()
        };
        let (plot, opener) = (StoredValue::new(b.plot), StoredValue::new(b.opener));
        // Closed after the callback that closes it has returned.
        let close = move |closed: Closed| {
            set_timeout(move || building.set(None), std::time::Duration::ZERO);
            let editing = editing.get_untracked();
            opener.with_value(|o| focus_on(focus_after_builder(&closed, o, editing)));
        };
        // A save waits for the backend: it closes once written; refused, the
        // layout goes back to how it was and the builder says why.
        let waiting = RwSignal::new(None::<(Closed, UiLayout)>);
        let refused = RwSignal::new(None::<String>);
        Effect::new(move |_| {
            if state.busy.get() || waiting.with(Option::is_none) {
                return;
            }
            let Some((closed, before)) = waiting.try_update(Option::take).flatten() else {
                return;
            };
            match state.save_error.get_untracked() {
                None => close(closed),
                Some(why) => {
                    state.change(|l| *l = before);
                    refused.set(Some(format!("Not saved: {why}")));
                }
            }
        });
        Some(view! {
            <PlotBuilder
                heading=heading
                name=name
                spec=spec
                existing=existing
                filter_options=Signal::from(options)
                save_refused=refused
                on_save=Callback::new(move |(how, title, spec): (Saving, String, PlotSpec)| {
                    if !state.load.get_untracked().may_save() {
                        return Err(NOTHING_SAVED.to_owned());
                    }
                    if waiting.with_untracked(Option::is_some) {
                        return Ok(());
                    }
                    refused.set(None);
                    let before = state.layout.get_untracked();
                    let over = match how {
                        Saving::Over => plot.get_value(),
                        Saving::New => None,
                    };
                    let id = state.save_plot(over.clone(), title.clone(), spec)?;
                    let panel = edit::plot_panel_id(&id);
                    if over.is_none() {
                        edit(&|l, d, a| edit::panel_added(l, d, a, &panel));
                    }
                    waiting.set(Some((Closed::Saved { panel, title: title.trim().to_owned() }, before)));
                    Ok(())
                })
                on_delete=Callback::new(move |()| {
                    if let Some(id) = plot.get_value() {
                        state.delete_plot(&id);
                    }
                    close(Closed::Deleted);
                })
                on_close=Callback::new(move |()| close(Closed::Cancelled))
            />
        })
    };
    let sections = Signal::derive(move || {
        state.layout.with(|l| {
            listed()
                .into_iter()
                .filter_map(|i| app.panel_title(l, &i.panel).map(|t| (i.panel, t)))
                .collect::<Vec<_>>()
        })
    });
    let choose = Callback::new(move |id: String| {
        at.with_value(|a| browser::session_set(&menu_key(&a.page), &id));
        picked.set(id);
    });
    // Panels wait for the saved layout, so one saved folded never mounts.
    let ready = move || state.load.get() != Load::Loading;
    move || {
        ready().then(|| {
            view! {
                {move || (any_drawn.get() && editing.get()).then(|| view! {
                    <div class="flex justify-end">
                        <Button
                            variant=Variant::Ghost
                            size=Size::Sm
                            on_click=Callback::new(move |_| {
                                let folded = !all_folded();
                                at.with_value(|a| state.set_all(&a.tab, &a.tab_name, &a.page, folded));
                            })
                        >
                            {move || if all_folded() { "Open all" } else { "Fold all" }}
                        </Button>
                    </div>
                })}
                {move || (single.get() && !in_menu.get() && sections.with(|s| s.len() > 1)).then(|| view! {
                    <div class=SWITCHER_ROW>
                        <SegmentedControl
                            label="Sections"
                            class=SWITCHER
                            value=Signal::from(chosen)
                            on_change=choose
                            items=sections.get()
                        />
                    </div>
                })}
                <SectionMenu
                    on=in_menu
                    items=sections
                    chosen=chosen
                    on_choose=choose
                >
                    <BoardArea board=grid on=stands>
                        <For
                            each=move || blocks.get().into_iter().map(|(id, _)| id)
                            key=String::clone
                            children=panel
                        />
                    </BoardArea>
                </SectionMenu>
                {builder}
                {move || (own && !editing.get() && items.with(Vec::is_empty)).then(|| view! {
                    <EmptyState
                        title="Nothing on this tab yet"
                        description="Turn on Edit layout to add panels."
                    />
                })}
                {move || editing.get().then(|| view! {
                    <Gallery
                        items=addable
                        on_add=Callback::new(move |id: String| {
                            gallery_error.set(None);
                            edit(&|l, d, a| edit::panel_added(l, d, a, &id));
                            refocus(Edited::Placed, &id);
                        })
                        plots=own_plots
                        on_delete=Callback::new(move |panel: String| {
                            gallery_error.set(None);
                            if let Some(id) = edit::plot_id_of(&panel) {
                                state.delete_plot(id);
                            }
                            focus_on(focus_after_builder(&Closed::Deleted, "", true));
                        })
                        ready=ready_plots
                        on_ready=Callback::new(move |i: usize| {
                            let Some((name, spec)) = ready_made().into_iter().nth(i) else { return };
                            let taken: Vec<String> =
                                state.layout.with_untracked(|l| l.plots.iter().map(|p| p.title.clone()).collect());
                            match state.save_plot(None, copy_title(name, &taken), spec) {
                                Ok(id) => {
                                    gallery_error.set(None);
                                    let panel = edit::plot_panel_id(&id);
                                    edit(&|l, d, a| edit::panel_added(l, d, a, &panel));
                                    refocus(Edited::Placed, &panel);
                                }
                                Err(why) => gallery_error.set(Some(why)),
                            }
                        })
                        error=gallery_error
                        new_label=app.plots.then(|| NEW_PLOT.to_owned())
                        on_new=Callback::new(move |()| building.set(Some(Building {
                            plot: None,
                            opener: focus_after_builder(&Closed::Deleted, "", true),
                        })))
                    />
                    <div class=ACTIONS>
                        <Confirm
                            label=if own { "Empty this tab" } else { "Reset this tab" }
                            question=if own {
                                "Remove every panel from this tab?"
                            } else {
                                "Put this tab back as it shipped?"
                            }
                            on_yes=Callback::new(move |()| edit(&|l, _, a| edit::page_reset(l, a)))
                        />
                        <Confirm
                            label="Reset everything"
                            question="Put every tab back as it shipped and delete your own tabs?"
                            on_yes=Callback::new(move |()| {
                                state.edit(|l, _| edit::all_reset(l));
                                // An own tab shown is gone: focus the tab shown instead.
                                focus_on("button[aria-current=page]".into());
                            })
                        />
                    </div>
                })}
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::MONEY;
    use leptos::prelude::IntoAny;

    #[test]
    fn a_menu_shows_the_picked_section_or_the_first() {
        let items = [it("a", true), it("b", false)];
        assert_eq!(menu_choice(&items, "b"), "b");
        assert_eq!(menu_choice(&items, ""), "a");
        assert_eq!(menu_choice(&items, "gone"), "a");
        assert_eq!(menu_choice(&[], "b"), "");
    }

    fn def(id: &'static str, initial: Initial, half: bool) -> PanelDef {
        PanelDef {
            id,
            title: id,
            page: "p",
            movable: false,
            initial,
            half,
            side: false,
            render: || ().into_any(),
            summary: None,
            shown: None,
        }
    }

    /// Money's tabs over a registry of the test's own.
    fn shipped(defs: &[PanelDef]) -> Shipped<'_> {
        Shipped {
            defs: defs.iter().collect(),
            tabs: MONEY.tabs,
            aside: MONEY.aside,
            keep: MONEY.keep,
        }
    }

    fn it(panel: &str, folded: bool) -> PanelItem {
        PanelItem {
            panel: panel.into(),
            folded,
            half: false,
            side: false,
            wide: None,
            narrow: None,
        }
    }

    fn page(items: Vec<PanelItem>, removed: &[&str]) -> PageLayout {
        PageLayout {
            id: "p".into(),
            items,
            removed: removed.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn abc() -> [PanelDef; 3] {
        [
            def("a", Initial::Open, false),
            def("b", Initial::Folded, true),
            def("c", Initial::Absent, false),
        ]
    }

    fn ids(items: &[PanelItem]) -> Vec<(&str, bool)> {
        items.iter().map(|i| (i.panel.as_str(), i.folded)).collect()
    }

    #[test]
    fn first_run_uses_the_defaults() {
        let d = abc();
        let app = shipped(&d);
        let got = resolve(&app.defs, &[], "p", None);
        assert_eq!(
            got,
            vec![
                it("a", false),
                PanelItem {
                    panel: "b".into(),
                    folded: true,
                    half: true,
                    side: false,
                    wide: None,
                    narrow: None,
                }
            ]
        );
    }

    #[test]
    fn saved_order_and_fold_state_win() {
        let d = abc();
        let app = shipped(&d);
        let saved = page(vec![it("b", false), it("a", true)], &[]);
        assert_eq!(resolve(&app.defs, &[], "p", Some(&saved)), saved.items);
    }

    #[test]
    fn an_unknown_saved_panel_is_skipped() {
        let d = abc();
        let app = shipped(&d);
        let saved = page(vec![it("a", false), it("gone.panel", false)], &[]);
        assert_eq!(
            ids(&resolve(&app.defs, &[], "p", Some(&saved))),
            [("a", false), ("b", true)]
        );
    }

    #[test]
    fn a_removed_panel_stays_removed() {
        let d = abc();
        let app = shipped(&d);
        let saved = page(vec![it("a", false)], &["b"]);
        assert_eq!(resolve(&app.defs, &[], "p", Some(&saved)), saved.items);
    }

    #[test]
    fn an_absent_panel_is_never_inserted() {
        let d = [
            def("a", Initial::Open, false),
            def("c", Initial::Absent, false),
        ];
        let app = shipped(&d);
        let saved = page(vec![it("a", false)], &[]);
        assert_eq!(resolve(&app.defs, &[], "p", Some(&saved)), saved.items);
    }

    #[test]
    fn a_new_panel_lands_folded_after_its_registry_neighbour() {
        let d = [
            def("a", Initial::Open, false),
            def("n", Initial::Open, true),
            def("b", Initial::Open, false),
        ];
        let app = shipped(&d);
        let saved = page(vec![it("b", false), it("a", false)], &[]);
        let got = resolve(&app.defs, &[], "p", Some(&saved));
        assert_eq!(ids(&got), [("b", false), ("a", false), ("n", true)]);
        assert!(got[2].half);
    }

    #[test]
    fn a_new_first_panel_lands_at_the_start() {
        let d = [
            def("n", Initial::Open, false),
            def("a", Initial::Open, false),
        ];
        let app = shipped(&d);
        let saved = page(vec![it("a", false)], &[]);
        assert_eq!(
            ids(&resolve(&app.defs, &[], "p", Some(&saved))),
            [("n", true), ("a", false)]
        );
    }

    #[test]
    fn a_saved_absent_panel_is_kept() {
        let d = [
            def("a", Initial::Open, false),
            def("c", Initial::Absent, false),
        ];
        let app = shipped(&d);
        let saved = page(vec![it("c", false), it("a", false)], &[]);
        assert_eq!(resolve(&app.defs, &[], "p", Some(&saved)), saved.items);
    }

    const AT: (&str, &str, &str) = ("overview", "Overview", "p");

    #[test]
    fn a_toggle_writes_the_full_resolved_page_and_twice_restores_it() {
        let d = abc();
        let app = shipped(&d);
        let mut l = UiLayout::default();
        toggled(&mut l, &app, AT, "a");
        assert_eq!(ids(&l.page("p").unwrap().items), [("a", true), ("b", true)]);
        toggled(&mut l, &app, AT, "a");
        assert_eq!(
            l.page("p").unwrap().items,
            resolve(&app.defs, &[], "p", None)
        );
    }

    #[test]
    fn open_unfolds_a_folded_panel_and_leaves_an_open_one_open() {
        let d = abc();
        let app = shipped(&d);
        let mut l = UiLayout::default();
        opened(&mut l, &app, AT, "a");
        assert_eq!(
            l.page("p").unwrap().items,
            resolve(&app.defs, &[], "p", None)
        );
        opened(&mut l, &app, AT, "b");
        assert_eq!(
            ids(&l.page("p").unwrap().items),
            [("a", false), ("b", false)]
        );
    }

    #[test]
    fn set_all_folds_and_opens_every_item() {
        let d = abc();
        let app = shipped(&d);
        let mut l = UiLayout::default();
        all_set(&mut l, &app, AT, true);
        assert_eq!(ids(&l.page("p").unwrap().items), [("a", true), ("b", true)]);
        all_set(&mut l, &app, AT, false);
        assert_eq!(
            ids(&l.page("p").unwrap().items),
            [("a", false), ("b", false)]
        );
    }

    #[test]
    fn a_toggle_leaves_other_pages_alone() {
        let d = abc();
        let app = shipped(&d);
        let mut l = UiLayout::default();
        l.page_mut("t", "T", "q").items = vec![it("x", true)];
        let other = l.page("q").cloned();
        toggled(&mut l, &app, AT, "a");
        assert_eq!(l.page("q").cloned(), other);
    }

    #[test]
    fn a_fold_on_a_deleted_own_tab_changes_nothing() {
        let d = abc();
        let app = shipped(&d);
        let mut l = UiLayout::default();
        let at = ("own-1", "Trips", "own-1");
        toggled(&mut l, &app, at, "a");
        opened(&mut l, &app, at, "b");
        all_set(&mut l, &app, at, true);
        assert_eq!(l, UiLayout::default());
    }

    #[test]
    fn saving_a_page_keeps_the_tab_order() {
        let d = abc();
        let app = shipped(&d);
        let mut l = UiLayout::default();
        toggled(&mut l, &app, ("plan", "Plan", "p"), "a");
        toggled(&mut l, &app, ("overview", "Overview", "p"), "a");
        let order: Vec<_> = edit::tabs(&l, &app).into_iter().map(|t| t.id).collect();
        let want: Vec<_> = MONEY.tabs.iter().map(|(id, _)| id.to_string()).collect();
        assert_eq!(order, want);
    }

    #[test]
    fn clicks_wait_for_the_read_and_are_not_saved_after_a_failed_one() {
        let got =
            [Load::Loading, Load::Loaded, Load::Failed].map(|l| (l.may_change(), l.may_save()));
        assert_eq!(got, [(false, false), (true, true), (true, false)]);
    }

    #[test]
    fn a_hidden_panel_is_not_drawn_and_keeps_its_saved_item() {
        let mut d = abc();
        d[1].shown = Some(|| false);
        let app = shipped(&d);
        let shown = |id: &str| {
            app.defs
                .iter()
                .find(|d| d.id == id)
                .and_then(|d| d.shown)
                .is_none_or(|f| f())
        };
        let mut l = UiLayout::default();
        l.page_mut("overview", "Overview", "p").items = vec![it("a", false), it("b", false)];
        assert_eq!(
            ids(&drawn(&l.page("p").unwrap().items, shown)),
            [("a", false)]
        );
        toggled(&mut l, &app, AT, "a");
        assert_eq!(
            ids(&l.page("p").unwrap().items),
            [("a", true), ("b", false)]
        );
        all_set(&mut l, &app, AT, true);
        assert_eq!(ids(&l.page("p").unwrap().items), [("a", true), ("b", true)]);
        assert_eq!(
            ids(&drawn(&l.page("p").unwrap().items, shown)),
            [("a", true)]
        );
    }

    fn xw(items: &[PanelItem], narrow: bool) -> Vec<(u16, u8, u8)> {
        places(items, narrow)
            .iter()
            .map(|p| (p.at, p.x, p.w))
            .collect()
    }

    #[test]
    fn a_page_ships_with_its_side_and_halves_beside_each_other() {
        let mut items = ["a", "b", "c", "d"].map(|p| it(p, false));
        items[1].half = true;
        items[2].half = true;
        assert_eq!(
            xw(&items, false),
            [(0, 0, 12), (1, 0, 6), (2, 6, 6), (3, 0, 12)]
        );
        items[3].side = true;
        assert_eq!(
            xw(&items, false),
            [(0, 0, 8), (1, 0, 4), (2, 4, 4), (3, 8, 4)]
        );
        assert_eq!(
            xw(&items, true),
            [(0, 0, 12), (1, 0, 12), (2, 0, 12), (3, 0, 12)]
        );
        assert!(!arranged(&items, false));
    }

    #[test]
    fn a_computer_and_a_phone_keep_their_own_places() {
        let r = abc();
        let d = shipped(&r);
        let mut l = UiLayout::default();
        let at = PageRef {
            tab: "overview".into(),
            tab_name: "Overview".into(),
            page: "p".into(),
        };
        let place = |at, x, w, h| Place { at, x, w, h };
        let put = [
            ("b".to_owned(), place(0, 0, 5, None)),
            ("a".to_owned(), place(1, 5, 7, Some(300))),
        ];
        edit::panels_placed(&mut l, &d, &at, false, &put);
        let items = l.page("p").unwrap().items.clone();
        assert!(arranged(&items, false) && !arranged(&items, true));
        assert_eq!(xw(&items, false), [(1, 5, 7), (0, 0, 5)]);
        assert_eq!(xw(&items, true), [(0, 0, 12), (1, 0, 12)]);
        // Folded, it keeps the height it was set to.
        toggled(&mut l, &d, AT, "a");
        edit::panels_placed(
            &mut l,
            &d,
            &at,
            false,
            &[("a".to_owned(), place(0, 0, 12, None))],
        );
        let a = &l.page("p").unwrap().items[0];
        assert_eq!(a.wide, Some(place(0, 0, 12, Some(300))));
        // New to an arranged page: under the rest.
        edit::panel_added(&mut l, &d, &at, "c");
        assert_eq!(xw(&l.page("p").unwrap().items, false)[2], (3, 0, 12));
        assert!(l.validate().is_ok());
    }

    #[test]
    fn queue_coalesces() {
        let mut q = SaveQueue::default();
        assert!(q.changed());
        assert!(!q.changed());
        assert!(!q.changed());
        assert!(q.finished());
        assert!(!q.finished());
        assert!(q.changed());
    }
}
