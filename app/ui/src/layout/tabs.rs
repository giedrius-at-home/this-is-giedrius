//! An app's tab bar, in and out of Edit layout: the tabs the saved layout
//! says, in its order, and the editor that moves, hides, adds, renames and
//! deletes them. Every app that is arranged shares it.

use leptos::ev;
use leptos::prelude::*;

use super::edit::{self, PageRef, TabView};
use super::{App, LayoutState, PageView};
use crate::browser;
use crate::ds::arrange::{
    DropTarget, TAB_ALERT, TAB_EDITOR, css_escaped, drop_index, drop_move, focus_on,
};
use crate::ds::patterns::{ERROR_LINE, PHONE_TAB_BAR, TAB_ROW};
use crate::ds::{Button, Icon, Lucide, Size, TABS_LIST, TABS_TRIGGER, TabChip, Variant, cn};
use crate::sidebar::{self, PageLink};

/// Where the app is: a tab of its own, or else one the owner added.
#[derive(Clone, Copy)]
struct Place {
    own: RwSignal<Option<String>>,
    chosen: Signal<String>,
    on_choose: Callback<String>,
}

impl Place {
    /// The id of the tab on screen ("plan", "own-2", …); reactive.
    fn shown(&self) -> String {
        self.own.get().unwrap_or_else(|| self.chosen.get())
    }

    /// Shows the tab `id`, built-in or own.
    fn go(&self, app: &App, id: &str) {
        if app.tabs.iter().any(|(t, _)| *t == id) {
            self.own.set(None);
            self.on_choose.run(id.to_owned());
        } else {
            self.own.set(Some(id.to_owned()));
        }
    }
}

