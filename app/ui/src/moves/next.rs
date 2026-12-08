//! Move → Food & drink → "What to have next": the meal that comes next
//! today, what the day still asks for, and things to have for it that
//! are logged with one tap. The owner's own foods and every figure are
//! worked out on the server by fixed formulas (`move_core::coach`); the
//! nutritionist's sentence and ideas are a language model's, asked after
//! the rest is on the page, and the card is whole without them.

use leptos::prelude::*;
use move_types::{Food, Left, MealAdvice, MealPick, NextMeal, PickTag, number};
use serde_json::json;

use super::food::{how_much, main_kind};
use super::viz::{Dot, FIGURE_TITLE, kind_color};
use super::{Refusal, send, state};
use crate::api::{Loaded, load};
use crate::ds::patterns::{CHIPS, HINT, MUTED};
use crate::ds::{
    Badge, Button, Card, CardDescription, CardHeader, CardTitle, Heading, Icon, Lucide, Size,
    Skeleton, Tone, Variant,
};

/// A pick: its colour, what it is and why, what it gives, and the button.
const PICK_ROW: &str = "grid grid-cols-[0.625rem_minmax(0,1fr)_auto_auto] items-center gap-x-3 border-t border-line py-2 text-sm";

/// "Snack now; dinner is usually around 18:00." and the meal's share.
fn when_words(n: &NextMeal) -> String {
    let mut said = match (&n.around, &n.then) {
        (Some(at), _) => format!("{}, which you usually have around {at}:00.", n.meal),
        (None, Some((then, at))) => format!(
            "A snack now; {} is usually around {at}:00.",
            then.to_lowercase()
        ),
        (None, None) => "The day's meals are logged; a snack at most.".to_owned(),
    };
    if let Some(protein) = n.aim_protein.filter(|p| *p >= 5.0 && !n.done) {
        said.push_str(&format!(
            " About {} g of protein is its share of what is left.",
            number(protein)
        ));
    }
    said
}

/// "95 g", "0.7 l", "1.5 portions": what is still to get of something;
/// `None` once its aim is met.
fn to_go_words(left: &Left) -> Option<String> {
    let to_go = (left.to_go() * 10.0).round() / 10.0;
    (to_go > 0.0).then(|| format!("{} {}", number(to_go), left.unit))
}

/// "22 g protein" over "126 kcal"; for what gives neither, nothing.
fn gives_words(pick: &MealPick) -> (Option<String>, Option<String>) {
    let g = pick.gives;
    (
        (g.protein >= 1.0).then(|| format!("{} g protein", number(g.protein))),
        (g.kcal >= 1.0).then(|| format!("{} kcal", number(g.kcal))),
    )
}

fn tag_words(tag: PickTag) -> (Tone, &'static str) {
    match tag {
        PickTag::Usual => (Tone::Outline, "Usual"),
        PickTag::Change => (Tone::Accent, "A change"),
        PickTag::Idea => (Tone::Accent, "New"),
    }
}

/// Log `pick` on `date`: a dish whole, a food as it is offered.
fn log(pick: &MealPick, date: String, error: RwSignal<Option<String>>) {
    if pick.dish {
        send::<u32>(
            "move_log_dish",
            json!({ "name": pick.food.name, "date": date, "meal": pick.food.meal }),
            error,
            |_| {},
        );
    } else {
        let entry = Food {
            id: String::new(),
            date,
            ..pick.food.clone()
        };
        send::<Food>("move_save_food", json!({ "food": entry }), error, |_| {});
    }
}

