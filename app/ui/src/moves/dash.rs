//! Move → Food & drink, the page itself: the day's energy and nutrients
//! as rings, and a tile for each section with its figure on it. A tile
//! opens its section over the page ([`Section`]), so nothing has to be
//! scrolled to. The figures are the server's; this only draws them.

use leptos::prelude::*;
use move_types::{DayGives, DayMet, DayPace, Food, FoodDay, NextMeal, Nutrition, number};

use super::viz::{Dot, FIGURE_TITLE, ScoreRing, group_color, share_of};
use crate::ds::charts::{BarChart, Line, Series, fmt};
use crate::ds::patterns::{HINT, MUTED};
use crate::ds::{Help, Icon, Lucide, SegmentedControl};

/// What opens over the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Add,
    Meals,
    Nutrients,
    Next,
    Pace,
    Score,
    Goal,
    Weeks,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Self::Add => "Add food or a drink",
            Self::Meals => "Eaten and drunk",
            Self::Nutrients => "Energy and nutrients",
            Self::Next => "What to have next",
            Self::Pace => "How the day is going",
            Self::Score => "The day's score",
            Self::Goal => "For your goal",
            Self::Weeks => "The last two weeks",
        }
    }

    /// What it holds, under its title.
    pub fn about(self) -> &'static str {
        match self {
            Self::Add => {
                "One food with its amount, or a whole line: \"two slices of bread with cheese and a coffee\" is cut into a food each. A dish you describe, like a sandwich, is weighed by usual portions."
            }
            Self::Meals => "Each food once a meal, with all of it added up.",
            Self::Nutrients => {
                "What the day gave against your targets, and the foods it came from."
            }
            Self::Next => {
                "The next meal by the clock and your own habits, and what the day still asks for."
            }
            Self::Pace => "The day against a usual day of yours, and what to skip, add or swap.",
            Self::Score => {
                "What earned and lost it, the portions of each kind of food, and where the energy comes from."
            }
            Self::Goal => {
                "The last two weeks as a score, and each nutrient and kind of food against what you need."
            }
            Self::Weeks => {
                "Up to the day shown. A portion is a standard serving of a kind: a food with a weight counts by it, anything else as one."
            }
        }
    }
}

/// What is open of the page: a section to change something in beside it, one
/// to look at over it. Looking at one leaves what is typed in the other.
#[derive(Clone, Copy)]
pub struct Opened {
    pub side: RwSignal<Option<Section>>,
    pub over: RwSignal<Option<Section>>,
}

impl Opened {
    pub fn new() -> Self {
        Self {
            side: RwSignal::new(None),
            over: RwSignal::new(None),
        }
    }

    pub fn show(self, section: Section) {
        match section {
            Section::Add | Section::Meals => self.side.set(Some(section)),
            _ => self.over.set(Some(section)),
        }
    }
}

/// The energy and the nutrients, in the order shown: key, label, unit, and
/// whether more than the aim is as good as the aim.
pub const NUTRIENTS: [(&str, &str, &str, bool); 5] = [
    ("energy", "Energy", "kcal", false),
    ("protein", "Protein", "g", true),
    ("carbs", "Carbs", "g", false),
    ("fat", "Fat", "g", false),
    ("fibre", "Fibre", "g", true),
];

/// A nutrient's colour, the one its foods' group has elsewhere.
fn nutrient_color(key: &str) -> &'static str {
    match key {
        "protein" => group_color("protein"),
        "carbs" => group_color("starches"),
        "fat" => group_color("fats"),
        "fibre" => group_color("plants"),
        _ => "var(--ds-accent)",
    }
}

fn figure(gives: &DayGives, key: &str) -> f64 {
    match key {
        "energy" => gives.kcal,
        "protein" => gives.protein,
        "carbs" => gives.carbs,
        "fat" => gives.fat,
        "fibre" => gives.fibre,
        _ => 0.0,
    }
}

/// How far `eaten` is from `aim`, in words: "126 g left", "met", "20 g
/// over"; and whether it is over where over is not meant.
fn standing(eaten: f64, aim: f64, unit: &str, more_is_fine: bool) -> (String, bool) {
    let by = (aim - eaten).round();
    if by > 0.0 {
        (format!("{} {unit} left", number(by)), false)
    } else if more_is_fine || -by <= aim * 0.05 {
        ("Met".to_owned(), false)
    } else {
        (format!("{} {unit} over", number(-by)), true)
    }
}

