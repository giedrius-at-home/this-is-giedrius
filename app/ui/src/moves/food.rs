//! Move → Food & drink: what was eaten and drunk on a day, shown as what
//! it is made of rather than as the lines that were typed. A line is cut
//! into its foods (by Mistral, on the server), each with its English
//! name, its amount and its kinds. The page is a dashboard
//! ([`super::dash`]): the day's energy and nutrients as rings at the top,
//! a tile for each section under them, and a section opens over the page.
//! This file holds the form, the foods themselves (each once a meal,
//! however often it was logged), the day's score and the last two weeks;
//! the pace and the goal are [`super::nutrition`]'s, what to have next is
//! [`super::next`]'s. A food can be looked up as what it is: the food in
//! general from the Dutch table (NEVO, when the owner has downloaded it)
//! or one pack (Open Food Facts, products sold in the Netherlands); its
//! figures then come from there, and the sources are named at the foot of
//! the page.

use leptos::prelude::*;
use leptos::task::spawn_local;
use move_types::{
    DayMet, DayPace, Dish, FOOD_GROUPS, FOOD_KINDS, Food, FoodDay, NextMeal, Nutrition, Product,
    amount_from, amount_text, food_kind_group, food_kind_label, number, product_source_label,
};
use serde_json::json;

use super::dash::{NutrientDetail, NutrientPanel, Opened, Section, Tiles};
use super::nutrition::{ForYourGoal, load_pace, pace_view};
use super::viz::{
    Dot, FIGURE_TITLE, METERS, Meter, ScoreRing, ShareBar, group_color, kind_color, share_of,
};
use super::{Refusal, Tab, day_label, send, shift_day, state};
use crate::api::{Loaded, invoke, load};
use crate::ds::charts::{BarChart, Heatmap, Series, fmt};
use crate::ds::patterns::{ACTIONS, CHIPS, FIELD_ROW, HINT, MUTED, SECTION_GRID};
use crate::ds::{
    Badge, Button, CONTROL, Field, Icon, Input, Lucide, Popup, Select, SidePanel, Size, Skeleton,
    StepState, Tone, Variant, button_class, cn, step_class,
};
use crate::layout::{Initial, PanelDef};

/// Foods and dishes offered to log again, at most: typing finds the rest.
const AGAIN: usize = 8;

/// A row of the day's list: the kind's colour, the food, its amount, and
/// the buttons. The meal's heading is laid out the same, so "Amount" stands
/// over its column.
const FOOD_ROW: &str =
    "grid grid-cols-[0.625rem_minmax(0,1fr)_5.5rem_4.25rem] items-center gap-x-3";

const MEALS: [&str; 5] = ["Breakfast", "Lunch", "Dinner", "Snack", "Drink"];

/// The hour from which today's score is read as a whole day's.
const DAY_OVER_HOUR: u8 = 21;

/// The meal it most likely is at `hour` on the clock, until the owner's
/// own hours are known ([`NextMeal`]).
pub(super) fn meal_at(hour: u8) -> &'static str {
    match hour {
        4..10 => "Breakfast",
        10..15 => "Lunch",
        17..22 => "Dinner",
        _ => "Snack",
    }
}

#[derive(Clone, Copy)]
struct Form {
    id: RwSignal<String>,
    /// The day it goes under: the one shown when it was opened, also while
    /// another day is looked at.
    date: RwSignal<String>,
    name: RwSignal<String>,
    meal: RwSignal<String>,
    /// How much, as one reads it: "9 g", "2 slices", "2".
    amount: RwSignal<String>,
    drinks: RwSignal<String>,
    dish: RwSignal<String>,
    /// The product the food was looked up as.
    product: RwSignal<Option<Product>>,
    /// The kinds of the entry being changed; `None` while it is not sorted.
    kinds: RwSignal<Option<Vec<String>>>,
    /// The owner changed the kinds by hand.
    kinds_touched: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    /// A new food half typed when an entry was opened to change: it comes
    /// back after that.
    aside: StoredValue<Option<Food>>,
}

impl Form {
    fn new(meal: &str, date: String) -> Self {
        Self {
            id: RwSignal::new(String::new()),
            date: RwSignal::new(date),
            name: RwSignal::new(String::new()),
            meal: RwSignal::new(meal.to_owned()),
            amount: RwSignal::new(String::new()),
            drinks: RwSignal::new(String::new()),
            dish: RwSignal::new(String::new()),
            product: RwSignal::new(None),
            kinds: RwSignal::new(None),
            kinds_touched: RwSignal::new(false),
            error: RwSignal::new(None),
            aside: StoredValue::new(None),
        }
    }

    /// Open the entry `food` to change it. One that is open already stays
    /// as it is typed.
    fn change(&self, food: &Food) {
        let id = self.id.get_untracked();
        if id == food.id {
            return;
        }
        if id.is_empty() && !self.name.with_untracked(|n| n.trim().is_empty()) {
            // An amount that cannot be read yet is dropped, the food is not.
            let (amount, unit) = amount_from(&self.amount.get_untracked())
                .ok()
                .flatten()
                .map_or((None, String::new()), |(a, unit)| {
                    (Some(a), unit.to_owned())
                });
            self.aside.set_value(Some(Food {
                date: self.date.get_untracked(),
                meal: self.meal.get_untracked(),
                name: self.name.get_untracked(),
                amount,
                unit,
                product: self.product.get_untracked(),
                ..Food::default()
            }));
        }
        self.fill(food);
    }

    /// A new food for `date`; what is typed of one already stays.
    fn start(&self, date: String) {
        if !self.id.with_untracked(String::is_empty) {
            self.clear();
        }
        self.date.set(date);
    }

    /// `food` as the entry to change.
    fn fill(&self, food: &Food) {
        self.id.set(food.id.clone());
        self.date.set(food.date.clone());
        self.meal.set(food.meal.clone());
        self.name.set(food.name.clone());
        self.amount
            .set(amount_text(food.amount, &food.unit).unwrap_or_default());
        self.drinks.set(food.drinks.map(number).unwrap_or_default());
        self.dish.set(food.dish.clone());
        self.product.set(food.product.clone());
        self.kinds.set(food.kinds.clone());
        self.kinds_touched.set(false);
        self.error.set(None);
    }

    fn clear(&self) {
        let changed = !self.id.with_untracked(String::is_empty);
        let next = self
            .aside
            .try_update_value(Option::take)
            .flatten()
            .filter(|_| changed)
            .unwrap_or_else(|| Food {
                date: self.date.get_untracked(),
                meal: self.meal.get_untracked(),
                ..Food::default()
            });
        self.fill(&next);
    }

    /// The entry to save. The kinds go along only when the owner set them:
    /// otherwise the server keeps or finds them. What the amount weighs is
    /// the server's to work out.
    fn food(&self) -> Result<Food, String> {
        let amount = amount_from(&self.amount.get_untracked())?;
        Ok(Food {
            id: self.id.get_untracked(),
            date: self.date.get_untracked(),
            meal: self.meal.get_untracked(),
            name: self.name.get_untracked(),
            drinks: super::number(&self.drinks.get_untracked())?,
            kinds: self
                .kinds_touched
                .get_untracked()
                .then(|| self.kinds.get_untracked().unwrap_or_default()),
            unit: amount.map(|(_, unit)| unit.to_owned()).unwrap_or_default(),
            amount: amount.map(|(amount, _)| amount),
            grams: None,
            dish: self.dish.get_untracked(),
            portions: 0.0,
            product: self.product.get_untracked(),
            kcal: None,
            kcal_about: None,
            gives: None,
        })
    }

