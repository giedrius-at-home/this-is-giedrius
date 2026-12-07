//! Move → Food & drink → "For your goal": what the owner needs of each
//! nutrient and each kind of food for their goal, and how the food of the
//! last two weeks compares. Every figure is worked out on the server by
//! fixed formulas (`move_core::nutrition`); this only shows it.

use leptos::prelude::*;
use move_types::{
    BodyGoal, DayPace, Energy, EnergyBalance, KindCheck, NutrientCheck, Nutrition, Verdict,
    WeightCheck, WeightForecast, food_kind_label, number,
};
use serde_json::json;

use super::viz::{FIGURE_TITLE, METERS, Meter, ScoreRing, share_of, verdict_tone};
use super::{Tab, day_label, state};
use crate::api::load;
use crate::ds::patterns::{ACTIONS, HINT, MUTED};
use crate::ds::{
    Button, Card, CardDescription, CardHeader, CardTitle, Heading, Help, METRIC_STRIP, Metric,
    Size, Skeleton, Tone, Variant,
};

fn chip(verdict: Verdict) -> (Tone, String) {
    (verdict_tone(verdict), verdict.label().to_owned())
}

/// "+0.3 kg a week", with a true minus sign.
fn signed(kg: f64) -> String {
    match kg {
        k if k > 0.0 => format!("+{} kg", number(k)),
        k if k < 0.0 => format!("−{} kg", number(-k)),
        _ => "0 kg".to_owned(),
    }
}

/// "3.5 days", "every day", or drinks for alcohol.
fn a_week(check: &KindCheck, value: f64) -> String {
    if check.kind == "alcohol" {
        format!("{} drinks", number(value))
    } else if value >= 7.0 {
        "Every day".to_owned()
    } else if value == 1.0 {
        "1 day".to_owned()
    } else {
        format!("{} days", number(value))
    }
}

fn figures(
    goal: BodyGoal,
    energy: Energy,
    weight: Option<WeightCheck>,
    balance: Option<EnergyBalance>,
    forecast: Option<WeightForecast>,
) -> impl IntoView {
    // Over or under the target, as the weight's course says it.
    let eating = balance.map(|b| {
        let said = match b.verdict {
            Verdict::OnTrack => "On target".to_owned(),
            _ if b.over > 0.0 => format!("{} kcal over", number(b.over)),
            _ => format!("{} kcal under", number(-b.over)),
        };
        view! {
            <Metric
                label="You eat, a day"
                chip=chip(b.verdict)
                facts=vec![
                    ("About".to_owned(), format!("{} kcal, give or take {}", number(b.eaten), number(b.margin))),
                    ("Target".to_owned(), format!("{} kcal", number(b.target))),
                    ("Read from".to_owned(), "your weight over four weeks, not from the food log".to_owned()),
                ]
            >
                {said}
            </Metric>
        }
    });
    let waiting = (eating.is_none()).then(|| view! {
        <p class=format!("{HINT} mt-3")>
            "Whether you eat over or under the target shows once the weight has a course: three weighings, ten days apart. The watch's weighings count."
        </p>
    });
    let change = match goal {
        BodyGoal::LoseFat => "A fifth under what you spend",
        BodyGoal::Maintain => "What you spend",
        BodyGoal::BuildMuscle => "A tenth over what you spend",
    };
    let course = weight.map(|w| {
        let mut facts = vec![
            (
                "For your goal".to_owned(),
                format!("{} to {}", signed(w.aim_low), signed(w.aim_high)),
            ),
            ("Weighings, four weeks".to_owned(), w.weighings.to_string()),
        ];
        if let Some(f) = &forecast {
            facts.push((
                format!("On {}", day_label(&f.on)),
                format!("about {} kg, by {}", number(f.kg), f.method),
            ));
        }
        view! {
            <Metric
                label="Weight a week"
                chip=chip(w.verdict)
                facts=facts
            >
                {signed(w.per_week)}
            </Metric>
        }
    });
    view! {
        <div class=METRIC_STRIP>
            <Metric
                label="To eat a day"
                facts=vec![
                    (change.to_owned(), format!("{} kcal spent", number(energy.spent))),
                    ("At rest".to_owned(), format!("{} kcal", number(energy.resting))),
                    ("Activity".to_owned(), format!("× {}", number(energy.activity))),
                ]
            >
                {format!("{} kcal", number(energy.target))}
            </Metric>
            {eating}
            {course}
        </div>
        {waiting}
        <p class=format!("{HINT} mt-3")>
            {format!(
                "At rest: {}. Activity: {}. Weight: {} kg on {}.",
                energy.resting_from,
                energy.activity_from,
                number(energy.weight_kg),
                day_label(&energy.weight_date),
            )}
        </p>
    }
}