/// A ring filled by how much of an aim is met, the figure inside it.
#[component]
fn Ring(
    share: f64,
    color: &'static str,
    /// The ring's size, as classes.
    size: &'static str,
    #[prop(default = 10)] stroke: u32,
    children: Children,
) -> impl IntoView {
    let around = 2.0 * std::f64::consts::PI * 43.0;
    let drawn = around * share.clamp(0.0, 1.0);
    view! {
        <span class=format!("relative block shrink-0 {size}")>
            <svg viewBox="0 0 100 100" class="size-full -rotate-90" aria-hidden="true">
                <circle cx="50" cy="50" r="43" fill="none" stroke-width=stroke class="stroke-soft"></circle>
                {(drawn > 0.0).then(|| view! {
                    <circle
                        cx="50" cy="50" r="43" fill="none" stroke-width=stroke stroke-linecap="round"
                        stroke-dasharray=format!("{drawn:.2} {around:.2}")
                        style=format!("stroke:{color}")
                    ></circle>
                })}
            </svg>
            <span class="absolute inset-0 grid place-content-center text-center">{children()}</span>
        </span>
    }
}

/// One nutrient as it is drawn: what was had, and the aim when known.
struct Had {
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    eaten: f64,
    aim: Option<f64>,
    more_is_fine: bool,
}

/// The day's energy and nutrients: against their targets when those can
/// be worked out (`met`), else as they are (`gives`).
fn had(met: &[DayMet], gives: Option<DayGives>) -> Vec<Had> {
    NUTRIENTS
        .iter()
        .map(|&(key, label, unit, more_is_fine)| {
            let target = met.iter().find(|m| m.key == key);
            Had {
                key,
                label,
                unit,
                eaten: target.map_or_else(|| gives.map_or(0.0, |g| figure(&g, key)), |m| m.eaten),
                aim: target.map(|m| m.aim).filter(|aim| *aim > 0.0),
                more_is_fine,
            }
        })
        .collect()
}

/// The energy as a large ring with what is left of it, the nutrients as a
/// smaller ring each: in one row where there is room for it (a popup is
/// narrower than the window), else the energy above the rest.
pub fn rings(met: &[DayMet], gives: Option<DayGives>) -> AnyView {
    let each = had(met, gives).into_iter().map(|n| {
        let (words, over) = match n.aim {
            Some(aim) => standing(n.eaten, aim, n.unit, n.more_is_fine),
            None => ("No target yet".to_owned(), false),
        };
        let of = n.aim.map(|aim| format!("of {} {}", number(aim), n.unit));
        let color = if over { "var(--ds-over)" } else { nutrient_color(n.key) };
        let share = n.aim.map_or(0.0, |aim| share_of(n.eaten, aim));
        let words_class = if over { "font-semibold text-over-fg" } else { "font-medium text-fg" };
        let spoken = format!(
            "{}: about {} {} {}, {words}",
            n.label, number(n.eaten), n.unit, of.clone().unwrap_or_default()
        );
        if n.key == "energy" {
            view! {
                <span class="col-span-4 flex items-center gap-5 @3xl:col-span-1" role="img" aria-label=spoken>
                    <Ring share color size="size-32 @3xl:size-40" stroke=9>
                        <strong class="text-2xl font-semibold leading-none tracking-tight tabular-nums @3xl:text-3xl">{number(n.eaten)}</strong>
                        <span class="mt-1 text-xs tabular-nums text-fg-muted">{of.unwrap_or_else(|| "kcal".to_owned())}</span>
                    </Ring>
                    <span class="grid gap-1 @3xl:hidden">
                        <span class=FIGURE_TITLE>{n.label}</span>
                        <span class=format!("text-lg tabular-nums {words_class}")>{words.clone()}</span>
                    </span>
                    <span class="hidden gap-1 @3xl:grid">
                        <span class=FIGURE_TITLE>{n.label}</span>
                        <span class=format!("text-xl tabular-nums {words_class}")>{words}</span>
                    </span>
                </span>
            }.into_any()
        } else {
            view! {
                <span class="grid min-w-0 justify-items-center gap-1.5 text-center" role="img" aria-label=spoken>
                    <Ring share color size="size-[4.5rem] @3xl:size-24">
                        <strong class="text-base font-semibold leading-none tabular-nums @3xl:text-xl">{number(n.eaten)}</strong>
                        <span class="mt-0.5 text-[0.625rem] leading-none tabular-nums text-fg-muted @3xl:text-xs">{of.unwrap_or_else(|| n.unit.to_owned())}</span>
                    </Ring>
                    <span class="text-sm font-semibold">{n.label}</span>
                    <span class=format!("text-xs tabular-nums {words_class}")>{words}</span>
                </span>
            }.into_any()
        }
    }).collect_view();
    view! {
        <span class="@container block"><span class="grid grid-cols-4 items-center gap-x-3 gap-y-5 @3xl:grid-cols-[minmax(17rem,1.6fr)_repeat(4,minmax(0,1fr))] @3xl:gap-x-6">{each}</span></span>
    }
    .into_any()
}