/// An app's tab bar as its saved layout says, with "Edit layout". ⌘1–9 pick a
/// tab by position and Esc leaves Edit layout. The app provides its [`LayoutState`].
#[component]
pub fn Tabs(
    /// What the tabs are, for a screen reader ("Finance sections").
    #[prop(into)]
    label: String,
    /// Where the own tab on screen is kept across a reload.
    keep: &'static str,
    /// Some(id): an own tab is shown instead of `chosen`.
    own: RwSignal<Option<String>>,
    /// The id of the built-in tab chosen last.
    #[prop(into)]
    chosen: Signal<String>,
    /// Chooses a built-in tab by its id.
    on_choose: Callback<String>,
    /// The page a tab shows now, by its id; differs where a tab has sections.
    page_of: Callback<String, String>,
) -> impl IntoView {
    let layout = expect_context::<LayoutState>();
    let app = layout.app;
    let editing = layout.editing();
    let place = Place {
        own,
        chosen,
        on_choose,
    };
    // The default layout while it loads: the built-in tabs.
    let tabs = Memo::new(move |_| layout.tabs());
    let label = StoredValue::new(label);
    // An own tab comes back once the saved layout, which holds it, is read.
    let own_kept = StoredValue::new(Some(browser::session_get(keep)).filter(|id| !id.is_empty()));
    Effect::new(move |_| {
        if let Some(id) = own_kept.get_value()
            && tabs.with(|t| t.iter().any(|v| v.id == id && !v.hidden))
        {
            own_kept.set_value(None);
            place.own.set(Some(id));
        }
    });
    // Every later change is kept; one made first drops the wait.
    Effect::new(move |first: Option<()>| {
        let own = place.own.get().unwrap_or_default();
        if first.is_some() {
            own_kept.set_value(None);
            browser::session_set(keep, &own);
        }
    });
    let visible = Memo::new(move |_| tabs.with(|t| visible_tabs(t, &place.shown())));
    // The sidebar lists what the bar shows.
    sidebar::list_pages(
        move || {
            let shown = place.shown();
            visible.with(|v| {
                v.iter()
                    .map(|t| PageLink {
                        id: t.id.clone(),
                        name: t.name.clone(),
                        icon: (app.icon)(&t.id),
                        on: t.id == shown,
                    })
                    .collect()
            })
        },
        move |id| place.go(app, &id),
    );
    // What is on screen was deleted, or hidden by an edit while it was shown.
    Effect::new(move |prev: Option<(String, bool)>| {
        let shown = place.shown();
        let hidden = tabs.with(|t| t.iter().find(|v| v.id == shown).map(|v| v.hidden));
        if must_leave(&shown, hidden, prev.as_ref()) {
            place.go(
                app,
                &tabs.with_untracked(|t| fallback_tab(t, &shown, app.keep)),
            );
        }
        (shown, hidden.unwrap_or(true))
    });
    // ⌘1–9 pick a tab of the bar by position, Esc leaves Edit layout.
    let shown_app = crate::ds::on_screen();
    let handle = window_event_listener(ev::keydown, move |e| {
        if !shown_app() {
            return;
        }
        if e.key() == "Escape" {
            if layout.editing().get_untracked() && !escape_taken() {
                layout.set_editing(false);
            }
            return;
        }
        if !e.meta_key() || e.shift_key() || e.alt_key() || e.ctrl_key() {
            return;
        }
        if let Some(tab) = e
            .key()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=9).contains(n))
            .and_then(|n| visible.with_untracked(|v| v.get(n - 1).cloned()))
        {
            e.prevent_default();
            place.go(app, &tab.id);
        }
    });
    on_cleanup(move || handle.remove());
    let bar = move || {
        visible
            .get()
            .into_iter()
            .enumerate()
            .map(|(i, tab)| {
                let icon = (app.icon)(&tab.id);
                let id = StoredValue::new(tab.id);
                let on = move || id.with_value(|id| place.shown() == *id);
                let title = if i < 9 {
                    format!("{} (⌘{})", tab.name, i + 1)
                } else {
                    tab.name.clone()
                };
                view! {
                    <button
                        type="button"
                        role="tab"
                        aria-selected=move || on().to_string()
                        data-state=move || if on() { "active" } else { "inactive" }
                        title=title
                        class=cn([TABS_TRIGGER, "shrink-0 justify-center px-3 sm:px-4"])
                        on:click=move |e| {
                            id.with_value(|id| place.go(app, id));
                            // On a phone the bar scrolls: bring the chosen tab and its neighbours into view.
                            let options = web_sys::ScrollIntoViewOptions::new();
                            options.set_inline(web_sys::ScrollLogicalPosition::Center);
                            options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                            event_target::<web_sys::Element>(&e)
                                .scroll_into_view_with_scroll_into_view_options(&options);
                        }
                    >
                        <Lucide icon=icon size=16 />
                        {tab.name}
                    </button>
                }
            })
            .collect_view()
    };
    view! {
        <div class=TAB_ROW>
        {move || if editing.get() {
            view! { <TabEditor tabs place page_of /> }.into_any()
        } else {
            view! {
                <div
                    role="tablist"
                    aria-label=label.get_value()
                    class=cn([TABS_LIST, PHONE_TAB_BAR])
                >
                    {bar}
                </div>
            }
            .into_any()
        }}
        // Hidden while nothing could be saved: the layout is loading or its read failed.
        {move || layout.editable().then(|| view! {
            <div class=move || if editing.get() { "mb-3 mt-2 flex justify-end sm:m-0" } else { "mb-3 flex justify-end sm:m-0" }>
                <Button
                    variant=Variant::Secondary
                    size=Size::Sm
                    on_click=Callback::new(move |_| layout.set_editing(!editing.get_untracked()))
                >
                    {move || if editing.get() { "Done" } else { "Edit layout" }}
                </Button>
            </div>
        })}
        </div>
        {move || (editing.get() && layout.save_failed().get()).then(|| view! {
            <p role="alert" class=ERROR_LINE>"Could not save the layout. Your changes are kept until you close the app."</p>
        })}
    }
}