/// The nutrients as bars: what the food gives against the aim (a line on
/// the bar), with the grams a day to aim for under each.
fn nutrients(rows: Vec<NutrientCheck>) -> impl IntoView {
    let rows = rows
        .into_iter()
        .map(|n| {
            let unit = if n.key == "fibre" { " g per 1000 kcal" } else { "% of energy" };
            // The aim sits at two thirds of the bar, so over it still shows.
            let full = n.aim * 1.5;
            let value = match n.eaten {
                Some(eaten) => format!("about {}{unit} · aim {}", number(eaten), number(n.aim)),
                None => format!("aim {}{unit}", number(n.aim)),
            };
            view! {
                <div class="grid gap-1">
                    <Meter
                        label=n.label.clone()
                        value=value
                        share=share_of(n.eaten.unwrap_or(0.0), full)
                        mark=share_of(n.aim, full)
                        verdict=n.verdict
                        help=n.why.clone()
                    />
                    <span class=HINT>
                        {format!("{} g a day · {} g per kg of you · {}", number(n.grams), number(n.per_kg), n.level.label())}
                    </span>
                </div>
            }
        })
        .collect_view();
    view! {
        <div class="grid gap-3">
            <span class=FIGURE_TITLE>"Nutrients: your food against the aim"</span>
            <div class=METERS>{rows}</div>
        </div>
    }
}

/// One group of kinds as bars: the days a week each is eaten on, with the
/// aim as a line. Alcohol is in drinks, on a bar twice its limit long.
fn kind_meters(rows: &[KindCheck], more: bool, title: &'static str, aim: &'static str) -> AnyView {
    let meters = rows
        .iter()
        .filter(|k| k.more == more)
        .map(|k| {
            let full = if k.kind == "alcohol" { (k.aim * 2.0).max(k.per_week).max(1.0) } else { 7.0 };
            view! {
                <Meter
                    label=food_kind_label(&k.kind).to_owned()
                    value=format!("{} · {aim} {}", a_week(k, k.per_week), a_week(k, k.aim).to_lowercase())
                    share=share_of(k.per_week, full)
                    mark=share_of(k.aim, full)
                    verdict=Some(k.verdict)
                />
            }
        })
        .collect_view();
    view! {
        <div class="grid gap-3">
            <span class=FIGURE_TITLE>{title}</span>
            <div class=METERS>{meters}</div>
        </div>
    }
    .into_any()
}