/// How much of the day's energy stands on a pack or the food table at a
/// written amount, the rest being estimates; `None` without any energy.
fn sure_share(entries: &[Food]) -> Option<f64> {
    let known = |f: &Food| {
        f.kcal
            .filter(|_| f.product.as_ref().is_some_and(|p| p.source != "web"))
    };
    let all: f64 = entries.iter().filter_map(|f| f.kcal.or(f.kcal_about)).sum();
    (all > 0.0).then(|| entries.iter().filter_map(known).sum::<f64>() / all)
}

fn sure_words(entries: &[Food]) -> Option<String> {
    let percent = (sure_share(entries)? * 100.0).round();
    Some(format!(
        "{}% of the energy is by a pack or the Dutch food table at the amount you wrote; the rest is an estimate.",
        number(percent)
    ))
}

/// A section's tile: its name, its figure, and the whole of it a button.
#[component]
fn Tile(section: Section, open: Opened, children: Children) -> impl IntoView {
    view! {
        <button
            type="button"
            aria-haspopup="dialog"
            class="glass-card group flex min-h-40 min-w-0 cursor-pointer flex-col gap-3 rounded-xl border border-border bg-card-strong p-4 text-left text-sm shadow-xs transition hover:-translate-y-0.5 hover:border-accent hover:shadow-pop focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring motion-reduce:transform-none sm:p-5"
            on:click=move |_| open.show(section)
        >
            <span class="flex w-full items-center justify-between gap-3">
                <span class="min-w-0 truncate text-base font-semibold">{section.title()}</span>
                <span class="shrink-0 text-fg-muted transition-colors group-hover:text-accent"><Lucide icon=Icon::ArrowUpRight size=16 /></span>
            </span>
            {children()}
        </button>
    }
}

/// The panel at the top: the rings, opening what each is made of.
#[component]
pub fn NutrientPanel(
    open: Opened,
    met: Vec<DayMet>,
    gives: Option<DayGives>,
    entries: Vec<Food>,
) -> impl IntoView {
    view! {
        <div class="glass-card grid min-w-0 gap-4 rounded-xl border border-border bg-card-strong p-4 shadow-xs sm:p-6">
            <button
                type="button"
                aria-haspopup="dialog"
                aria-label="Energy and nutrients: see which foods they are from"
                class="block w-full cursor-pointer rounded-lg text-left focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-ring"
                on:click=move |_| open.show(Section::Nutrients)
            >
                {rings(&met, gives)}
            </button>
            {sure_words(&entries).map(|words| view! {
                <p class=format!("{HINT} flex items-center gap-1.5 border-t border-line pt-3")>
                    {words}
                    <Help text="A food with a product and a written amount gives what its pack or the table says for that weight. Without an amount it counts as a usual portion; restaurant dishes and home cooking are looked up on the web or added up from their parts. Writing the grams is what makes a figure surer." />
                </p>
            })}
        </div>
    }
}

/// The kilocalories of each meal, in the order given.
fn meal_kcal(meals: &[(String, Vec<Food>)]) -> Vec<(String, f64)> {
    meals
        .iter()
        .map(|(meal, foods)| {
            let name = if meal.is_empty() {
                "Other".to_owned()
            } else {
                meal.clone()
            };
            (
                name,
                foods.iter().filter_map(|f| f.kcal.or(f.kcal_about)).sum(),
            )
        })
        .collect()
}