/// The tab bar in Edit layout: every tab with its controls, hidden ones last,
/// and "Add a tab". A tab is dragged by its name; a tab or a panel is dropped on one.
#[component]
fn TabEditor(
    tabs: Memo<Vec<TabView>>,
    place: Place,
    page_of: Callback<String, String>,
) -> impl IntoView {
    let layout = expect_context::<LayoutState>();
    let app = layout.app;
    let listed = Memo::new(move |_| tabs.with(|t| editor_tabs(t)));
    // The own tab whose name is being edited, its text, and a refused name's message.
    let renaming = RwSignal::new(None::<String>);
    let draft = RwSignal::new(String::new());
    let refused = RwSignal::new(None::<String>);
    // A tab deleted (or dropped by "Reset everything") mid-rename ends the rename.
    Effect::new(move |_| {
        let gone = renaming.with(|r| {
            r.as_ref()
                .is_some_and(|r| tabs.with(|t| t.iter().all(|t| &t.id != r)))
        });
        if gone {
            renaming.set(None);
            refused.set(None);
        }
    });
    // The tab being dragged, and the tab under the pointer (with "after").
    let dragging = RwSignal::new(None::<String>);
    let over = RwSignal::new(None::<(String, bool)>);
    let refocus = move |edited: TabEdited, id: &str| {
        focus_on(untrack(|| tab_focus_after(edited, id, &layout.tabs())));
    };
    let chip = move |t: TabView| {
        let id = StoredValue::new(t.id.clone());
        let name = StoredValue::new(t.name.clone());
        let hidden = t.hidden;
        // Where a panel dropped on this tab goes: the page it shows.
        let to = move || {
            id.with_value(|id| PageRef {
                tab: id.clone(),
                tab_name: name.get_value(),
                page: page_of.run(id.clone()),
            })
        };
        let ends = Memo::new(move |_| tabs.with(|v| id.with_value(|id| tab_moves(v, id))));
        let moved = move |to: Option<usize>, edited: TabEdited| {
            if let Some(to) = to {
                id.with_value(|id| {
                    layout.edit(|l, app| edit::tab_moved(l, app, id, to));
                    refocus(edited, id);
                });
            }
        };
        let drop = DropTarget {
            accepts: Signal::derive(move || {
                if layout.carrying() {
                    layout.may_send(&to())
                } else {
                    !hidden
                        && dragging
                            .with(|d| d.as_ref().is_some_and(|d| id.with_value(|id| d != id)))
                }
            }),
            over: Signal::derive(move || {
                over.with(|o| o.as_ref().is_some_and(|(o, _)| id.with_value(|id| o == id)))
            }),
            on_over: Callback::new(move |after: bool| {
                let here = Some((id.get_value(), after));
                if over.with_untracked(|o| *o != here) {
                    over.set(here);
                }
            }),
            on_leave: Callback::new(move |()| {
                if over.with_untracked(|o| {
                    o.as_ref().is_some_and(|(o, _)| id.with_value(|id| o == id))
                }) {
                    over.set(None);
                }
            }),
            on_drop: Callback::new(move |()| {
                if untrack(|| layout.carrying()) {
                    layout.send(&to());
                } else if let (Some(from), Some((_, after))) =
                    (dragging.get_untracked(), over.get_untracked())
                    && let Some(to) =
                        id.with_value(|id| tabs.with_untracked(|v| tab_drop(v, &from, id, after)))
                {
                    layout.edit(|l, app| edit::tab_moved(l, app, &from, to));
                }
                dragging.set(None);
                over.set(None);
            }),
        };
        view! {
            <TabChip
                id=t.id.clone()
                name=t.name.clone()
                active=Signal::derive(move || id.with_value(|id| place.shown() == *id))
                own=!t.built_in
                hide=(t.built_in && t.id != app.keep).then_some(hidden)
                first=Signal::derive(move || ends.get().0.is_none())
                last=Signal::derive(move || ends.get().1.is_none())
                renaming=Signal::derive(move || renaming.with(|r| id.with_value(|id| r.as_ref() == Some(id))))
                draft
                refused=Signal::derive(move || refused.get().filter(|_| renaming.with(|r| id.with_value(|id| r.as_ref() == Some(id)))))
                drop
                on_grab=Callback::new(move |on: bool| {
                    dragging.set(on.then(|| id.get_value()));
                    over.set(None);
                })
                on_pick=Callback::new(move |()| id.with_value(|id| place.go(app, id)))
                on_left=Callback::new(move |()| moved(ends.get_untracked().0, TabEdited::Left))
                on_right=Callback::new(move |()| moved(ends.get_untracked().1, TabEdited::Right))
                on_hide=Callback::new(move |h: bool| id.with_value(|id| {
                    layout.edit(|l, app| edit::tab_hidden_set(l, app, id, h));
                    refocus(if h { TabEdited::Hidden } else { TabEdited::Shown }, id);
                }))
                on_rename=Callback::new({
                    let name = t.name.clone();
                    move |()| {
                        draft.set(name.clone());
                        refused.set(None);
                        renaming.set(Some(id.get_value()));
                        id.with_value(|id| focus_on(in_tab(id, &format!("Name of {name}"))));
                    }
                })
                on_save=Callback::new(move |()| id.with_value(|id| {
                    // Checked first: a refused name writes (and saves) nothing.
                    match edit::tab_name(&draft.get_untracked()) {
                        Ok(name) => {
                            layout.edit(|l, _| {
                                let _ = edit::tab_renamed(l, id, &name);
                            });
                            renaming.set(None);
                            refused.set(None);
                            refocus(TabEdited::Named, id);
                        }
                        Err(why) => refused.set(Some(why)),
                    }
                }))
                on_cancel=Callback::new(move |()| {
                    renaming.set(None);
                    refused.set(None);
                    id.with_value(|id| refocus(TabEdited::Named, id));
                })
                on_delete=Callback::new(move |()| id.with_value(|id| {
                    layout.edit(|l, _| edit::tab_deleted(l, id));
                    refocus(TabEdited::Deleted, id);
                }))
            />
        }
    };
    let add = move |_| {
        // Checked first: a refused add writes (and saves) nothing.
        if let Err(why) = untrack(|| edit::tab_room(&layout.tabs(), &app.shipped())) {
            refused.set(Some(why));
            return;
        }
        // The name is fixed and there is room, so this is Ok.
        let mut id = String::new();
        layout.edit(|l, app| id = edit::tab_added(l, app, "New tab").unwrap_or_default());
        place.own.set(Some(id.clone()));
        draft.set("New tab".into());
        refused.set(None);
        renaming.set(Some(id.clone()));
        refocus(TabEdited::Added, &id);
    };
    view! {
        <div role="group" aria-label="Edit tabs" class=TAB_EDITOR>
            // Keyed, so a chip (and an open Delete question) outlives edits of other tabs;
            // what the chip is built from is in the key.
            <For
                each=move || listed.get()
                key=|t| (t.id.clone(), t.name.clone(), t.hidden)
                children=chip
            />
            <Button variant=Variant::Ghost size=Size::IconSm label="Add a tab" on_click=Callback::new(add)>
                <Lucide icon=Icon::Plus size=14 />
            </Button>
            // A refused add; a refused name shows in its chip.
            {move || refused.get().filter(|_| renaming.with(Option::is_none)).map(|why| view! {
                <p role="alert" class=cn([ERROR_LINE, TAB_ALERT])>{why}</p>
            })}
        </div>
    }
}

