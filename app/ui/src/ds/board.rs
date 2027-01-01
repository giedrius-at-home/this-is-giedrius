//! The board: a page's panels as blocks that stand where the owner puts them.
//! A block has a column and a width on a grid of twelve, and is as tall as what
//! it holds unless a height was set. Blocks close up, so a board has no holes:
//! each sits right under the ones above it. In Edit layout a block is moved by
//! dragging it (or its grip, on a touch screen) and sized by its corner; the
//! grip does both with the arrow keys.

use std::collections::HashMap;

use leptos::ev;
use leptos::html;
use leptos::prelude::*;
use this_is_giedrius_types::ui::{COLUMNS, Place};
use wasm_bindgen::JsCast;

use super::{Icon, Lucide, cn};
use crate::browser::SizeWatch;

/// The room between blocks, in px.
const GAP: f64 = 16.0;
/// Narrower than this, a page is a phone's: blocks are whole or half width.
const WIDE_FROM: f64 = 700.0;
/// The narrowest a block may be on a wide page, in columns.
const LEAST_WIDTH: u8 = 3;
/// The step and the least width on a narrow page.
const HALF: u8 = COLUMNS / 2;
/// A set height, in px: the least, the most and the step it snaps to.
const HEIGHT: (f64, f64, f64) = (120.0, 2000.0, 8.0);
/// How far the corner goes down before it sets a height, and not only a width.
const SETS_HEIGHT: f64 = 24.0;
/// This close to the top or bottom of the page, a drag scrolls it.
const EDGE: f64 = 56.0;

const BLOCK: &str = "absolute min-w-0";
/// Blocks that make way glide there.
const GLIDE: &str =
    "transition-[left,top] duration-200 ease-standard motion-reduce:transition-none";
/// The block in hand follows the pointer, and what is under it can be found.
const IN_HAND: &str = "pointer-events-none z-40 opacity-90 drop-shadow-xl";
/// Where the block in hand will land.
const GHOST: &str = "absolute rounded-xl border-2 border-dashed border-accent bg-accent-soft";
/// Over a block's content in Edit layout: the whole block is its handle.
const COVER: &str = "absolute inset-0 z-10 cursor-grab rounded-xl";
const CORNER: &str = "absolute bottom-1 right-1 z-20 flex size-8 cursor-nwse-resize touch-none items-center justify-center rounded-pill text-fg-muted hover:text-fg";

/// A block as it stacks: its column, its width and its height in px.
type Box3 = (u8, u8, f64);

fn beside(a: (u8, u8), b: (u8, u8)) -> bool {
    a.0 + a.1 <= b.0 || b.0 + b.1 <= a.0
}

/// The top of each block, in order, and the height of them all. An empty
/// block takes no room.
fn stack(blocks: &[Box3]) -> (Vec<f64>, f64) {
    let mut free = [0.0_f64; COLUMNS as usize];
    let tops = blocks
        .iter()
        .map(|(x, w, height)| {
            let columns = &mut free[usize::from(*x)..usize::from(x + w)];
            let top = columns.iter().copied().fold(0.0, f64::max);
            if *height > 0.0 {
                columns.fill(top + height + GAP);
            }
            top
        })
        .collect();
    (tops, (free.into_iter().fold(0.0, f64::max) - GAP).max(0.0))
}

/// Where a block held at `top` goes among `others` (as they stack without
/// it): right after the last one in its columns whose middle is above it.
fn landing(others: &[Box3], x: u8, w: u8, top: f64) -> usize {
    let (tops, _) = stack(others);
    others
        .iter()
        .zip(tops)
        .rposition(|((ox, ow, height), t)| !beside((*ox, *ow), (x, w)) && t + height / 2.0 <= top)
        .map_or(0, |p| p + 1)
}

/// `columns` to the nearest step a block may stand at.
fn snapped(columns: f64, narrow: bool) -> u8 {
    let step = if narrow { HALF } else { 1 };
    let steps = (columns / f64::from(step)).round();
    (steps.clamp(0.0, f64::from(COLUMNS / step)) as u8) * step
}

fn least(narrow: bool) -> u8 {
    if narrow { HALF } else { LEAST_WIDTH }
}