/// The tiles under the rings. `meals` are the day's foods by meal.
#[component]
pub fn Tiles(
    open: Opened,
    day: FoodDay,
    meals: Vec<(String, Vec<Food>)>,
    /// What comes next; today only.
    next: Option<NextMeal>,
    pace: Option<DayPace>,
    goal: Option<Nutrition>,
    so_far: bool,
) -> impl IntoView {
    let by_meal = meal_kcal(&meals);
    let waiting = day.entries.iter().filter(|f| f.kinds.is_none()).count();
    let most = by_meal.iter().map(|(_, kcal)| *kcal).fold(0.0, f64::max);
    let eaten = if by_meal.is_empty() {
        view! { <span class=MUTED>"Nothing logged yet."</span> }.into_any()
    } else {
        by_meal.into_iter().map(|(meal, kcal)| view! {
            <span class="grid w-full gap-1">
                <span class="flex justify-between gap-3">
                    <span class="truncate">{meal}</span>
                    <span class="shrink-0 font-medium tabular-nums">{format!("{} kcal", number(kcal.round()))}</span>
                </span>
                <span class="block h-2 overflow-hidden rounded-pill bg-soft">
                    <span class="block h-full rounded-pill bg-accent" style=format!("width:{:.1}%", share_of(kcal, most) * 100.0)></span>
                </span>
            </span>
        }).collect_view().into_any()
    };
    let score = match &day.score {
        Some(score) => {
            // Where the most points are still to be had.
            let mut parts = score.parts.clone();
            parts.sort_by(|a, b| (b.max - b.points).total_cmp(&(a.max - a.points)));
            let lost = parts.into_iter().filter(|p| p.max - p.points >= 1.0).take(2).map(|p| view! {
                <span class="flex w-full justify-between gap-3 text-xs">
                    <span class="truncate text-fg-muted">{p.label}</span>
                    <span class="shrink-0 tabular-nums">{format!("{} of {}", number(p.points), number(p.max))}</span>
                </span>
            }).collect_view();
            view! {
                <ScoreRing score=score.score label=if so_far { "Today so far" } else { "Day score" } size=76 so_far />
                <span class="mt-auto grid w-full gap-1">{lost}</span>
            }.into_any()
        }
        None => view! { <span class=MUTED>"Shows once something is logged."</span> }.into_any(),
    };
    let next = next.map(|n| {
        let meal = match n.around {
            Some(at) => format!("{}, around {at}:00", n.meal),
            None => n.meal.clone(),
        };
        let picks = n.picks.iter().take(3).map(|p| view! {
            <span class="flex w-full justify-between gap-3">
                <span class="truncate">{p.food.name.clone()}</span>
                <span class="shrink-0 tabular-nums text-fg-muted">{format!("{} kcal", number(p.gives.kcal))}</span>
            </span>
        }).collect_view();
        view! {
            <Tile section=Section::Next open>
                <span class="text-lg font-semibold">{meal}</span>
                <span class="grid w-full gap-1.5">{picks}</span>
            </Tile>
        }
    });
    let target = pace
        .as_ref()
        .and_then(|p| p.met.iter().find(|m| m.key == "energy"))
        .map(|m| m.aim);
    let pace = pace.filter(|p| p.entries > 0).map(|p| {
        let figure = p.ends.filter(|_| p.hour < 24).or(p.so_far);
        let said = if p.hour < 24 && p.ends.is_some() { "of a usual day by tonight" } else { "of a usual day" };
        view! {
            <Tile section=Section::Pace open>
                {figure.map(|f| view! {
                    <span class="flex items-baseline gap-2">
                        <strong class="text-2xl font-semibold tabular-nums">{format!("{}%", number(f))}</strong>
                        <span class="text-xs text-fg-muted">{said}</span>
                    </span>
                    // A usual day sits at two thirds of the bar.
                    <span class="relative block w-full py-0.5" aria-hidden="true">
                        <span class="block h-2 overflow-hidden rounded-pill bg-soft">
                            <span class="block h-full rounded-pill bg-accent" style=format!("width:{:.1}%", share_of(f, 150.0) * 100.0)></span>
                        </span>
                        <span class="absolute inset-y-0 left-2/3 w-0.5 -translate-x-1/2 rounded-pill bg-fg/60"></span>
                    </span>
                })}
                <span class="grid gap-1.5">
                    {p.changes.iter().take(2).map(|c| view! { <span class="line-clamp-2">{c.clone()}</span> }).collect_view()}
                </span>
            </Tile>
        }
    });
    let goal = goal.map(|n| view! {
        <Tile section=Section::Goal open>
            {match n.score {
                Some(score) => view! { <ScoreRing score label=n.goal.label() size=76 /> }.into_any(),
                None => view! { <span class=MUTED>{format!("{} of {} days logged before it is scored.", n.logged_days, n.needed_days)}</span> }.into_any(),
            }}
            {n.advice.first().map(|a| view! { <span class="mt-auto line-clamp-2 text-xs text-fg-muted">{a.clone()}</span> })}
        </Tile>
    });
    view! {
        <div class="grid min-w-0 gap-3 sm:grid-cols-2 sm:gap-4 lg:grid-cols-3">
            <Tile section=Section::Meals open>
                {eaten}
                {(waiting > 0).then(|| view! {
                    <span class="mt-auto text-xs text-fg-muted">{format!("{waiting} still to be cut into foods")}</span>
                })}
            </Tile>
            {next}
            <Tile section=Section::Score open>{score}</Tile>
            {pace}
            {goal}
            <Tile section=Section::Weeks open>{small_weeks(&day, target, so_far)}</Tile>
        </div>
    }
}