fn report(n: Nutrition) -> AnyView {
    let app = state();
    let judged = !n.kinds.is_empty();
    let score = n
        .score
        .map(|score| view! { <ScoreRing score label="Two weeks of food" /> });
    let kinds = if judged {
        view! {
            {kind_meters(&n.kinds, true, "Good for you: days a week, of 7", "at least")}
            {kind_meters(&n.kinds, false, "Keep down: days a week, of 7", "at most")}
        }
        .into_any()
    } else {
        view! {
            <p class=MUTED>
                {format!(
                    "Your food is scored once {} days of the last 14 are logged and sorted; {} so far.",
                    n.needed_days, n.logged_days
                )}
            </p>
        }
        .into_any()
    };
    let note = view! {
        <p class=HINT>
            {format!(
                "Worked out by fixed formulas, not by a model. A food counts by the amount you wrote, or as one standard portion without one, over the {} days logged of the last 14: a rough share, not grams eaten. General guidance for a healthy adult, not medical advice.",
                n.logged_days
            )}
        </p>
    };
    let Some(energy) = n.energy else {
        // Without the body's figures there are no targets, but the food
        // is scored all the same.
        return view! {
            <div class="grid gap-5">
                {score}
                {kinds}
                <div class="grid gap-3">
                    <p class=MUTED>{format!("To work out what you need to eat, add {}.", n.missing.join(", "))}</p>
                    <div class=ACTIONS>
                        <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| app.tab.set(Tab::Plan))>"Open the plan"</Button>
                        <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| app.tab.set(Tab::Body))>"Open Body"</Button>
                    </div>
                </div>
                {note}
            </div>
        }
        .into_any();
    };
    view! {
        <div class="grid gap-6">
            <div class="grid items-start gap-x-8 gap-y-5 md:grid-cols-[auto_minmax(0,1fr)]">
                {score}
                <div>{figures(n.goal, energy, n.weight, n.balance, n.forecast)}</div>
            </div>
            {(!n.advice.is_empty()).then(|| view! {
                <div class="grid gap-1.5">
                    <span class=FIGURE_TITLE>"What to change first"</span>
                    <ol class="m-0 grid list-decimal gap-1 pl-5 text-sm">
                        {n.advice.into_iter().map(|a| view! { <li>{a}</li> }).collect_view()}
                    </ol>
                </div>
            })}
            {nutrients(n.nutrients)}
            {kinds}
            {note}
        </div>
    }
    .into_any()
}

/// The card, for the 14 days up to `date`.
#[component]
pub fn ForYourGoal(date: RwSignal<String>) -> impl IntoView {
    let app = state();
    let nutrition = load::<Nutrition, _>("move_nutrition", move || {
        app.revision.track();
        json!({ "date": date.get() })
    });
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>"For your goal"</CardTitle>
                    <CardDescription>
                        {move || {
                            let goal = nutrition.data.get().and_then(Result::ok).map(|n| n.goal).unwrap_or_default();
                            format!("{}: the last two weeks as a score, and each nutrient and kind of food against what you need.", goal.label())
                        }}
                    </CardDescription>
                </div>
            </CardHeader>
            {move || match nutrition.data.get() {
                None => view! { <Skeleton class="h-40 rounded-xl" /> }.into_any(),
                Some(Err(why)) => view! { <p class=MUTED>{why}</p> }.into_any(),
                Some(Ok(n)) => report(n),
            }}
        </Card>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_read_plainly() {
        assert_eq!(signed(0.3), "+0.3 kg");
        assert_eq!(signed(-0.45), "−0.45 kg");
        assert_eq!(signed(0.0), "0 kg");
        let check = |kind: &str| KindCheck {
            kind: kind.into(),
            more: true,
            per_week: 0.0,
            aim: 0.0,
            score: 0.0,
            verdict: Verdict::Off,
        };
        assert_eq!(a_week(&check("fish"), 7.0), "Every day");
        assert_eq!(a_week(&check("fish"), 1.0), "1 day");
        assert_eq!(a_week(&check("fish"), 3.5), "3.5 days");
        assert_eq!(a_week(&check("alcohol"), 7.0), "7 drinks");
    }
}