/// The blocks in order, each with its place; `at` is its index.
type Blocks = Vec<(String, Place)>;

fn numbered(mut blocks: Blocks) -> Blocks {
    for (i, (_, place)) in blocks.iter_mut().enumerate() {
        place.at = i as u16;
    }
    blocks
}

/// `blocks` after an arrow key on `id`: one step aside, or past the next block
/// in its columns; with `size`, a step wider, narrower, taller or shorter
/// than `height`. None when it cannot.
fn stepped(
    blocks: &Blocks,
    id: &str,
    key: &str,
    size: bool,
    narrow: bool,
    height: f64,
) -> Option<Blocks> {
    let mut out = blocks.clone();
    let from = out.iter().position(|(b, _)| b == id)?;
    let step = if narrow { HALF } else { 1 };
    let place = &mut out[from].1;
    match (key, size) {
        ("ArrowLeft", false) => place.x = place.x.checked_sub(step)?,
        ("ArrowRight", false) if place.x + place.w + step <= COLUMNS => place.x += step,
        ("ArrowLeft", true) if place.w >= least(narrow) + step => place.w -= step,
        ("ArrowRight", true) if place.x + place.w + step <= COLUMNS => place.w += step,
        ("ArrowUp" | "ArrowDown", true) => {
            let by = if key == "ArrowUp" { -40.0 } else { 40.0 };
            place.h = Some((height + by).clamp(HEIGHT.0, HEIGHT.1) as u16);
        }
        ("ArrowUp" | "ArrowDown", false) => {
            let here = (place.x, place.w);
            let inline = |(_, p): &(String, Place)| !beside((p.x, p.w), here);
            let to = if key == "ArrowUp" {
                out[..from].iter().rposition(inline)?
            } else {
                from + 1 + out[from + 1..].iter().position(inline)?
            };
            let block = out.remove(from);
            out.insert(to, block);
        }
        _ => return None,
    }
    Some(numbered(out))
}

/// What a drag would leave, and where the block in hand is.
#[derive(Clone, Debug, PartialEq)]
struct Draft {
    id: String,
    blocks: Blocks,
    /// Left and top of a block being moved; none while it is being sized.
    held: Option<(f64, f64)>,
}

/// Left, top, width and height, in px.
type Rect = (f64, f64, f64, f64);

/// A drag under way: where it began, and what ends with it.
struct Drag {
    id: String,
    sizes: bool,
    from: Rect,
    /// The pointer on the board when it began, and in the window now.
    began: (f64, f64),
    pointer: (f64, f64),
    listeners: Vec<WindowListenerHandle>,
    scroll: Option<leptos::leptos_dom::helpers::IntervalHandle>,
}

/// A page's board: what [`BoardArea`] and its [`Block`]s share.
#[derive(Clone, Copy)]
pub struct Board {
    /// The page is narrow (a phone's): its blocks have their own places there.
    pub narrow: RwSignal<bool>,
    saved: Signal<Blocks>,
    on_place: Callback<Blocks>,
    on_hold: Callback<Option<String>>,
    area: NodeRef<html::Div>,
    width: RwSignal<f64>,
    heights: RwSignal<HashMap<String, f64>>,
    draft: RwSignal<Option<Draft>>,
    drag: StoredValue<Option<Drag>, LocalStorage>,
    rects: Memo<HashMap<String, Rect>>,
}