    /// `product` as what this food is: its name, and one portion of it
    /// when the pack says what a serving weighs and no amount is written.
    fn pick(&self, product: Product) {
        self.name.set(product.name.clone());
        if product.serving_g.is_some() && self.amount.get_untracked().trim().is_empty() {
            self.amount.set("1 portion".to_owned());
        }
        self.product.set(Some(product));
    }
}

/// "Arla Skyr naturel": a product by its brand and name, the brand once.
fn product_label(product: &Product) -> String {
    // Figures looked up on the web are no pack: its "brand" is the site
    // they are from, or nothing for the model's own estimate.
    if product.source == "web" {
        return if product.brand.is_empty() {
            format!("{}, an estimate", product.name)
        } else {
            format!("{}, from {}", product.name, product.brand)
        };
    }
    if product.brand.is_empty()
        || product
            .name
            .to_lowercase()
            .contains(&product.brand.to_lowercase())
    {
        product.name.clone()
    } else {
        format!("{} {}", product.brand, product.name)
    }
}

/// "Albert Heijn · 643 kcal and 23 g protein in 100 g · a portion is 15 g":
/// what a product's pack says, as far as the database has it.
fn pack_text(product: &Product) -> String {
    let mut figures = Vec::new();
    if let Some(kcal) = product.kcal {
        figures.push(format!("{} kcal", number(kcal.round())));
    }
    if let Some(protein) = product.protein {
        figures.push(format!("{} g protein", number(protein)));
    }
    let mut parts = Vec::new();
    if !product.brand.is_empty() {
        parts.push(product.brand.clone());
    }
    if !figures.is_empty() {
        parts.push(format!("{} in 100 g", figures.join(" and ")));
    }
    if let Some(serving) = product.serving_g {
        parts.push(format!("a portion is {} g", number(serving)));
    }
    if let Some(pack) = product.pack_g {
        parts.push(format!("the pack is {} g", number(pack)));
    }
    parts.join(" · ")
}

/// "9 g", "2×", or "2 drinks" for a drink without an amount; "about 60 g"
/// for what a usual portion weighs when none was written; nothing when
/// that is not known either.
pub(super) fn how_much(food: &Food) -> Option<String> {
    amount_text(food.amount, &food.unit).or_else(|| {
        food.drinks
            .filter(|d| *d > 0.0)
            .map(|d| format!("{} drinks", number(d)))
            .or_else(|| food.grams.map(|g| format!("about {} g", number(g.round()))))
    })
}

/// One food of one meal: every entry of it there, as one row of the list.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    /// The name as it was first logged in the meal.
    name: String,
    entries: Vec<Food>,
}

impl Row {
    fn portions(&self) -> f64 {
        self.entries.iter().fold(0.0, |sum, f| sum + f.portions)
    }

    /// The kilocalories as the day counts them, when every entry has
    /// them, and whether any of it is an estimate (not by a pack).
    fn kcal(&self) -> Option<(f64, bool)> {
        self.entries
            .iter()
            .map(|f| f.kcal.or(f.kcal_about))
            .sum::<Option<f64>>()
            .filter(|_| !self.entries.is_empty())
            .map(|kcal| (kcal, self.entries.iter().any(|f| f.kcal.is_none())))
    }
}

/// "129 kcal" by the pack, "about 75 kcal" by the kinds.
fn kcal_text(kcal: f64, about: bool) -> String {
    let about = if about { "about " } else { "" };
    format!("{about}{} kcal", number(kcal))
}

fn kcal_title(about: bool) -> &'static str {
    if about {
        "An estimate, by standard portions of its kinds"
    } else {
        "By the product's pack and this amount"
    }
}

/// The day's entries as the list shows them: the meals in the day's own
/// order (one of another name after them), and in each meal every food
/// once, in the order it was first logged, whatever its capitals.
fn day_rows(entries: &[Food]) -> Vec<(String, Vec<Row>)> {
    let mut meals: Vec<(String, Vec<Row>)> = Vec::new();
    for food in entries {
        let at = meals
            .iter()
            .position(|(meal, _)| *meal == food.meal)
            .unwrap_or_else(|| {
                meals.push((food.meal.clone(), Vec::new()));
                meals.len() - 1
            });
        let rows = &mut meals[at].1;
        let name = food.name.to_lowercase();
        match rows.iter_mut().find(|r| r.name.to_lowercase() == name) {
            Some(row) => row.entries.push(food.clone()),
            None => rows.push(Row {
                name: food.name.clone(),
                entries: vec![food.clone()],
            }),
        }
    }
    meals.sort_by_key(|(meal, _)| MEALS.iter().position(|m| m == meal).unwrap_or(MEALS.len()));
    meals
}

/// How much of a food its entries come to: amounts of one unit added up
/// ("3×", "2 slices"), else the weights when every entry has one, else
/// each amount as it is ("1 slice + 30 g"). Entries without any amount
/// count as one each. `None` for a single entry without one.
fn total_amount(entries: &[Food]) -> Option<String> {
    let [first, rest @ ..] = entries else {
        return None;
    };
    if rest.is_empty() {
        return how_much(first);
    }
    let sum = |of: fn(&Food) -> Option<f64>| entries.iter().map(of).sum::<Option<f64>>();
    if entries.iter().all(|f| f.unit == first.unit)
        && let Some(amount) = sum(|f| f.amount)
    {
        return amount_text(Some(amount), &first.unit);
    }
    if let Some(grams) = sum(|f| f.grams) {
        // A usual portion's weight, where no amount was written.
        let about = if entries.iter().any(|f| f.amount.is_none()) {
            "about "
        } else {
            ""
        };
        return Some(format!("{about}{} g", number(grams.round())));
    }
    if entries.iter().all(|f| f.amount.is_none()) {
        let drinks = entries
            .iter()
            .filter_map(|f| f.drinks)
            .fold(0.0, |a, b| a + b);
        return Some(if drinks > 0.0 {
            format!("{} drinks", number(drinks))
        } else {
            format!("{}×", entries.len())
        });
    }
    Some(
        entries
            .iter()
            .map(|f| how_much(f).unwrap_or_else(|| "1×".to_owned()))
            .collect::<Vec<_>>()
            .join(" + "),
    )
}

/// The first kind of a food: the one its colour comes from.
pub(super) fn main_kind(food: &Food) -> &str {
    food.kinds
        .iter()
        .flatten()
        .next()
        .map_or("", String::as_str)
}