/// What the pace says, in a sentence or two.
fn pace_words(p: &DayPace) -> String {
    let over = p.hour >= 24;
    let Some(so_far) = p.so_far else {
        return "The day's pace shows once four of the last fourteen days are logged and sorted: a day is measured against your own usual day.".to_owned();
    };
    let mut said = if over {
        format!(
            "The day came to about {}% of a usual day of yours.",
            number(so_far)
        )
    } else {
        format!("So far about {}% of a usual day of yours.", number(so_far))
    };
    match (over, p.ends) {
        (false, Some(ends)) => said.push_str(&format!(
            " With what you usually still log after {}:00, it ends near {}%.",
            p.hour,
            number(ends)
        )),
        (false, None) => said.push_str(
            " Where it ends shows once three days were logged as they went, not filled in afterwards.",
        ),
        _ => {}
    }
    if let (Some(kcal), Some(target)) = (p.ends_kcal, p.target) {
        let by = kcal - target;
        said.push_str(&format!(
            " That is about {} kcal against a target of {}: {}.",
            number(kcal),
            number(target),
            match p.verdict {
                Some(Verdict::OnTrack) => "on target".to_owned(),
                _ if by > 0.0 => format!("{} over", number(by)),
                _ => format!("{} under", number(-by)),
            }
        ));
    }
    said
}

/// Food & drink: how the day shown is going as it is logged, and what to
/// skip, add or swap in it.
#[component]
pub fn HowTheDayGoes(date: RwSignal<String>) -> impl IntoView {
    let app = state();
    let pace = load::<DayPace, _>("move_day_pace", move || {
        app.revision.track();
        let date = date.get();
        // A day that is not today is over (or not begun).
        let hour = if date == app.today.get_value() {
            super::js::local_hour()
        } else {
            24
        };
        json!({ "date": date, "hour": hour })
    });
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>"How the day is going"</CardTitle>
                    <CardDescription>"What is logged against a usual day of yours, and where the day ends at this pace."</CardDescription>
                </div>
            </CardHeader>
            {move || match pace.data.get() {
                None => view! { <Skeleton class="h-16 rounded-xl" /> }.into_any(),
                Some(Err(why)) => view! { <p class=MUTED>{why}</p> }.into_any(),
                Some(Ok(p)) if p.entries == 0 => view! { <p class=MUTED>"Nothing sorted on this day yet."</p> }.into_any(),
                Some(Ok(p)) => {
                    let words = pace_words(&p);
                    let verdict = p.verdict;
                    let changes = p.changes;
                    // A usual day sits at two thirds of the bar, so a
                    // day over it still fits.
                    let full = p.so_far.unwrap_or(0.0).max(p.ends.unwrap_or(0.0)).max(150.0);
                    let bars = p.so_far.map(|so_far| view! {
                        <div class=METERS>
                            <Meter
                                label="Logged so far"
                                value=format!("{}% of a usual day", number(so_far))
                                share=share_of(so_far, full)
                                mark=share_of(100.0, full)
                            />
                            {p.ends.filter(|_| p.hour < 24).map(|ends| view! {
                                <Meter
                                    label="Where the day ends"
                                    value=format!("{}% of a usual day", number(ends))
                                    share=share_of(ends, full)
                                    mark=share_of(100.0, full)
                                    verdict=verdict
                                />
                            })}
                        </div>
                    });
                    view! {
                        <div class="grid gap-4">
                            {bars}
                            <p class="text-sm">
                                {verdict.map(|v| view! { <span class="font-medium">{format!("{}. ", v.label())}</span> })}
                                {words}
                            </p>
                            {(!changes.is_empty()).then(|| view! {
                                <div class="grid gap-1.5">
                                    <span class="text-sm font-medium">"Skip, add or swap"</span>
                                    <ul class="m-0 grid list-disc gap-1 pl-5 text-sm">
                                        {changes.into_iter().map(|c| view! { <li>{c}</li> }).collect_view()}
                                    </ul>
                                </div>
                            })}
                            <p class=format!("{HINT} flex items-center gap-1.5")>
                                "A pace, not a count of calories."
                                <Help text="A food counts by the amount you wrote, or as one standard portion of each of its kinds. The kilocalories come from what your weight says a usual day is." />
                            </p>
                        </div>
                    }.into_any()
                }
            }}
        </Card>
    }
}