impl Board {
    /// `saved`: the blocks in order. `on_place` takes them all after an edit;
    /// `on_hold` the block in hand, and None once it is let go.
    pub fn new(
        narrow: RwSignal<bool>,
        saved: Signal<Blocks>,
        on_place: Callback<Blocks>,
        on_hold: Callback<Option<String>>,
    ) -> Self {
        let width = RwSignal::new(0.0);
        let heights = RwSignal::new(HashMap::<String, f64>::new());
        let draft = RwSignal::new(None::<Draft>);
        let rects = Memo::new(move |_| {
            let blocks = draft
                .with(|d| d.as_ref().map(|d| d.blocks.clone()))
                .unwrap_or_else(|| saved.get());
            let column = (width.get() + GAP) / f64::from(COLUMNS);
            let boxes: Vec<Box3> =
                heights.with(|h| blocks.iter().map(|(id, p)| boxed(h, id, *p)).collect());
            let (tops, _) = stack(&boxes);
            blocks
                .iter()
                .zip(&boxes)
                .zip(tops)
                .map(|(((id, p), (_, _, height)), top)| {
                    let rect = (
                        f64::from(p.x) * column,
                        top,
                        f64::from(p.w) * column - GAP,
                        *height,
                    );
                    (id.clone(), rect)
                })
                .collect()
        });
        let board = Self {
            narrow,
            saved,
            on_place,
            on_hold,
            area: NodeRef::new(),
            width,
            heights,
            draft,
            drag: StoredValue::new_local(None),
            rects,
        };
        on_cleanup(move || board.let_go());
        board
    }

    fn rect(&self, id: &str) -> Option<Rect> {
        self.rects.with(|r| r.get(id).copied())
    }

    /// The block's set height, if it has one.
    fn set_height(&self, id: &str) -> Option<u16> {
        let of = |b: &Blocks| b.iter().find(|(i, _)| i == id).and_then(|(_, p)| p.h);
        self.draft
            .with(|d| d.as_ref().map(|d| of(&d.blocks)))
            .unwrap_or_else(|| self.saved.with(of))
    }

    /// A pointer went down on block `id`: move it, or size it by its corner.
    pub fn grab(self, id: &str, e: &ev::PointerEvent, sizes: bool) {
        let (Some(area), Some(from)) = (self.area.get_untracked(), untrack(|| self.rect(id)))
        else {
            return;
        };
        if e.button() != 0 || self.drag.with_value(Option::is_some) {
            return;
        }
        e.prevent_default();
        // A finger keeps the element it began on: let go, so a tab can be found.
        if let Some(el) = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        {
            let _ = el.release_pointer_capture(e.pointer_id());
        }
        let pointer = (f64::from(e.client_x()), f64::from(e.client_y()));
        let at = area.get_bounding_client_rect();
        let listeners = vec![
            window_event_listener(ev::pointermove, move |e| {
                let pointer = (f64::from(e.client_x()), f64::from(e.client_y()));
                self.drag.update_value(|d| {
                    if let Some(d) = d {
                        d.pointer = pointer;
                    }
                });
                self.follow();
            }),
            window_event_listener(ev::pointerup, move |e| {
                // Let go over a tab: the tab takes it.
                let taken = document()
                    .element_from_point(e.client_x() as f32, e.client_y() as f32)
                    .is_some_and(|el| el.closest("[data-tab]").ok().flatten().is_some());
                self.finish(!taken);
            }),
            window_event_listener(ev::pointercancel, move |_| self.finish(false)),
            window_event_listener(ev::keydown, move |e| {
                if e.key() == "Escape" {
                    self.finish(false);
                }
            }),
        ];
        let scroll =
            set_interval_with_handle(move || self.scroll(), std::time::Duration::from_millis(16))
                .ok();
        self.drag.set_value(Some(Drag {
            id: id.to_owned(),
            sizes,
            from,
            began: (pointer.0 - at.left(), pointer.1 - at.top()),
            pointer,
            listeners,
            scroll,
        }));
        if !sizes {
            self.on_hold.run(Some(id.to_owned()));
        }
        self.follow();
    }