/// Esc belongs to something else: a popup is open or focus is in a text field.
fn escape_taken() -> bool {
    let doc = document();
    let popup = doc
        .query_selector("[role=dialog], [role=alertdialog]")
        .ok()
        .flatten()
        .is_some();
    let typing = doc.active_element().is_some_and(|el| {
        matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
            || el
                .get_attribute("contenteditable")
                .is_some_and(|v| v != "false")
    });
    popup || typing
}

/// The page of a tab the owner added.
#[component]
pub fn OwnPage(id: String) -> impl IntoView {
    let layout = expect_context::<LayoutState>();
    let name = untrack(|| layout.tabs())
        .into_iter()
        .find(|t| t.id == id)
        .map(|t| t.name)
        .unwrap_or_default();
    view! { <PageView tab=id.clone() tab_name=name page=id /> }
}

const OWN_PAGE: &str = "own:";

/// What names the page on screen for [`crate::ds::Pages`]: an own tab, else
/// the built-in one `built_in`.
pub fn page_key(own: Option<String>, built_in: &str) -> String {
    match own {
        Some(id) => format!("{OWN_PAGE}{id}"),
        None => built_in.to_owned(),
    }
}

/// The page `key` names: an own tab's, or what `built_in` draws for its id.
pub fn own_or_built_in(key: String, built_in: impl FnOnce(&str) -> AnyView) -> AnyView {
    match key.strip_prefix(OWN_PAGE) {
        Some(id) => view! { <OwnPage id=id.to_owned() /> }.into_any(),
        None => built_in(&key),
    }
}