fn pick_rows(
    picks: Vec<MealPick>,
    date: RwSignal<String>,
    error: RwSignal<Option<String>>,
    label: &'static str,
) -> AnyView {
    let rows = picks
        .into_iter()
        .map(|pick| {
            let (protein, kcal) = gives_words(&pick);
            let (tone, tag) = tag_words(pick.tag);
            let amount = if pick.dish { None } else { how_much(&pick.food) };
            let name = pick.food.name.clone();
            let why = pick.why.clone();
            let color = kind_color(main_kind(&pick.food));
            let kept = StoredValue::new(pick.clone());
            view! {
                <li class=PICK_ROW>
                    {if pick.dish {
                        view! { <Lucide icon=Icon::Layers size=12 /> }.into_any()
                    } else {
                        view! { <Dot color=color /> }.into_any()
                    }}
                    <div class="grid min-w-0 gap-0.5">
                        <span class="flex min-w-0 items-baseline gap-2">
                            <span class="truncate font-medium" title=name.clone()>{name.clone()}</span>
                            {amount.map(|a| view! { <span class="shrink-0 text-xs tabular-nums text-fg-muted">{a}</span> })}
                        </span>
                        <span class="flex min-w-0 items-center gap-2 text-xs text-fg-muted">
                            <Badge tone=tone class="shrink-0 px-2 py-0">{tag}</Badge>
                            <span class="truncate" title=why.clone()>{why.clone()}</span>
                        </span>
                    </div>
                    <span class="grid justify-items-end tabular-nums">
                        <span class="font-medium">{protein.unwrap_or_else(|| "–".to_owned())}</span>
                        {kcal.map(|kcal| view! { <span class="text-xs text-fg-muted">{kcal}</span> })}
                    </span>
                    <Button variant=Variant::Secondary size=Size::IconSm label=format!("Log {name}")
                        title="Log it now"
                        on_click=Callback::new(move |_| log(&kept.get_value(), date.get_untracked(), error))>
                        <Lucide icon=Icon::Plus size=14 />
                    </Button>
                </li>
            }
        })
        .collect_view();
    view! { <ul class="m-0 list-none p-0" aria-label=label>{rows}</ul> }.into_any()
}

/// The owner's own part: what is left, and their foods for it.
fn own(n: NextMeal, date: RwSignal<String>, error: RwSignal<Option<String>>) -> AnyView {
    // What is still to get, each as a figure: the bars of what is met
    // are at the top of the page.
    let to_go = n
        .left
        .iter()
        .filter_map(|left| Some((left.label.clone(), to_go_words(left)?)))
        .map(|(label, amount)| {
            view! {
                <Badge tone=Tone::Outline class="gap-1.5">
                    {label}
                    <span class="font-semibold tabular-nums">{amount}</span>
                </Badge>
            }
        })
        .collect_view();
    let met = n.left.iter().all(|left| left.to_go() <= 0.0);
    let (drinks, eats): (Vec<MealPick>, Vec<MealPick>) =
        n.picks.iter().cloned().partition(|p| p.drink);
    // The habit, and where the change from it is to be found.
    let changed = eats.first().is_some_and(|p| p.tag == PickTag::Change);
    let habit = n.habit.as_ref().filter(|_| !n.done).map(|h| {
        format!(
            "{} at {} of your last {} times. {}",
            h.name,
            h.times,
            h.of,
            if changed {
                "A change comes first."
            } else {
                "Nothing else of yours stands in for it yet."
            }
        )
    });
    let nothing = eats.is_empty() && drinks.is_empty();
    view! {
        <div class="grid gap-5">
            <div class="grid gap-2">
                <span class=FIGURE_TITLE>"Still to get today, about"</span>
                {if met {
                    view! { <p class=MUTED>"Nothing: the day's targets are met."</p> }.into_any()
                } else {
                    view! { <div class=CHIPS role="group" aria-label="Still to get today">{to_go}</div> }.into_any()
                }}
            </div>
            {n.done.then(|| view! {
                <p class=MUTED>"The meals are in and little protein is left: nothing more to eat is needed today."</p>
            })}
            {(!eats.is_empty()).then(|| view! {
                <div class="grid gap-1.5">
                    <span class=FIGURE_TITLE>"From your own log"</span>
                    {habit.map(|h| view! { <span class=HINT>{h}</span> })}
                    {pick_rows(eats, date, error, "Foods of yours to have next")}
                </div>
            })}
            {(!drinks.is_empty()).then(|| view! {
                <div class="grid gap-1.5">
                    <span class=FIGURE_TITLE>"To drink"</span>
                    {pick_rows(drinks, date, error, "Drinks of yours to have next")}
                </div>
            })}
            {(nothing && !n.done).then(|| view! {
                <p class=MUTED>"Nothing of your own fits yet: log a few days with their meals and your foods are offered here."</p>
            })}
        </div>
    }
    .into_any()
}