    /// Draws the board as it would be were the block let go now.
    fn follow(self) {
        let Some(area) = self.area.get_untracked() else {
            return;
        };
        let at = area.get_bounding_client_rect();
        let Some((id, sizes, from, by)) = self.drag.with_value(|d| {
            d.as_ref().map(|d| {
                let by = (
                    d.pointer.0 - at.left() - d.began.0,
                    d.pointer.1 - at.top() - d.began.1,
                );
                (d.id.clone(), d.sizes, d.from, by)
            })
        }) else {
            return;
        };
        let narrow = self.narrow.get_untracked();
        let column = (self.width.get_untracked() + GAP) / f64::from(COLUMNS);
        let mut blocks = self.saved.get_untracked();
        let Some(index) = blocks.iter().position(|(b, _)| *b == id) else {
            return;
        };
        let held = if sizes {
            let place = &mut blocks[index].1;
            let wide = snapped((from.2 + by.0 + GAP) / column, narrow);
            place.w = wide.max(least(narrow)).min(COLUMNS - place.x);
            if place.h.is_some() || by.1.abs() > SETS_HEIGHT {
                let height = ((from.3 + by.1) / HEIGHT.2).round() * HEIGHT.2;
                place.h = Some(height.clamp(HEIGHT.0, HEIGHT.1) as u16);
            }
            None
        } else {
            let (left, top) = (from.0 + by.0, from.1 + by.1);
            let (_, mut place) = blocks.remove(index);
            place.x = snapped(left.max(0.0) / column, narrow).min(COLUMNS - place.w);
            let others: Vec<Box3> = self
                .heights
                .with_untracked(|h| blocks.iter().map(|(id, p)| boxed(h, id, *p)).collect());
            blocks.insert(landing(&others, place.x, place.w, top), (id.clone(), place));
            Some((left, top))
        };
        self.draft.set(Some(Draft {
            id,
            blocks: numbered(blocks),
            held,
        }));
    }

    /// Held near an edge, the page scrolls under the block.
    fn scroll(self) {
        let Some(y) = self.drag.with_value(|d| d.as_ref().map(|d| d.pointer.1)) else {
            return;
        };
        let Some(page) = self
            .area
            .get_untracked()
            .and_then(|a| a.closest(".app-surface").ok().flatten())
        else {
            return;
        };
        let r = page.get_bounding_client_rect();
        let by = if y < r.top() + EDGE {
            -10
        } else if y > r.bottom() - EDGE {
            10
        } else {
            return;
        };
        let was = page.scroll_top();
        page.set_scroll_top(was + by);
        if page.scroll_top() != was {
            self.follow();
        }
    }

    fn finish(self, keep: bool) {
        self.let_go();
        let draft = self.draft.try_update(Option::take).flatten();
        if let Some(draft) = draft.filter(|d| keep && self.saved.with_untracked(|s| *s != d.blocks))
        {
            self.on_place.run(draft.blocks);
        }
        self.on_hold.run(None);
    }

    /// The listeners of a drag, gone with it.
    fn let_go(self) {
        if let Some(drag) = self.drag.try_update_value(Option::take).flatten() {
            drag.listeners
                .into_iter()
                .for_each(WindowListenerHandle::remove);
            if let Some(scroll) = drag.scroll {
                scroll.clear();
            }
        }
    }

    /// An arrow key on block `id`'s grip: moves it, or with Shift sizes it.
    /// True when it changed the board.
    pub fn key(self, id: &str, e: &ev::KeyboardEvent) -> bool {
        if !e.key().starts_with("Arrow") || e.alt_key() || e.ctrl_key() || e.meta_key() {
            return false;
        }
        e.prevent_default();
        let height = untrack(|| self.rect(id)).map_or(0.0, |r| r.3);
        let narrow = self.narrow.get_untracked();
        let next = self
            .saved
            .with_untracked(|b| stepped(b, id, &e.key(), e.shift_key(), narrow, height));
        let changed = next.is_some();
        if let Some(next) = next {
            self.on_place.run(next);
        }
        changed
    }

    /// Block `id` is as tall as what it holds again.
    pub fn fit(self, id: &str) {
        let mut blocks = self.saved.get_untracked();
        if let Some((_, place)) = blocks.iter_mut().find(|(b, _)| b == id) {
            place.h = None;
            self.on_place.run(blocks);
        }
    }
}

fn boxed(heights: &HashMap<String, f64>, id: &str, place: Place) -> Box3 {
    let height = place
        .h
        .map_or_else(|| heights.get(id).copied().unwrap_or_default(), f64::from);
    (place.x, place.w, height)
}