/// What the tab bar shows: every tab that is not hidden, plus a hidden one while it is on screen.
fn visible_tabs(tabs: &[TabView], shown: &str) -> Vec<TabView> {
    tabs.iter()
        .filter(|t| !t.hidden || t.id == shown)
        .cloned()
        .collect()
}

/// The shown tab must be left: it is gone (`hidden` None), or it became hidden
/// while it was already shown. `prev` is the last (shown id, hidden) seen.
fn must_leave(shown: &str, hidden: Option<bool>, prev: Option<&(String, bool)>) -> bool {
    match hidden {
        None => true,
        Some(h) => h && prev.is_some_and(|(p, was)| p == shown && !was),
    }
}

/// The tab editor's order: the tabs that are not hidden, then the hidden ones.
fn editor_tabs(tabs: &[TabView]) -> Vec<TabView> {
    let (shown, hidden): (Vec<_>, Vec<_>) = tabs.iter().cloned().partition(|t| !t.hidden);
    shown.into_iter().chain(hidden).collect()
}

/// The `to` for `tab_moved` of "Move left" and "Move right" of tab `id`: past
/// the nearest tab that is not hidden; None at an end of the bar.
fn tab_moves(tabs: &[TabView], id: &str) -> (Option<usize>, Option<usize>) {
    let Some(from) = tabs.iter().position(|t| t.id == id) else {
        return (None, None);
    };
    let left = tabs[..from]
        .iter()
        .rposition(|t| !t.hidden)
        .map(|o| drop_index(from, o, false));
    let right = tabs[from + 1..]
        .iter()
        .position(|t| !t.hidden)
        .map(|o| drop_index(from, from + 1 + o, true));
    (left, right)
}

/// The `to` for `tab_moved` of tab `from` dropped on tab `over` (`after`: on
/// its right half). Decided over the tabs shown in the bar, so hidden tabs keep
/// their places; None when it would stay where it is.
fn tab_drop(tabs: &[TabView], from: &str, over: &str, after: bool) -> Option<usize> {
    let shown: Vec<&str> = tabs
        .iter()
        .filter(|t| !t.hidden)
        .map(|t| t.id.as_str())
        .collect();
    let at = |id: &str| shown.iter().position(|s| *s == id);
    let to = drop_move(at(from)?, at(over)?, after)?;
    // In the list without `from`: right after the shown tab before it, or before the first.
    let rest: Vec<&str> = tabs
        .iter()
        .map(|t| t.id.as_str())
        .filter(|t| *t != from)
        .collect();
    let shown_rest: Vec<&str> = shown.into_iter().filter(|s| *s != from).collect();
    let full = |id: &str| rest.iter().position(|t| *t == id);
    match to.checked_sub(1) {
        None => full(shown_rest.first()?),
        Some(p) => full(shown_rest.get(p)?).map(|i| i + 1),
    }
}

/// What was just done to a tab, for `tab_focus_after`.
#[derive(Clone, Copy, Debug)]
enum TabEdited {
    Left,
    Right,
    Hidden,
    Shown,
    /// Renamed, or the rename was cancelled.
    Named,
    Added,
    Deleted,
}