/// The nutritionist's part, once it has answered.
fn ideas(
    a: MealAdvice,
    date: RwSignal<String>,
    error: RwSignal<Option<String>>,
) -> Option<AnyView> {
    if a.note.is_empty() && a.picks.is_empty() {
        return None;
    }
    Some(
        view! {
            <div class="grid gap-1.5 border-t border-line pt-4">
                <span class=format!("{FIGURE_TITLE} flex items-center gap-1.5")>
                    <Lucide icon=Icon::Sparkles size=13 />
                    "A nutritionist's read"
                </span>
                {(!a.note.is_empty()).then(|| view! { <p class="text-sm">{a.note.clone()}</p> })}
                {(!a.picks.is_empty()).then(|| pick_rows(a.picks, date, error, "Ideas to have next"))}
            </div>
        }
        .into_any(),
    )
}

/// The card, for today: `next` is loaded by the page, which also sets the
/// form's meal by it.
#[component]
pub fn WhatNext(date: RwSignal<String>, next: Loaded<NextMeal>) -> impl IntoView {
    let app = state();
    let error = RwSignal::new(None::<String>);
    // Asked after the rest is shown: a model takes its seconds.
    let advice = load::<MealAdvice, _>("move_meal_advice", move || {
        app.revision.track();
        json!({ "date": date.get(), "hour": super::js::local_hour() })
    });
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>"What to have next"</CardTitle>
                    <CardDescription>
                        {move || match next.data.get() {
                            Some(Ok(n)) => when_words(&n),
                            _ => "The next meal by the clock and your own habits, and what the day still asks for.".to_owned(),
                        }}
                    </CardDescription>
                </div>
            </CardHeader>
            <div class="grid gap-4">
                {move || match next.data.get() {
                    None => view! { <Skeleton class="h-40 rounded-xl" /> }.into_any(),
                    Some(Err(why)) => view! { <p class=MUTED>{why}</p> }.into_any(),
                    Some(Ok(n)) => own(n, date, error),
                }}
                {move || match advice.data.get() {
                    None => Some(view! { <Skeleton class="h-16 rounded-xl" /> }.into_any()),
                    // Without the nutritionist the card stands as it is.
                    Some(Err(why)) => Some(view! { <p class=HINT>{format!("No nutritionist's read: {why}")}</p> }.into_any()),
                    Some(Ok(a)) => ideas(a, date, error),
                }}
                <Refusal error />
                <p class=HINT>
                    "Your own foods and every figure are worked out from your log by fixed formulas: a food gives what its pack says (or, for a food no database has, what was found for it on the web), or a standard portion of its kinds. The nutritionist's sentence and ideas are a Mistral model's, told those figures; what an idea gives is the Dutch food table's when it has the food. General guidance for a healthy adult, not medical advice."
                </p>
            </div>
        </Card>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_meal_reads_in_a_line() {
        let mut next = NextMeal {
            meal: "Snack".into(),
            then: Some(("Dinner".into(), 18)),
            aim_protein: Some(25.0),
            ..NextMeal::default()
        };
        assert_eq!(
            when_words(&next),
            "A snack now; dinner is usually around 18:00. About 25 g of protein is its share of what is left."
        );
        next = NextMeal {
            meal: "Lunch".into(),
            around: Some(13),
            ..NextMeal::default()
        };
        assert_eq!(
            when_words(&next),
            "Lunch, which you usually have around 13:00."
        );
        next = NextMeal {
            meal: "Snack".into(),
            aim_protein: Some(5.0),
            done: true,
            ..NextMeal::default()
        };
        assert_eq!(
            when_words(&next),
            "The day's meals are logged; a snack at most."
        );
        let left = |key: &str, had: f64, aim: f64, unit: &str| Left {
            key: key.into(),
            had,
            aim,
            unit: unit.into(),
            ..Left::default()
        };
        assert_eq!(
            to_go_words(&left("protein", 60.0, 140.0, "g")).as_deref(),
            Some("80 g")
        );
        assert_eq!(
            to_go_words(&left("fluid", 0.8, 1.5, "l")).as_deref(),
            Some("0.7 l")
        );
        assert_eq!(to_go_words(&left("energy", 2500.0, 2300.0, "kcal")), None);
        let mut pick = MealPick::default();
        assert_eq!(gives_words(&pick), (None, None));
        pick.gives.protein = 22.0;
        pick.gives.kcal = 126.0;
        assert_eq!(
            gives_words(&pick),
            (Some("22 g protein".to_owned()), Some("126 kcal".to_owned()))
        );
    }
}