/// Where a board's blocks are drawn; while `on` is false they are one list,
/// of which the page shows one.
#[component]
pub fn BoardArea(
    board: Board,
    #[prop(into)] on: Signal<bool>,
    children: Children,
) -> impl IntoView {
    let watch = StoredValue::new_local(None::<SizeWatch>);
    Effect::new(move |_| {
        if let Some(el) = board.area.get() {
            watch.set_value(Some(SizeWatch::width(&el, move |width| {
                // Hidden with its app: it keeps the size it had.
                if width > 0.0 {
                    board.width.try_set(width);
                    let narrow = width < WIDE_FROM;
                    if board.narrow.try_get_untracked() != Some(narrow) {
                        board.narrow.try_set(narrow);
                    }
                }
            })));
        }
    });
    let height = move || {
        on.get().then(|| {
            let bottom = board
                .rects
                .with(|r| r.values().map(|r| r.1 + r.3).fold(0.0, f64::max));
            format!("{bottom}px")
        })
    };
    let ghost = move || {
        let id = board.draft.with(|d| {
            d.as_ref()
                .filter(|d| d.held.is_some())
                .map(|d| d.id.clone())
        })?;
        let (left, top, width, height) = board.rect(&id)?;
        Some(view! {
            <div
                class=GHOST
                style=format!("left:{left}px;top:{top}px;width:{width}px;height:{height}px")
            ></div>
        })
    };
    view! {
        <div node_ref=board.area class="relative min-w-0" style:height=height>
            {ghost}
            {children()}
        </div>
    }
}