/// The selector of the control labelled `label` in the chip of tab `id`:
/// names repeat ("New tab"), ids do not.
fn in_tab(id: &str, label: &str) -> String {
    let (id, label) = (css_escaped(id), css_escaped(label));
    format!(
        "[data-tab=\"{id}\"] button[aria-label=\"{label}\"], [data-tab=\"{id}\"] input[aria-label=\"{label}\"]"
    )
}

/// The selector of what takes focus after an edit of tab `id`, from the tabs
/// as the edit left them: a control in its chip, or (once it is gone) the tab now shown.
fn tab_focus_after(edited: TabEdited, id: &str, tabs: &[TabView]) -> String {
    let Some(name) = tabs.iter().find(|t| t.id == id).map(|t| &t.name) else {
        return "button[aria-current=page]".into();
    };
    let (left, right) = tab_moves(tabs, id);
    let label = match edited {
        TabEdited::Left if left.is_none() => format!("Move {name} right"),
        TabEdited::Left => format!("Move {name} left"),
        TabEdited::Right if right.is_none() => format!("Move {name} left"),
        TabEdited::Right => format!("Move {name} right"),
        TabEdited::Hidden => format!("Show {name}"),
        TabEdited::Shown => format!("Hide {name}"),
        TabEdited::Named => format!("Rename {name}"),
        TabEdited::Added => format!("Name of {name}"),
        TabEdited::Deleted => return "button[aria-current=page]".into(),
    };
    in_tab(id, &label)
}