/// "Vegetables · Fish and seafood", for a tooltip.
fn kinds_text(food: &Food) -> String {
    food.kinds
        .iter()
        .flatten()
        .map(|k| food_kind_label(k))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The day of the month of a date, for a narrow axis ("7").
pub(super) fn day_number(date: &str) -> String {
    date.rsplit('-')
        .next()
        .unwrap_or(date)
        .trim_start_matches('0')
        .to_owned()
}

/// The dishes and foods to offer for what is typed so far: with nothing
/// typed the newest, otherwise those whose name holds it (a dish also by
/// its foods). Only what has been sorted, and [`AGAIN`] in all.
fn offered(query: &str, dishes: &[Dish], known: &[Food]) -> (Vec<Dish>, Vec<Food>) {
    let query = query.trim().to_lowercase();
    let holds = |name: &str| name.to_lowercase().contains(&query);
    let dishes: Vec<Dish> = dishes
        .iter()
        .filter(|d| holds(&d.name) || (!query.is_empty() && d.items.iter().any(|f| holds(&f.name))))
        .take(if query.is_empty() { 3 } else { AGAIN / 2 })
        .cloned()
        .collect();
    let foods = known
        .iter()
        .filter(|f| f.kinds.is_some() && holds(&f.name))
        .take(AGAIN - dishes.len())
        .cloned()
        .collect();
    (dishes, foods)
}

/// A food or dish to log again: a pill with its colour, name and amount.
fn again_chip(
    color: Option<&'static str>,
    name: String,
    detail: Option<String>,
    title: String,
    on_pick: impl Fn() + 'static,
) -> AnyView {
    view! {
        <button
            type="button"
            class=cn([button_class(Variant::Secondary, Size::Sm).as_str(), "h-auto min-h-9 max-w-full gap-2 rounded-pill px-3 py-1.5"])
            title=title
            on:click=move |_| on_pick()
        >
            {match color {
                Some(color) => view! { <Dot color=color /> }.into_any(),
                None => view! { <Lucide icon=Icon::Layers size=14 /> }.into_any(),
            }}
            <span class="min-w-0 truncate">{name}</span>
            {detail.map(|d| view! { <span class="shrink-0 text-xs font-normal tabular-nums opacity-70">{d}</span> })}
        </button>
    }
    .into_any()
}

/// The buttons of one entry: change it in the form, or remove it.
fn entry_buttons(
    food: &Food,
    form: Form,
    open: Opened,
    error: RwSignal<Option<String>>,
) -> impl IntoView + use<> {
    let (id, kept) = (food.id.clone(), StoredValue::new(food.clone()));
    view! {
        <span class="flex items-center gap-1">
            <Button variant=Variant::Ghost size=Size::IconSm label=format!("Change {}", food.name)
                on_click=Callback::new(move |_| {
                    form.change(&kept.get_value());
                    open.show(Section::Add);
                })>
                <Lucide icon=Icon::Pencil size=14 />
            </Button>
            <Button variant=Variant::Ghost size=Size::IconSm label=format!("Remove {}", food.name)
                on_click=Callback::new(move |_| send::<()>("move_delete_food", json!({ "id": id.clone() }), error, |()| {}))>
                <Lucide icon=Icon::Trash2 size=14 />
            </Button>
        </span>
    }
}

/// A food of a meal as one row: its colour, its name, a bar of its
/// portions against the day's largest (`most`), and how much of it in
/// all. One entry is changed and removed from the row; several open into
/// a line each (`opened` holds the open rows by `key`), with the dish
/// each was part of.
fn food_row(
    row: Row,
    key: String,
    most: f64,
    form: Form,
    open: Opened,
    error: RwSignal<Option<String>>,
    opened: RwSignal<Vec<String>>,
) -> AnyView {
    let Some(first) = row.entries.first().cloned() else {
        return ().into_any();
    };
    let count = row.entries.len();
    let waits = row.entries.iter().all(|f| f.kinds.is_none());
    let sorted = row
        .entries
        .iter()
        .find(|f| f.kinds.is_some())
        .unwrap_or(&first);
    let color = if waits {
        "var(--ds-chart-limit)"
    } else {
        kind_color(main_kind(sorted))
    };
    let (portions, kinds) = (row.portions(), kinds_text(sorted));
    // The amount, or that the entry still waits to be cut.
    let amount = total_amount(&row.entries);
    let amount_class = if amount.is_none() && waits {
        "text-xs text-fg-muted"
    } else {
        "font-medium tabular-nums"
    };
    let amount = amount.unwrap_or_else(|| {
        if waits {
            "Waiting".to_owned()
        } else {
            "–".to_owned()
        }
    });
    let is_open = {
        let key = key.clone();
        move || opened.with(|open| open.contains(&key))
    };
    let buttons = if count == 1 {
        entry_buttons(&first, form, open, error).into_any()
    } else {
        let is_open = is_open.clone();
        view! {
            <span class="flex items-center justify-end gap-1">
                <Button variant=Variant::Ghost size=Size::IconSm label=format!("The {count} entries of {}", row.name)
                    on_click=Callback::new(move |_| opened.update(|open| {
                        match open.iter().position(|k| *k == key) {
                            Some(at) => { open.remove(at); }
                            None => open.push(key.clone()),
                        }
                    }))>
                    {move || view! { <Lucide icon=if is_open() { Icon::ChevronUp } else { Icon::ChevronDown } size=16 /> }}
                </Button>
            </span>
        }.into_any()
    };
    let entries = row.entries.clone();
    view! {
        <li class=format!("{FOOD_ROW} border-t border-line py-2 text-sm")>
            <Dot color=color />
            <div class="grid min-w-0 gap-1">
                <span class="flex min-w-0 items-baseline gap-2">
                    <span class=if waits { "truncate text-fg-muted" } else { "truncate font-medium" } title=if waits { row.name.clone() } else { kinds }>
                        {row.name.clone()}
                    </span>
                    {(count > 1).then(|| view! {
                        <span class="shrink-0 text-xs text-fg-muted">{format!("{count} entries")}</span>
                    })}
                    // The product it was taken to be, to see and put right.
                    {first.product.as_ref().map(|p| view! {
                        <span class="min-w-0 flex-1 truncate text-xs text-fg-muted" title=format!("{} · {}", product_source_label(&p.source), pack_text(p))>
                            {product_label(p)}
                        </span>
                    })}
                </span>
                {(!waits).then(|| view! {
                    <div class="h-1.5 overflow-hidden rounded-pill bg-soft" role="img"
                        aria-label=format!("{} portions", number(portions))
                        title=format!("{} portions", number(portions))>
                        <div class="h-full rounded-pill"
                            style=format!("width:{:.2}%;background:{color}", share_of(portions, most) * 100.0)></div>
                    </div>
                })}
            </div>
            <span class="grid justify-items-end">
                <span class=amount_class>{amount}</span>
                {row.kcal().map(|(kcal, about)| view! {
                    <span class="text-xs tabular-nums text-fg-muted" title=kcal_title(about)>
                        {kcal_text(kcal, about)}
                    </span>
                })}
            </span>
            {buttons}
            {move || (count > 1 && is_open()).then(|| view! {
                <ul class="col-span-3 col-start-2 m-0 mt-1 grid list-none gap-0.5 p-0" aria-label=format!("The entries of {}", first.name)>
                    {entries.iter().map(|food| view! {
                        <li class="grid grid-cols-[minmax(0,1fr)_5.5rem_4.25rem] items-center gap-x-3 text-xs">
                            <span class="truncate text-fg-muted">
                                {if food.dish.is_empty() { "On its own".to_owned() } else { format!("In {}", food.dish) }}
                            </span>
                            <span class="text-right tabular-nums">{how_much(food).unwrap_or_else(|| "–".to_owned())}</span>
                            {entry_buttons(food, form, open, error)}
                        </li>
                    }).collect_view()}
                </ul>
            })}
        </li>
    }
    .into_any()
}

/// The day at a glance: its score with what earned and lost it, the
/// portions by group of kinds, and where the energy comes from. `so_far`:
/// the day is today and not over, so its score is not judged yet.
fn day_figures(d: &FoodDay, so_far: bool) -> AnyView {
    let Some(score) = d.score.clone() else {
        let why = if d.entries.is_empty() {
            "Nothing logged on this day."
        } else {
            "Nothing of this day is sorted yet."
        };
        return view! { <p class=MUTED>{why}</p> }.into_any();
    };
    let parts = score
        .parts
        .into_iter()
        .map(|p| {
            view! {
                <Meter
                    label=p.label
                    value=format!("{} of {} · {}", number(p.points), number(p.max), p.detail)
                    share=share_of(p.points, p.max)
                />
            }
        })
        .collect_view();
    let groups: Vec<(String, f64, String, String)> = FOOD_GROUPS
        .iter()
        .map(|(group, label)| {
            let portions: f64 = d
                .mix
                .iter()
                .filter(|k| food_kind_group(&k.kind) == *group)
                .map(|k| k.portions)
                .sum();
            (
                (*label).to_owned(),
                portions,
                group_color(group).to_owned(),
                number((portions * 10.0).round() / 10.0),
            )
        })
        .collect();
    let most = d.mix.iter().map(|k| k.portions).fold(0.0, f64::max);
    let kinds = d
        .mix
        .iter()
        .map(|k| {
            view! {
                <Meter
                    label=food_kind_label(&k.kind).to_owned()
                    value=number((k.portions * 10.0).round() / 10.0)
                    share=share_of(k.portions, most)
                    color=kind_color(&k.kind)
                    dot=true
                />
            }
        })
        .collect_view();
    let energy = d.shares.map(|s| {
        let part = |name: &str, percent: f64, color: &str| {
            (
                name.to_owned(),
                percent,
                color.to_owned(),
                format!("{}%", number(percent)),
            )
        };
        view! {
            <div class="grid gap-2">
                <span class=FIGURE_TITLE>"Where the energy comes from"</span>
                <ShareBar
                    label="Where the day's energy comes from"
                    parts=vec![
                        part("Protein", s.protein, group_color("protein")),
                        part("Carbohydrates", s.carbs, group_color("starches")),
                        part("Fat", s.fat, group_color("fats")),
                        part("Alcohol", s.alcohol, group_color("treats")),
                    ]
                />
            </div>
        }
    });
    let count = match d.entries.len() {
        1 => "1 food".to_owned(),
        n => format!("{n} foods"),
    };
    let drinks = (d.drinks > 0.0).then(|| format!("{} drinks", number(d.drinks)));
    view! {
        <div class="grid gap-6">
            <div class="grid items-start gap-x-8 gap-y-4 md:grid-cols-[auto_minmax(0,1fr)]">
                <div class="grid gap-3">
                    <ScoreRing score=score.score label=if so_far { "Today so far" } else { "Day score" } so_far />
                    <div class=CHIPS>
                        <Badge tone=Tone::Outline>{count}</Badge>
                        {drinks.map(|drinks| view! { <Badge tone=Tone::Outline>{drinks}</Badge> })}
                    </div>
                </div>
                <div class=METERS>{parts}</div>
            </div>
            <div class="grid gap-2">
                <span class=FIGURE_TITLE>"What the day is made of, in portions"</span>
                <ShareBar label="Portions by group of kinds" parts=groups />
            </div>
            <div class=METERS>{kinds}</div>
            {energy}
        </div>
    }
    .into_any()
}

/// The last two weeks up to the day shown: the energy and protein of each
/// day against their targets, the score of each day, the
/// portions of each group, every kind day by day, and the foods eaten most.
fn two_weeks(d: &FoodDay, met: &[DayMet]) -> AnyView {
    if !d.history.iter().any(|h| h.logged) {
        return view! { <p class=MUTED>"Log what you eat and the two weeks show here."</p> }
            .into_any();
    }
    let categories: Vec<String> = d.history.iter().map(|h| day_number(&h.date)).collect();
    let titles: Vec<String> = d.history.iter().map(|h| day_label(&h.date)).collect();
    let mut scores = Series::new(
        0,
        "score",
        "Score",
        d.history.iter().map(|h| h.score.map(f64::from)).collect(),
    );
    scores.color = "var(--ds-accent)".to_owned();
    let groups: Vec<Series> = FOOD_GROUPS
        .iter()
        .enumerate()
        .map(|(i, (group, label))| {
            let mut series = Series::new(
                i,
                group,
                label,
                d.history
                    .iter()
                    .map(|h| {
                        h.logged.then(|| {
                            h.kinds
                                .iter()
                                .zip(&h.portions)
                                .filter(|(kind, _)| food_kind_group(kind) == *group)
                                .map(|(_, portions)| *portions)
                                .sum::<f64>()
                        })
                    })
                    .collect(),
            );
            series.color = group_color(group).to_owned();
            series
        })
        .collect();
    // Every kind eaten in the two weeks, a row each, in the groups' order.
    let eaten: Vec<&str> = FOOD_KINDS
        .iter()
        .map(|(key, _, _)| *key)
        .filter(|key| d.history.iter().any(|h| h.kinds.iter().any(|k| k == key)))
        .collect();
    let heat: Vec<Vec<Option<f64>>> = eaten
        .iter()
        .map(|key| {
            d.history
                .iter()
                .map(|h| {
                    h.logged.then(|| {
                        h.kinds
                            .iter()
                            .position(|k| k == key)
                            .and_then(|at| h.portions.get(at).copied())
                            .unwrap_or(0.0)
                    })
                })
                .collect()
        })
        .collect();
    let most = d.foods.iter().map(|f| f.times).max().unwrap_or(1);
    let foods = d
        .foods
        .iter()
        .map(|f| {
            let times = format!("{}×", f.times);
            let value = match f.grams {
                Some(grams) if grams >= 1000.0 => {
                    format!("{times} · {} kg", number(grams / 1000.0))
                }
                Some(grams) => format!("{times} · {} g", number(grams.round())),
                None => times,
            };
            view! {
                <Meter
                    label=f.name.clone()
                    value=value
                    share=share_of(f64::from(f.times), f64::from(most))
                    color=kind_color(f.kinds.first().map_or("", String::as_str))
                    dot=true
                />
            }
        })
        .collect_view();
    let portions = fmt(|v| number((v * 10.0).round() / 10.0));
    view! {
        <div class="relative grid min-w-0 gap-8 overflow-x-clip">
            {super::dash::weeks_charts(d, met)}
            <div class="grid gap-1">
                <span class=FIGURE_TITLE>"Score, day by day"</span>
                <BarChart
                    categories=categories.clone()
                    titles=titles.clone()
                    series=vec![scores]
                    format=fmt(|v| number(v.round()))
                    height=180
                    y_axis_width=32
                    table=true
                    label="The day's score, the last two weeks".to_owned()
                />
            </div>
            <div class="grid gap-1">
                <span class=FIGURE_TITLE>"Portions by group, day by day"</span>
                <BarChart
                    categories=categories.clone()
                    titles=titles
                    series=groups
                    stacked=true
                    format=portions.clone()
                    height=240
                    y_axis_width=32
                    table=true
                    label="Portions of each group of kinds, the last two weeks".to_owned()
                />
            </div>
            {(!eaten.is_empty()).then(|| view! {
                <div class="grid gap-1">
                    <span class=FIGURE_TITLE>"Each kind, day by day: darker is more"</span>
                    <Heatmap
                        rows=eaten.iter().map(|key| food_kind_label(key).to_owned()).collect()
                        columns=categories
                        values=heat
                        format=fmt(|v| format!("{} portions", number((v * 10.0).round() / 10.0)))
                        label="Portions of each kind of food, the last two weeks".to_owned()
                    />
                </div>
            })}
            {(!d.foods.is_empty()).then(|| view! {
                <div class="grid gap-3">
                    <span class=FIGURE_TITLE>"What you eat most"</span>
                    <div class=METERS>{foods}</div>
                </div>
            })}
        </div>
    }
    .into_any()
}

/// The form: a new food, or the one being changed. Its fields are the
/// page's, so what is typed stays when the panel is closed.
#[component]
fn AddFood(form: Form, day: Loaded<FoodDay>, open: Opened) -> impl IntoView {
    let loaded = move || day.data.get().and_then(Result::ok);
    // What was last added, to say so.
    let added = RwSignal::new(None::<String>);
    // What a lookup found; `None` until one was asked for.
    let found = RwSignal::new(None::<Vec<Product>>);
    let looking = RwSignal::new(false);
    let look_up = move |_| {
        let query = form.name.get_untracked();
        looking.set(true);
        spawn_local(async move {
            match invoke::<Vec<Product>>("move_find_products", &json!({ "query": query })).await {
                Ok(products) => {
                    form.error.set(None);
                    found.set(Some(products));
                }
                Err(why) => form.error.set(Some(why)),
            }
            looking.set(false);
        });
    };
    let save = move |_| match form.food() {
        Ok(food) => {
            let changed = !food.id.is_empty();
            send::<Food>(
                "move_save_food",
                json!({ "food": food }),
                form.error,
                move |food| {
                    form.clear();
                    if changed {
                        // Back to the list it was opened from.
                        open.show(Section::Meals);
                    } else {
                        found.set(None);
                        added.set(Some(food.name));
                    }
                },
            );
        }
        Err(why) => form.error.set(Some(why)),
    };
    let meals = Signal::derive(|| {
        MEALS
            .iter()
            .map(|m| ((*m).to_owned(), (*m).to_owned()))
            .collect::<Vec<_>>()
    });
    let editing = move || !form.id.get().is_empty();
    view! {
        // A kept draft is a new food's: put back over the food being
        // changed, it would replace what that one says (`crate::drafts`).
        <div class="grid gap-4" data-no-draft=move || editing().then_some("")>
            <div class=FIELD_ROW>
                <Field label="Food" id="food-name" class="min-w-0 flex-[2] basis-56">
                    <input
                        id="food-name"
                        class=CONTROL
                        placeholder="Chocolate"
                        autocomplete="off"
                        prop:value=move || form.name.get()
                        on:input=move |e| form.name.set(event_target_value(&e))
                    />
                </Field>
                <Field label="Amount" id="food-amount" class="basis-28 flex-1" hint="9 g, 250 ml, 2, 1½ slices, 1/2 cup, 1 teaspoon or 1 portion. Left empty, a usual portion is taken.">
                    <Input value=form.amount id="food-amount" placeholder="9 g" />
                </Field>
                <Field label="Meal" id="food-meal" class="basis-36 flex-1">
                    <Select value=form.meal options=meals id="food-meal" />
                </Field>
                {move || editing().then(|| view! {
                    <Field label="Alcohol" id="food-drinks" class="basis-28 flex-1" hint="In standard drinks of about 10 g of alcohol: a small beer, a small glass of wine or a shot is one.">
                        <Input value=form.drinks id="food-drinks" kind="number" min="0" step="any" placeholder="None" />
                    </Field>
                })}
            </div>
            {move || editing().then(|| view! {
                <div class="grid gap-1.5">
                    <span class="text-sm font-medium">"Kinds of food"</span>
                    <div class=CHIPS role="group" aria-label="Kinds of food in this entry">
                        {FOOD_KINDS.iter().map(|(key, label, _)| {
                            let on = move || form.kinds.with(|k| k.iter().flatten().any(|k| k == key));
                            view! {
                                <button
                                    type="button"
                                    aria-pressed=move || on().to_string()
                                    class=move || step_class(if on() { StepState::Current } else { StepState::Upcoming })
                                    on:click=move |_| {
                                        form.kinds_touched.set(true);
                                        form.kinds.update(|kinds| {
                                            let kinds = kinds.get_or_insert_default();
                                            if kinds.iter().any(|k| k == key) {
                                                kinds.retain(|k| k != key);
                                            } else {
                                                kinds.push((*key).to_owned());
                                            }
                                        });
                                    }
                                >
                                    {*label}
                                </button>
                            }
                        }).collect_view()}
                    </div>
                    <span class=HINT>"Put right what was sorted wrong; the same food is sorted your way from then on."</span>
                </div>
            })}
            {move || form.product.get().map(|product| view! {
                <div class="flex items-center gap-3 rounded-lg bg-soft px-3 py-2 text-sm">
                    <Lucide icon=Icon::Search size=14 />
                    <div class="grid min-w-0 flex-1">
                        <span class="truncate font-medium">{product.name.clone()}</span>
                        <span class="truncate text-xs text-fg-muted">
                            {format!("{} · {}", product_source_label(&product.source), pack_text(&product))}
                        </span>
                    </div>
                    <Button variant=Variant::Ghost size=Size::IconSm label="Not this product"
                        on_click=Callback::new(move |_| form.product.set(None))>
                        <Lucide icon=Icon::X size=14 />
                    </Button>
                </div>
            })}
            <div class=ACTIONS>
                <Button on_click=Callback::new(save)>
                    {move || if editing() { "Save changes" } else { "Add" }}
                </Button>
                <Button variant=Variant::Secondary disabled=looking on_click=Callback::new(look_up)>
                    <Lucide icon=Icon::Search size=14 />
                    {move || if looking.get() { "Looking…" } else { "Look it up" }}
                </Button>
                {move || editing().then(|| view! {
                    <Button variant=Variant::Ghost on_click=Callback::new(move |_| {
                        form.clear();
                        open.show(Section::Meals);
                    })>"Cancel"</Button>
                })}
            </div>
            {move || added.get().map(|name| view! {
                <p role="status" class="flex min-w-0 items-center gap-1.5 text-sm text-positive-fg">
                    <Lucide icon=Icon::Check size=14 />
                    <span class="truncate">{format!("Added: {name}")}</span>
                </p>
            })}
            <Refusal error=form.error />
            {move || found.get().map(|products| {
                let none = products.is_empty();
                let rows = products.into_iter().map(|product| {
                    let (name, detail) = (product.name.clone(), pack_text(&product));
                    view! {
                        <li>
                            <button
                                type="button"
                                class="grid w-full gap-0.5 rounded-lg px-3 py-2 text-left text-sm hover:bg-soft"
                                on:click=move |_| {
                                    form.pick(product.clone());
                                    found.set(None);
                                }
                            >
                                <span class="truncate font-medium">{name}</span>
                                <span class="truncate text-xs tabular-nums text-fg-muted">{detail}</span>
                            </button>
                        </li>
                    }
                }).collect_view();
                view! {
                    <div class="grid gap-2 border-t border-line pt-4">
                        <span class=HINT>
                            {if none {
                                "Nothing found for that among the products sold in the Netherlands. A shorter name, or the brand, may find it."
                            } else {
                                "Pick what it is. NEVO is the Dutch table's figure for the food in general. Open Food Facts (ODbL) is one pack, typed in by its users: check its figures against yours."
                            }}
                        </span>
                        <ul class="m-0 grid list-none gap-0.5 p-0" aria-label="Products found">{rows}</ul>
                    </div>
                }
            })}
            {move || {
                if editing() || found.with(Option::is_some) {
                    return None;
                }
                let d = loaded()?;
                let (dishes, foods) = offered(&form.name.get(), &d.dishes, &d.known);
                if dishes.is_empty() && foods.is_empty() {
                    return None;
                }
                let dishes = dishes.into_iter().map(|dish| {
                    let title = dish.items.iter().map(|f| match how_much(f) {
                        Some(amount) => format!("{} {amount}", f.name),
                        None => f.name.clone(),
                    }).collect::<Vec<_>>().join(", ");
                    let name = dish.name.clone();
                    again_chip(None, dish.name, Some(format!("{} foods", dish.items.len())), title, move || {
                        send::<u32>(
                            "move_log_dish",
                            json!({ "name": name.clone(), "date": form.date.get_untracked(), "meal": form.meal.get_untracked() }),
                            form.error,
                            {
                                let name = name.clone();
                                move |_| {
                                    form.name.set(String::new());
                                    added.set(Some(name));
                                }
                            },
                        );
                    })
                }).collect_view();
                let foods = foods.into_iter().map(|food| {
                    let (color, detail, title) = (kind_color(main_kind(&food)), how_much(&food), kinds_text(&food));
                    again_chip(Some(color), food.name.clone(), detail, title, move || {
                        let entry = Food {
                            id: String::new(),
                            date: form.date.get_untracked(),
                            meal: form.meal.get_untracked(),
                            dish: String::new(),
                            ..food.clone()
                        };
                        send::<Food>("move_save_food", json!({ "food": entry }), form.error, move |food: Food| {
                            form.name.set(String::new());
                            added.set(Some(food.name));
                        });
                    })
                }).collect_view();
                Some(view! {
                    <div class="grid gap-2 border-t border-line pt-4">
                        <span class=HINT>"Again, as last time. Type to find any food you logged before."</span>
                        <div class=CHIPS role="group" aria-label="Food to log again">{dishes}{foods}</div>
                    </div>
                })
            }}
        </div>
    }
}

/// The day's foods, each meal under its name, and what still waits to be
/// cut into foods.
#[component]
fn MealList(form: Form, day: Loaded<FoodDay>, open: Opened) -> impl IntoView {
    let loaded = move || day.data.get().and_then(Result::ok);
    let list_error = RwSignal::new(None::<String>);
    // The foods of the list that are open to their entries.
    let opened = RwSignal::new(Vec::<String>::new());
    let sorting = RwSignal::new(false);
    // Sorting ends with a fresh day or a refusal.
    Effect::new(move |_| {
        day.data.track();
        list_error.track();
        sorting.set(false);
    });
    view! {
        <div>
            {move || {
                let entries = loaded().map(|d| d.entries).unwrap_or_default();
                if entries.is_empty() {
                    return view! { <p class=MUTED>"Nothing logged on this day."</p> }.into_any();
                }
                let meals = day_rows(&entries);
                let most = meals.iter().flat_map(|(_, rows)| rows).map(Row::portions).fold(1.0, f64::max);
                meals.into_iter().map(|(meal, rows)| {
                    let rows = rows.into_iter().map(|row| {
                        let key = format!("{meal}\u{1f}{}", row.name.to_lowercase());
                        food_row(row, key, most, form, open, list_error, opened)
                    }).collect_view();
                    view! {
                        <section class="mt-4 first:mt-0">
                            <div class=format!("{FOOD_ROW} {FIGURE_TITLE}")>
                                <h3 class="col-span-2 m-0 text-inherit">{if meal.is_empty() { "Other".to_owned() } else { meal }}</h3>
                                <span class="text-right">"Amount"</span>
                                <span aria-hidden="true"></span>
                            </div>
                            <ul class="m-0 mt-1 list-none p-0">{rows}</ul>
                        </section>
                    }
                }).collect_view().into_any()
            }}
            {move || {
                let waiting = loaded().map_or(0, |d| d.unsorted);
                (waiting > 0).then(|| view! {
                    <div class=format!("{ACTIONS} mt-4 border-t border-line pt-4")>
                        <span class=HINT>
                            {if waiting == 1 { "1 entry waits to be cut into foods.".to_owned() } else { format!("{waiting} entries wait to be cut into foods.") }}
                        </span>
                        <Button variant=Variant::Secondary size=Size::Sm disabled=sorting on_click=Callback::new(move |_| {
                            sorting.set(true);
                            send::<u32>("move_sort_foods", json!({}), list_error, |_| {});
                        })>
                            {move || if sorting.get() { "Cutting…" } else { "Cut them now" }}
                        </Button>
                    </div>
                })
            }}
            <Refusal error=list_error />
        </div>
    }
}

/// The panels of Food & drink. They show the day picked at the top of the page
/// and open its sections, so they stay on it.
pub const PANELS: &[PanelDef] = &[
    PanelDef {
        id: "food.nutrients",
        title: "Energy and nutrients",
        page: "food",
        movable: false,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || rings_panel().into_any(),
        summary: None,
        shown: None,
    },
    PanelDef {
        id: "food.sections",
        title: "The day's sections",
        page: "food",
        movable: false,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || sections_panel().into_any(),
        summary: None,
        shown: None,
    },
];

/// What the page's panels share.
#[derive(Clone, Copy)]
struct FoodPanels {
    day: Loaded<FoodDay>,
    next: Loaded<NextMeal>,
    pace: Loaded<DayPace>,
    nutrition: Loaded<Nutrition>,
    met: Signal<Vec<DayMet>>,
    /// The day is not over yet.
    so_far: Signal<bool>,
    open: Opened,
}

fn rings_panel() -> impl IntoView {
    let FoodPanels {
        day,
        nutrition,
        met,
        open,
        ..
    } = expect_context();
    move || {
        let Some(Ok(d)) = day.data.get() else {
            return view! { <Skeleton class="h-56 rounded-xl" /> }.into_any();
        };
        let gives = d.history.last().and_then(|h| h.gives);
        let goal = nutrition.data.get().and_then(Result::ok);
        let no_targets = goal.filter(|n| n.energy.is_none()).map(|n| view! {
            <p class=HINT>{format!("Targets for the rings show once there is {}: see For your goal.", n.missing.join(", "))}</p>
        });
        view! {
            <div class=SECTION_GRID>
                <NutrientPanel open met=met.get() gives entries=d.entries />
                {no_targets}
            </div>
        }
        .into_any()
    }
}

fn sections_panel() -> impl IntoView {
    let app = state();
    let FoodPanels {
        day,
        next,
        pace,
        nutrition,
        so_far,
        open,
        ..
    } = expect_context();
    move || {
        let Some(Ok(d)) = day.data.get() else {
            return view! { <Skeleton class="h-40 rounded-xl" /> }.into_any();
        };
        let meals = day_rows(&d.entries)
            .into_iter()
            .map(|(meal, rows)| (meal, rows.into_iter().flat_map(|r| r.entries).collect()))
            .collect();
        let is_today = d.date == app.today.get_value();
        let next = next
            .data
            .get()
            .and_then(Result::ok)
            .filter(|n| is_today && n.date == d.date);
        let pace = pace.data.get().and_then(Result::ok);
        let goal = nutrition.data.get().and_then(Result::ok);
        view! { <Tiles open day=d meals next pace goal so_far=so_far.get() /> }.into_any()
    }
}

#[component]
pub fn FoodPage() -> impl IntoView {
    let app = state();
    let date = RwSignal::new(app.today.get_value());
    let form = Form::new(meal_at(super::js::local_hour()), date.get_untracked());
    let day = load::<FoodDay, _>("move_food_day", move || {
        app.revision.track();
        json!({ "date": date.get() })
    });
    let loaded = move || day.data.get().and_then(Result::ok);
    // What comes next today, by the clock and the owner's own habits.
    let next = load::<NextMeal, _>("move_next_meal", move || {
        app.revision.track();
        json!({ "date": date.get(), "hour": super::js::local_hour() })
    });
    // On opening today, a new entry goes under that meal, unless the owner
    // chose one themself first. Only once: the foods of one meal are often
    // logged one after another, and the second is not a snack.
    let guessed = StoredValue::new(Some(form.meal.get_untracked()));
    Effect::new(move |_| {
        let Some(Ok(next)) = next.data.get() else {
            return;
        };
        if next.date == app.today.get_value()
            && form.id.get_untracked().is_empty()
            && guessed.get_value() == Some(form.meal.get_untracked())
        {
            form.meal.set(next.meal);
        }
        guessed.set_value(None);
    });
    let pace = load_pace(date);
    let nutrition = load::<Nutrition, _>("move_nutrition", move || {
        app.revision.track();
        json!({ "date": date.get() })
    });
    let met = Signal::derive(move || {
        pace.data
            .get()
            .and_then(Result::ok)
            .map(|p| p.met)
            .unwrap_or_default()
    });
    let is_today = move || date.get() == app.today.get_value();
    // Today counts as a whole day from the evening on.
    let so_far = move || is_today() && super::js::local_hour() < DAY_OVER_HOUR;
    let open = Opened::new();
    provide_context(FoodPanels {
        day,
        next,
        pace,
        nutrition,
        met,
        so_far: Signal::derive(so_far),
        open,
    });
    let close = Callback::new(move |()| {
        // A change left half done is not the next food's.
        if !form.id.get_untracked().is_empty() {
            form.clear();
        }
        open.side.set(None);
    });
    let is_open = Memo::new(move |_| open.side.with(Option::is_some));
    let side_title = Signal::derive(move || match open.side.get() {
        Some(Section::Add) if form.id.with(|id| !id.is_empty()) => "Change the food".to_owned(),
        Some(section) => section.title().to_owned(),
        None => String::new(),
    });
    // The page may show another day meanwhile: the panel says which is its own.
    let side_about = Signal::derive(move || {
        let section = open.side.get()?;
        let day = match section {
            Section::Add => form.date.get(),
            _ => date.get(),
        };
        Some(format!("{}. {}", day_label(&day), section.about()))
    });
    let panel = move || {
        is_open.get().then(|| {
            view! {
                <SidePanel title=side_title description=side_about on_close=close>
                    {move || match open.side.get() {
                        Some(Section::Add) => view! { <AddFood form day open /> }.into_any(),
                        Some(_) => view! { <MealList form day open /> }.into_any(),
                        None => ().into_any(),
                    }}
                </SidePanel>
            }
        })
    };
    let close_popup = Callback::new(move |()| open.over.set(None));
    // Only the section itself rebuilds the popup: fresh figures change it
    // from inside, and what is scrolled to stays.
    let popup = move || {
        let section = open.over.get()?;
        let body = match section {
            // These open beside the page.
            Section::Add | Section::Meals => return None,
            Section::Nutrients => {
                view! { <NutrientDetail day=Signal::derive(loaded) met /> }.into_any()
            }
            Section::Next => view! { <super::next::WhatNext date next /> }.into_any(),
            Section::Pace => (move || match pace.data.get() {
                Some(Ok(p)) => pace_view(DayPace {
                    met: Vec::new(),
                    ..p
                }),
                Some(Err(why)) => view! { <p class=MUTED>{why}</p> }.into_any(),
                None => view! { <Skeleton class="h-24 rounded-xl" /> }.into_any(),
            })
            .into_any(),
            Section::Score => (move || loaded().map(|d| day_figures(&d, so_far()))).into_any(),
            Section::Goal => view! { <ForYourGoal nutrition /> }.into_any(),
            Section::Weeks => (move || loaded().map(|d| two_weeks(&d, &met.get()))).into_any(),
        };
        let wide = match section {
            Section::Nutrients | Section::Next => "w-[min(94vw,44rem)] p-4 sm:p-6",
            _ => "w-[min(94vw,60rem)] p-4 sm:p-6",
        };
        Some(view! {
            <Popup title=section.title() description=section.about() class=wide on_close=close_popup>
                <div class="min-w-0">{body}</div>
            </Popup>
        })
    };
    view! {
        <div class="flex flex-wrap items-center justify-between gap-3">
            <h2 class="mr-auto text-xl font-semibold">
                {move || if is_today() { format!("Today, {}", day_label(&date.get())) } else { day_label(&date.get()) }}
            </h2>
            // On a phone "Add food" stands beside the day, above its arrows.
            <div class=format!("{ACTIONS} order-last sm:order-none")>
                <Button variant=Variant::Secondary size=Size::IconSm label="The day before"
                    on_click=Callback::new(move |_| date.update(|d| *d = shift_day(d, -1)))>
                    <Lucide icon=Icon::ChevronLeft size=16 />
                </Button>
                <Input value=date kind="date" label="Day" class="w-40" />
                <Button variant=Variant::Secondary size=Size::IconSm label="The day after"
                    on_click=Callback::new(move |_| date.update(|d| *d = shift_day(d, 1)))>
                    <Lucide icon=Icon::ChevronRight size=16 />
                </Button>
            </div>
            <Button on_click=Callback::new(move |_| {
                form.start(date.get_untracked());
                open.show(Section::Add);
            })>
                <Lucide icon=Icon::Plus size=16 />
                "Add food"
            </Button>
        </div>
        {super::panels_of(Tab::Food, day)}
        {move || {
            let credits = loaded().map(|d| d.credits).unwrap_or_default();
            (!credits.is_empty()).then(|| view! {
                <footer class="grid gap-0.5 text-xs text-fg-muted" aria-label="Sources of the food figures">
                    {credits.into_iter().map(|credit| view! { <p class="m-0">{credit}</p> }).collect_view()}
                </footer>
            })
        }}
        {popup}
        {panel}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn food(name: &str, kinds: Option<&[&str]>) -> Food {
        Food {
            name: name.into(),
            kinds: kinds.map(|k| k.iter().map(|k| (*k).to_owned()).collect()),
            ..Food::default()
        }
    }

    #[test]
    fn a_pack_reads_as_its_brand_figures_and_portion() {
        let product = Product {
            brand: "Albert Heijn".into(),
            kcal: Some(643.4),
            protein: Some(23.0),
            serving_g: Some(15.0),
            ..Product::default()
        };
        assert_eq!(
            pack_text(&product),
            "Albert Heijn · 643 kcal and 23 g protein in 100 g · a portion is 15 g"
        );
        assert_eq!(
            pack_text(&Product {
                brand: "Chef Select".into(),
                pack_g: Some(400.0),
                ..Product::default()
            }),
            "Chef Select · the pack is 400 g"
        );
        assert_eq!(
            pack_text(&Product {
                kcal: Some(62.0),
                ..Product::default()
            }),
            "62 kcal in 100 g"
        );
        assert_eq!(pack_text(&Product::default()), "");
        let named = |brand: &str, name: &str| Product {
            brand: brand.into(),
            name: name.into(),
            ..Product::default()
        };
        assert_eq!(
            product_label(&named("Arla", "Skyr naturel")),
            "Arla Skyr naturel"
        );
        assert_eq!(product_label(&named("AH", "AH Pindakaas")), "AH Pindakaas");
        assert_eq!(product_label(&named("", "Skyr")), "Skyr");
        let web = |site: &str| Product {
            source: "web".into(),
            ..named(site, "Maaltijdsalade mozzarella")
        };
        assert_eq!(
            product_label(&web("lidl.nl")),
            "Maaltijdsalade mozzarella, from lidl.nl"
        );
        assert_eq!(
            product_label(&web("")),
            "Maaltijdsalade mozzarella, an estimate"
        );
    }

    #[test]
    fn typing_finds_what_was_logged_before() {
        let known: Vec<Food> = (0..12)
            .map(|i| food(&format!("Food {i}"), Some(&["fruit"])))
            .chain([
                food("Dark chocolate", Some(&["sweets"])),
                food("a line that still waits, with chocolate", None),
            ])
            .collect();
        let dishes = vec![Dish {
            name: "Oats with banana".into(),
            items: vec![
                food("Oats", Some(&["whole_grains"])),
                food("Banana", Some(&["fruit"])),
            ],
        }];
        // Nothing typed: the newest, and never more than fit.
        let (d, f) = offered("", &dishes, &known);
        assert_eq!((d.len(), f.len()), (1, AGAIN - 1));
        assert_eq!(f[0].name, "Food 0");
        // Typed: whatever holds it, however far back; not what still waits.
        let (d, f) = offered(" CHOC ", &dishes, &known);
        assert!(d.is_empty());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].name, "Dark chocolate");
        // A dish is found by a food in it.
        let (d, f) = offered("banana", &dishes, &known);
        assert_eq!((d.len(), f.len()), (1, 0));
        assert!(offered("nothing like it", &dishes, &known).0.is_empty());
    }

    #[test]
    fn a_food_logged_twice_in_a_meal_is_one_row() {
        let eaten =
            |meal: &str, name: &str, amount: Option<(f64, &str)>, grams: Option<f64>| Food {
                meal: meal.into(),
                amount: amount.map(|(amount, _)| amount),
                unit: amount.map(|(_, unit)| unit.to_owned()).unwrap_or_default(),
                grams,
                portions: 1.0,
                ..food(name, Some(&["fruit"]))
            };
        let day = [
            eaten("Snack", "Mandarin", Some((1.0, "piece")), Some(80.0)),
            eaten("Lunch", "Dark bread", Some((1.0, "slice")), Some(35.0)),
            eaten("Lunch", "Cheese", None, None),
            eaten("Snack", "mandarin", Some((2.0, "piece")), Some(160.0)),
            eaten("Lunch", "Dark bread", Some((1.0, "slice")), Some(35.0)),
            eaten("Lunch", "Cheese", None, None),
            eaten("Lunch", "Cheese", None, None),
            eaten("Breakfast", "Oats", Some((60.0, "g")), Some(60.0)),
            eaten("Late", "Tea", None, None),
        ];
        let meals = day_rows(&day);
        // The day's order, whatever was logged first.
        let names: Vec<&str> = meals.iter().map(|(meal, _)| meal.as_str()).collect();
        assert_eq!(names, ["Breakfast", "Lunch", "Snack", "Late"]);
        let lunch = &meals[1].1;
        assert_eq!(lunch.len(), 2);
        assert_eq!(
            (lunch[0].name.as_str(), lunch[0].entries.len()),
            ("Dark bread", 2)
        );
        assert_eq!(total_amount(&lunch[0].entries).as_deref(), Some("2 slices"));
        assert_eq!(total_amount(&lunch[1].entries).as_deref(), Some("3×"));
        assert_eq!(lunch[1].portions(), 3.0);
        let snack = &meals[2].1;
        assert_eq!(snack.len(), 1);
        assert_eq!(total_amount(&snack[0].entries).as_deref(), Some("3×"));
        // One entry reads as it did.
        assert_eq!(
            total_amount(&meals[0].1[0].entries).as_deref(),
            Some("60 g")
        );
        assert_eq!(total_amount(&meals[3].1[0].entries), None);
        // Different units: the weights when all have one, else each.
        let mixed = [
            eaten("Lunch", "Cheese", Some((1.0, "slice")), Some(20.0)),
            eaten("Lunch", "Cheese", Some((30.0, "g")), Some(30.0)),
        ];
        assert_eq!(total_amount(&mixed).as_deref(), Some("50 g"));
        let loose = [
            eaten("Lunch", "Cheese", Some((1.0, "slice")), None),
            eaten("Lunch", "Cheese", None, None),
            eaten("Lunch", "Cheese", Some((30.0, "g")), Some(30.0)),
        ];
        assert_eq!(total_amount(&loose).as_deref(), Some("1 slice + 1× + 30 g"));
        // Kilocalories only when every entry has them.
        let mut packed = Row {
            name: "Cheese".into(),
            entries: mixed.to_vec(),
        };
        packed.entries[0].kcal = Some(70.0);
        assert_eq!(packed.kcal(), None);
        packed.entries[1].kcal = Some(105.0);
        assert_eq!(packed.kcal(), Some((175.0, false)));
        // One of them by its kinds: the sum is an estimate.
        packed.entries[1].kcal = None;
        packed.entries[1].kcal_about = Some(110.0);
        assert_eq!(packed.kcal(), Some((180.0, true)));
        assert_eq!(kcal_text(180.0, true), "about 180 kcal");
        assert_eq!(kcal_text(175.0, false), "175 kcal");
    }

    #[test]
    fn a_food_reads_by_its_amount() {
        let mut chocolate = food("Chocolate", Some(&["sweets"]));
        chocolate.amount = Some(9.0);
        chocolate.unit = "g".into();
        assert_eq!(how_much(&chocolate).as_deref(), Some("9 g"));
        let mut beer = food("Beer", Some(&["alcohol"]));
        beer.drinks = Some(2.0);
        assert_eq!(how_much(&beer).as_deref(), Some("2 drinks"));
        let mut soup = food("Soup", Some(&["vegetables"]));
        assert_eq!(how_much(&soup), None);
        // Nothing written: what a usual portion weighs, and that it is one.
        soup.grams = Some(300.0);
        assert_eq!(how_much(&soup).as_deref(), Some("about 300 g"));
        assert_eq!(
            total_amount(&[soup.clone(), soup]).as_deref(),
            Some("about 600 g")
        );
        assert_eq!(main_kind(&chocolate), "sweets");
        assert_eq!(main_kind(&food("Typed", None)), "");
        assert_eq!(day_number("2026-12-07"), "7");
        assert_eq!(day_number("2026-11-24"), "24");
        assert_eq!(
            (meal_at(8), meal_at(12), meal_at(19), meal_at(23)),
            ("Breakfast", "Lunch", "Dinner", "Snack")
        );
    }
}