/// One block of a [`BoardArea`], around a page's panel.
#[component]
pub fn Block(
    board: Board,
    #[prop(into)] id: String,
    /// It stands on a board; else it is one of a list.
    #[prop(into)]
    on: Signal<bool>,
    /// Edit layout is on: the block can be moved and sized.
    #[prop(into)]
    editing: Signal<bool>,
    children: Children,
) -> impl IntoView {
    let id = StoredValue::new(id);
    let block = NodeRef::<html::Div>::new();
    let watch = StoredValue::new_local(None::<SizeWatch>);
    Effect::new(move |_| {
        if let Some(el) = block.get() {
            watch.set_value(Some(SizeWatch::height(&el, move |height| {
                let Some(id) = id.try_get_value() else { return };
                let known = board.heights.try_with_untracked(|h| h.get(&id).copied());
                if known.is_some_and(|k| k != Some(height)) {
                    board.heights.try_update(|h| h.insert(id, height));
                }
            })));
        }
    });
    let fixed = Memo::new(move |_| {
        (on.get())
            .then(|| id.with_value(|id| board.set_height(id)))
            .flatten()
    });
    let held = Memo::new(move |_| {
        board.draft.with(|d| {
            d.as_ref()
                .filter(|d| id.with_value(|id| d.id == *id))
                .and_then(|d| d.held)
        })
    });
    let style = move || {
        if !on.get() {
            return String::new();
        }
        let Some((left, top, width, _)) = id.with_value(|id| board.rect(id)) else {
            return String::new();
        };
        let (left, top) = held.get().unwrap_or((left, top));
        let height = fixed
            .get()
            .map_or(String::new(), |h| format!("height:{h}px;"));
        // Not seen before its height is known: it would flash at the top.
        let known = id.with_value(|id| board.heights.with(|h| h.contains_key(id)));
        let unseen = if known { "" } else { "visibility:hidden;" };
        format!("left:{left}px;top:{top}px;width:{width}px;{height}{unseen}")
    };
    let class = move || {
        if !on.get() {
            return String::new();
        }
        cn([
            BLOCK,
            if fixed.get().is_some() {
                "block-fixed"
            } else {
                ""
            },
            match (held.get().is_some(), editing.get()) {
                (true, _) => IN_HAND,
                (false, true) => GLIDE,
                (false, false) => "",
            },
        ])
    };
    view! {
        <div node_ref=block class=class style=style data-block=id.get_value()>
            {children()}
            {move || editing.get().then(|| view! {
                <div
                    class=COVER
                    on:pointerdown=move |e| {
                        // A finger on the block scrolls the page; the grip moves it.
                        if e.pointer_type() == "mouse" {
                            id.with_value(|id| board.grab(id, &e, false));
                        }
                    }
                ></div>
                <div
                    class=CORNER
                    title="Drag to size"
                    on:pointerdown=move |e| id.with_value(|id| board.grab(id, &e, true))
                >
                    <Lucide icon=Icon::MoveDiagonal2 size=14 />
                </div>
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(x: u8, w: u8) -> Place {
        Place {
            at: 0,
            x,
            w,
            h: None,
        }
    }

    fn board(of: &[(&str, u8, u8)]) -> Blocks {
        numbered(
            of.iter()
                .map(|(id, x, w)| ((*id).to_owned(), place(*x, *w)))
                .collect(),
        )
    }

    fn ids(blocks: &Blocks) -> Vec<&str> {
        blocks.iter().map(|(id, _)| id.as_str()).collect()
    }

    #[test]
    fn blocks_sit_right_under_the_ones_above() {
        let (tops, whole) = stack(&[(0, 6, 100.0), (6, 6, 300.0), (0, 6, 50.0), (0, 12, 10.0)]);
        assert_eq!(tops, [0.0, 0.0, 116.0, 316.0]);
        assert_eq!(whole, 326.0);
    }

    #[test]
    fn an_empty_block_takes_no_room() {
        let (tops, whole) = stack(&[(0, 12, 0.0), (0, 12, 40.0)]);
        assert_eq!((tops, whole), (vec![0.0, 0.0], 40.0));
        assert_eq!(stack(&[]), (vec![], 0.0));
    }

    #[test]
    fn a_block_lands_past_those_whose_middle_it_passed() {
        let others = [(0, 6, 100.0), (6, 6, 100.0), (0, 6, 100.0)];
        assert_eq!(landing(&others, 0, 6, 0.0), 0);
        assert_eq!(landing(&others, 0, 6, 49.0), 0);
        assert_eq!(landing(&others, 0, 6, 50.0), 1);
        assert_eq!(landing(&others, 6, 6, 60.0), 2);
        assert_eq!(landing(&others, 0, 6, 900.0), 3);
    }

    #[test]
    fn a_block_held_where_it_was_stays_there() {
        let all = [(0, 12, 200.0), (0, 12, 90.0), (0, 12, 300.0)];
        let (tops, _) = stack(&all);
        for (i, (x, w, _)) in all.iter().enumerate() {
            let mut others = all.to_vec();
            others.remove(i);
            assert_eq!(landing(&others, *x, *w, tops[i]), i);
        }
    }

    #[test]
    fn a_phone_has_halves_and_a_computer_columns() {
        assert_eq!(snapped(4.4, false), 4);
        assert_eq!(snapped(99.0, false), 12);
        assert_eq!(snapped(-3.0, false), 0);
        assert_eq!(snapped(4.4, true), 6);
        assert_eq!(snapped(2.0, true), 0);
    }

    #[test]
    fn arrows_move_a_block_past_the_next_in_its_columns() {
        let b = board(&[("a", 0, 6), ("b", 6, 6), ("c", 0, 6)]);
        let go = |id: &str, key: &str| stepped(&b, id, key, false, false, 100.0);
        assert_eq!(ids(&go("a", "ArrowDown").unwrap()), ["b", "c", "a"]);
        assert_eq!(ids(&go("c", "ArrowUp").unwrap()), ["c", "a", "b"]);
        assert_eq!(go("b", "ArrowDown"), None);
        assert_eq!(go("a", "ArrowLeft"), None);
        assert_eq!(go("a", "ArrowRight").unwrap()[0].1.x, 1);
        assert_eq!(go("b", "ArrowRight"), None);
        assert_eq!(go("gone", "ArrowUp"), None);
    }

    #[test]
    fn shift_and_arrows_size_a_block_within_bounds() {
        let b = board(&[("a", 0, 3), ("b", 6, 6)]);
        let go = |id: &str, key: &str| stepped(&b, id, key, true, false, 130.0);
        assert_eq!(go("a", "ArrowLeft"), None);
        assert_eq!(go("a", "ArrowRight").unwrap()[0].1.w, 4);
        assert_eq!(go("b", "ArrowRight"), None);
        assert_eq!(go("a", "ArrowDown").unwrap()[0].1.h, Some(170));
        assert_eq!(go("a", "ArrowUp").unwrap()[0].1.h, Some(120));
    }
}