/// The energy of each of the fourteen days as small bars, the target a
/// line across them. A day that is still going (`so_far`) has its bar, but
/// is left out of the mean while there are others.
fn small_weeks(day: &FoodDay, target: Option<f64>, so_far: bool) -> AnyView {
    let kcal: Vec<Option<f64>> = day
        .history
        .iter()
        .map(|h| h.gives.map(|g| g.kcal))
        .collect();
    if kcal.iter().flatten().next().is_none() {
        return view! { <span class=MUTED>"Shows once a day is logged."</span> }.into_any();
    }
    let (mean, logged) = mean_of(&kcal, so_far);
    let most = kcal
        .iter()
        .flatten()
        .copied()
        .fold(target.unwrap_or(0.0), f64::max);
    let bars = day.history.iter().zip(&kcal).map(|(h, kcal)| {
        let height = kcal.map_or(0.0, |k| share_of(k, most) * 100.0);
        let title = match kcal {
            Some(k) => format!("{}: about {} kcal", super::day_label(&h.date), number(*k)),
            None => format!("{}: nothing logged", super::day_label(&h.date)),
        };
        view! {
            <span class="flex h-full min-w-0 flex-1 items-end" title=title>
                <span class="block min-h-0.5 w-full rounded-t-[3px] bg-accent" class:opacity-25=kcal.is_none() style=format!("height:{height:.1}%")></span>
            </span>
        }
    }).collect_view();
    view! {
        <span class="flex items-baseline gap-2">
            <strong class="text-2xl font-semibold tabular-nums">{number(mean.round())}</strong>
            <span class="text-xs text-fg-muted">{format!("kcal a day, over {logged} logged")}</span>
        </span>
        <span class="relative mt-auto flex h-16 w-full items-end gap-0.5" role="img" aria-label="Energy of each day, the last two weeks">
            {bars}
            {target.map(|t| view! {
                <span class="absolute inset-x-0 border-t border-dashed border-fg/60" style=format!("bottom:{:.1}%", share_of(t, most) * 100.0) title=format!("Target {} kcal", number(t))></span>
            })}
        </span>
    }.into_any()
}

/// The mean of the days logged and how many they are; without the last
/// one while it is still going, unless it is the only one.
fn mean_of(days: &[Option<f64>], so_far: bool) -> (f64, usize) {
    let mut logged: Vec<f64> = days.iter().flatten().copied().collect();
    if so_far && logged.len() > 1 && days.last().is_some_and(Option::is_some) {
        logged.pop();
    }
    (
        logged.iter().sum::<f64>() / logged.len().max(1) as f64,
        logged.len(),
    )
}