/// The tab to show after `gone` disappears (deleted or hidden while on screen): the first visible one.
fn fallback_tab(tabs: &[TabView], gone: &str, keep: &str) -> String {
    tabs.iter()
        .find(|t| !t.hidden && t.id != gone)
        // `keep` is never hidden, so this is only a guard.
        .map_or_else(|| keep.into(), |t| t.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_tab_escapes_backslash_and_quote() {
        let s = in_tab(r#"own-1"#, r#"Rename a\b"c"#);
        assert!(s.contains(r#"button[aria-label="Rename a\\b\"c"]"#), "{s}");
    }

    fn tab(id: &str, hidden: bool) -> TabView {
        TabView {
            id: id.into(),
            name: id.into(),
            built_in: true,
            hidden,
        }
    }

    fn ids(tabs: &[TabView]) -> Vec<&str> {
        tabs.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn a_hidden_tab_is_not_in_the_bar() {
        let tabs = [
            tab("overview", false),
            tab("plan", true),
            tab("manage", false),
        ];
        assert_eq!(
            ids(&visible_tabs(&tabs, "overview")),
            ["overview", "manage"]
        );
    }

    #[test]
    fn a_hidden_tab_shows_while_it_is_open() {
        let tabs = [
            tab("overview", false),
            tab("plan", true),
            tab("manage", false),
        ];
        assert_eq!(
            ids(&visible_tabs(&tabs, "plan")),
            ["overview", "plan", "manage"]
        );
    }

    #[test]
    fn the_fallback_is_the_first_visible_tab() {
        let tabs = [tab("overview", false), tab("manage", false)];
        assert_eq!(fallback_tab(&tabs, "own-1", "manage"), "overview");
    }

    #[test]
    fn the_fallback_skips_hidden_tabs() {
        let tabs = [
            tab("overview", true),
            tab("plan", true),
            tab("manage", false),
        ];
        assert_eq!(fallback_tab(&tabs, "plan", "manage"), "manage");
    }

    #[test]
    fn following_a_link_to_a_hidden_tab_stays_there() {
        let prev = ("overview".to_string(), false);
        assert!(!must_leave("plan", Some(true), Some(&prev)));
    }

    #[test]
    fn hiding_the_shown_tab_moves_away() {
        let prev = ("plan".to_string(), false);
        assert!(must_leave("plan", Some(true), Some(&prev)));
        assert!(must_leave("own-1", None, Some(&prev)));
    }

    fn own(id: &str, name: &str) -> TabView {
        TabView {
            id: id.into(),
            name: name.into(),
            built_in: false,
            hidden: false,
        }
    }

    #[test]
    fn hidden_tabs_come_last_in_the_editor() {
        let tabs = [tab("a", false), tab("b", true), tab("c", false)];
        assert_eq!(ids(&editor_tabs(&tabs)), ["a", "c", "b"]);
    }

    #[test]
    fn move_left_and_right_skip_hidden_tabs() {
        // Full order a, b(hidden), c, d.
        let tabs = [
            tab("a", false),
            tab("b", true),
            tab("c", false),
            tab("d", false),
        ];
        assert_eq!(tab_moves(&tabs, "a"), (None, Some(2)));
        // c left: before a; c right: after d.
        assert_eq!(tab_moves(&tabs, "c"), (Some(0), Some(3)));
        assert_eq!(tab_moves(&tabs, "d"), (Some(2), None));
        assert_eq!(tab_moves(&tabs, "gone"), (None, None));
    }

    #[test]
    fn a_tab_dropped_on_a_tab_lands_by_the_side_it_was_dropped_on() {
        let tabs = [tab("a", false), tab("b", false), tab("c", false)];
        assert_eq!(tab_drop(&tabs, "c", "a", false), Some(0));
        assert_eq!(tab_drop(&tabs, "c", "a", true), Some(1));
        assert_eq!(tab_drop(&tabs, "a", "c", true), Some(2));
        assert_eq!(tab_drop(&tabs, "a", "b", false), None);
        assert_eq!(tab_drop(&tabs, "b", "a", true), None);
        assert_eq!(tab_drop(&tabs, "a", "gone", true), None);
    }

    #[test]
    fn a_drop_next_to_a_hidden_tab_is_decided_by_the_tabs_shown() {
        // a, b(hidden), c: the bar shows a c.
        let tabs = [tab("a", false), tab("b", true), tab("c", false)];
        assert_eq!(tab_drop(&tabs, "c", "a", true), None);
        assert_eq!(tab_drop(&tabs, "a", "c", false), None);
        assert_eq!(tab_drop(&tabs, "c", "a", false), Some(0));
        // a after c: the end, so b keeps its place before c.
        assert_eq!(tab_drop(&tabs, "a", "c", true), Some(2));
        // A hidden tab is neither dragged nor dropped on.
        assert_eq!(tab_drop(&tabs, "b", "a", false), None);
    }

    #[test]
    fn focus_after_a_tab_edit() {
        let tabs = [
            own("own-1", "Trips"),
            tab("plan", false),
            tab("wishes", true),
        ];
        let f = |e, id| tab_focus_after(e, id, &tabs);
        assert_eq!(
            f(TabEdited::Left, "own-1"),
            in_tab("own-1", "Move Trips right")
        );
        assert_eq!(
            f(TabEdited::Right, "own-1"),
            in_tab("own-1", "Move Trips right")
        );
        // plan is the last tab shown: hidden wishes does not count.
        assert_eq!(
            f(TabEdited::Right, "plan"),
            in_tab("plan", "Move plan left")
        );
        assert_eq!(f(TabEdited::Left, "plan"), in_tab("plan", "Move plan left"));
        assert_eq!(
            f(TabEdited::Hidden, "wishes"),
            in_tab("wishes", "Show wishes")
        );
        assert_eq!(f(TabEdited::Shown, "plan"), in_tab("plan", "Hide plan"));
        assert_eq!(
            f(TabEdited::Named, "own-1"),
            in_tab("own-1", "Rename Trips")
        );
        assert_eq!(
            f(TabEdited::Added, "own-1"),
            in_tab("own-1", "Name of Trips")
        );
        assert_eq!(f(TabEdited::Deleted, "own-2"), "button[aria-current=page]");
    }

    #[test]
    fn focus_finds_the_edited_tab_when_names_repeat() {
        let tabs = [
            own("own-1", "New tab"),
            own("own-2", "New tab"),
            tab("manage", false),
        ];
        let got = tab_focus_after(TabEdited::Right, "own-2", &tabs);
        assert_ne!(got, tab_focus_after(TabEdited::Right, "own-1", &tabs));
        assert!(got.starts_with("[data-tab=\"own-2\"] button[aria-label=\"Move New tab right\"]"));
    }
}