/// The energy and the protein of the two weeks, each on its own chart with
/// its target as a line.
pub fn weeks_charts(day: &FoodDay, met: &[DayMet]) -> AnyView {
    let categories: Vec<String> = day
        .history
        .iter()
        .map(|h| super::food::day_number(&h.date))
        .collect();
    let titles: Vec<String> = day
        .history
        .iter()
        .map(|h| super::day_label(&h.date))
        .collect();
    [
        ("energy", "Energy, day by day, in kcal"),
        ("protein", "Protein, day by day, in grams"),
    ]
    .into_iter()
    .map(|(key, title)| trend(day, met, key, title, categories.clone(), titles.clone()))
    .collect_view()
    .into_any()
}

fn trend(
    day: &FoodDay,
    met: &[DayMet],
    key: &'static str,
    title: &'static str,
    categories: Vec<String>,
    titles: Vec<String>,
) -> AnyView {
    let label = NUTRIENTS.iter().find(|n| n.0 == key).map_or("", |n| n.1);
    let mut had = Series::new(
        0,
        key,
        label,
        day.history
            .iter()
            .map(|h| h.gives.map(|g| figure(&g, key)))
            .collect(),
    );
    had.color = nutrient_color(key).to_owned();
    let lines = met
        .iter()
        .find(|m| m.key == key)
        .map(|m| {
            let mut aim = Series::new(1, "target", "Target", vec![Some(m.aim); day.history.len()])
                .line(Line::Dashed);
            aim.color = "var(--ds-chart-axis)".to_owned();
            aim
        })
        .into_iter()
        .collect::<Vec<_>>();
    view! {
        <div class="relative grid gap-1 overflow-x-clip">
            <span class=FIGURE_TITLE>{title}</span>
            <BarChart categories titles series=vec![had] lines format=fmt(|v| number(v.round())) height=180 y_axis_width=40 table=true label=title.to_owned() />
        </div>
    }
    .into_any()
}

/// The foods that gave the most of a nutrient, the most first, with what
/// each gave; the rest together.
fn givers(entries: &[Food], key: &str) -> Vec<(String, f64)> {
    const SHOWN: usize = 8;
    let mut by_name: Vec<(String, f64)> = Vec::new();
    for food in entries {
        let Some(gives) = food.gives else { continue };
        let gave = figure(&gives, key);
        match by_name
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case(&food.name))
        {
            Some((_, sum)) => *sum += gave,
            None => by_name.push((food.name.clone(), gave)),
        }
    }
    by_name.retain(|(_, gave)| *gave >= 0.5);
    by_name.sort_by(|a, b| b.1.total_cmp(&a.1));
    if by_name.len() > SHOWN + 1 {
        let rest = by_name.split_off(SHOWN).iter().map(|(_, gave)| gave).sum();
        by_name.push(("Everything else".to_owned(), rest));
    }
    by_name
}

/// Which foods the energy or a nutrient came from, and its two weeks.
#[component]
pub fn NutrientDetail(day: Signal<Option<FoodDay>>, met: Signal<Vec<DayMet>>) -> impl IntoView {
    let chosen = RwSignal::new("energy".to_owned());
    let items = NUTRIENTS
        .iter()
        .map(|n| (n.0.to_owned(), n.1.to_owned()))
        .collect::<Vec<_>>();
    view! {
        <div class="grid min-w-0 gap-5">
            {move || rings(&met.get(), day.get().and_then(|d| d.history.last().and_then(|h| h.gives)))}
            <div class="max-w-full overflow-x-auto">
                <SegmentedControl label="Show" small=true value=chosen.into() on_change=Callback::new(move |key| chosen.set(key)) items />
            </div>
            {move || {
                let d = day.get()?;
                let key = chosen.get();
                let &(key, label, unit, _) = NUTRIENTS.iter().find(|n| n.0 == key)?;
                let from = givers(&d.entries, key);
                let most = from.iter().map(|(_, gave)| *gave).fold(0.0, f64::max);
                let total: f64 = from.iter().map(|(_, gave)| gave).sum();
                let color = nutrient_color(key);
                let rows = from.into_iter().map(|(name, gave)| view! {
                    <li class="grid gap-1 text-sm">
                        <span class="flex justify-between gap-3">
                            <span class="flex min-w-0 items-center gap-1.5"><Dot color=color /><span class="truncate">{name}</span></span>
                            <span class="shrink-0 tabular-nums">
                                <span class="font-medium">{format!("{} {unit}", number(gave.round()))}</span>
                                <span class="text-fg-muted">{format!(" · {}%", number((share_of(gave, total) * 100.0).round()))}</span>
                            </span>
                        </span>
                        <span class="block h-2 overflow-hidden rounded-pill bg-soft" aria-hidden="true">
                            <span class="block h-full rounded-pill" style=format!("width:{:.1}%;background:{color}", share_of(gave, most) * 100.0)></span>
                        </span>
                    </li>
                }).collect::<Vec<_>>();
                let none = rows.is_empty();
                let titles = d.history.iter().map(|h| super::day_label(&h.date)).collect();
                let categories = d.history.iter().map(|h| super::food::day_number(&h.date)).collect();
                Some(view! {
                    <div class="grid gap-3">
                        <span class=FIGURE_TITLE>{format!("Where the {} came from", label.to_lowercase())}</span>
                        {none.then(|| view! { <p class=MUTED>"Nothing logged gave any."</p> })}
                        <ul class="m-0 grid list-none gap-3 p-0">{rows}</ul>
                    </div>
                    {trend(&d, &met.get(), key, "The last two weeks", categories, titles)}
                })
            }}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn food(name: &str, kcal: f64, protein: f64) -> Food {
        Food {
            name: name.into(),
            gives: Some(DayGives {
                kcal,
                protein,
                ..DayGives::default()
            }),
            ..Food::default()
        }
    }

    #[test]
    fn a_target_reads_by_what_is_left_of_it() {
        assert_eq!(
            standing(49.0, 175.0, "g", true),
            ("126 g left".into(), false)
        );
        // More protein than the aim is met; more fat is over.
        assert_eq!(standing(190.0, 175.0, "g", true), ("Met".into(), false));
        assert_eq!(standing(85.0, 65.0, "g", false), ("20 g over".into(), true));
        assert_eq!(standing(66.0, 65.0, "g", false), ("Met".into(), false));
    }

    #[test]
    fn the_foods_of_a_nutrient_come_the_largest_first_each_once() {
        let day = [
            food("Bread", 100.0, 4.0),
            food("Steak", 498.0, 60.0),
            food("bread", 100.0, 4.0),
            food("Espresso", 0.0, 0.0),
        ];
        assert_eq!(
            givers(&day, "protein"),
            [("Steak".to_owned(), 60.0), ("Bread".to_owned(), 8.0)]
        );
        let many: Vec<Food> = (1..=12)
            .map(|i| food(&format!("F{i}"), f64::from(i), 0.0))
            .collect();
        let energy = givers(&many, "energy");
        assert_eq!(energy.len(), 9);
        assert_eq!(energy[8], ("Everything else".to_owned(), 10.0));
    }

    #[test]
    fn a_day_still_going_is_not_in_the_mean() {
        let days = [Some(2000.0), None, Some(2400.0), Some(400.0)];
        assert_eq!(mean_of(&days, true), (2200.0, 2));
        assert_eq!(mean_of(&days, false), (1600.0, 3));
        assert_eq!(mean_of(&[None, Some(400.0)], true), (400.0, 1));
        // Today without anything yet: the last day logged still counts.
        assert_eq!(
            mean_of(&[Some(2000.0), Some(1000.0), None], true),
            (1500.0, 2)
        );
    }

    #[test]
    fn what_is_sure_is_told_from_what_is_estimated() {
        let product = |source: &str| {
            Some(move_types::Product {
                source: source.into(),
                ..move_types::Product::default()
            })
        };
        let day = [
            Food {
                kcal: Some(300.0),
                product: product("nevo"),
                ..Food::default()
            },
            Food {
                kcal: Some(500.0),
                product: product("web"),
                ..Food::default()
            },
            Food {
                kcal_about: Some(200.0),
                product: product("off"),
                ..Food::default()
            },
        ];
        assert_eq!(sure_share(&day), Some(0.3));
        assert_eq!(sure_share(&[]), None);
    }
}
