//! Move → Food & drink → "For your goal": what the owner needs of each
//! nutrient and each kind of food for their goal, and how the food of the
//! last two weeks compares. Every figure is worked out on the server by
//! fixed formulas (`move_core::nutrition`); this only shows it.

use leptos::prelude::*;
use move_types::{
    BodyGoal, Energy, KindCheck, NutrientCheck, Nutrition, Verdict, WeightCheck, food_kind_label,
    number,
};
use serde_json::json;

use super::{Tab, day_label, state};
use crate::api::load;
use crate::ds::patterns::{ACTIONS, HINT, MUTED};
use crate::ds::{
    Badge, Button, Card, CardDescription, CardHeader, CardTitle, Heading, Help, METRIC_STRIP,
    Metric, Size, Skeleton, TABLE, TABLE_CONTAINER, TCELL, TCELL_NUM, TH, TH_NUM, TROW, Tone,
    Variant,
};

fn tone(verdict: Verdict) -> Tone {
    match verdict {
        Verdict::OnTrack => Tone::Positive,
        Verdict::Close => Tone::Warning,
        Verdict::Off => Tone::Negative,
    }
}

fn chip(verdict: Verdict) -> (Tone, String) {
    (tone(verdict), verdict.label().to_owned())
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
    score: Option<u32>,
) -> impl IntoView {
    let change = match goal {
        BodyGoal::LoseFat => "A fifth under what you spend",
        BodyGoal::Maintain => "What you spend",
        BodyGoal::BuildMuscle => "A tenth over what you spend",
    };
    let course = weight.map(|w| {
        view! {
            <Metric
                label="Weight a week"
                chip=chip(w.verdict)
                facts=vec![
                    ("For your goal".to_owned(), format!("{} to {}", signed(w.aim_low), signed(w.aim_high))),
                    ("Weighings, four weeks".to_owned(), w.weighings.to_string()),
                ]
            >
                {signed(w.per_week)}
            </Metric>
        }
    });
    let scored = score.map(|s| {
        let verdict = match s {
            80.. => Verdict::OnTrack,
            50..80 => Verdict::Close,
            _ => Verdict::Off,
        };
        view! {
            <Metric label="Kinds of food" chip=chip(verdict)>
                {format!("{s} of 100")}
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
            {course}
            {scored}
        </div>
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

fn nutrients(rows: Vec<NutrientCheck>, judged: bool) -> impl IntoView {
    let rows = rows
        .into_iter()
        .map(|n| {
            let unit = if n.key == "fibre" { " g per 1000 kcal" } else { "% of energy" };
            let eaten = n.eaten.map_or_else(|| "–".to_owned(), |e| format!("about {}{unit}", number(e)));
            view! {
                <tr class=TROW>
                    <th scope="row" class=format!("{TCELL} text-left font-normal")>
                        <span class="flex items-center gap-1.5">{n.label.clone()}<Help text=n.why.clone() /></span>
                    </th>
                    <td class=TCELL><Badge tone=Tone::Outline>{n.level.label()}</Badge></td>
                    <td class=TCELL_NUM>{format!("{} g", number(n.grams))}</td>
                    <td class=format!("{TCELL_NUM} text-fg-muted")>{format!("{} g/kg", number(n.per_kg))}</td>
                    <td class=TCELL_NUM>{format!("{}{unit}", number(n.aim))}</td>
                    {judged.then(|| view! {
                        <td class=TCELL_NUM>{eaten}</td>
                        <td class=TCELL>{n.verdict.map(|v| view! { <Badge tone=tone(v)>{v.label()}</Badge> })}</td>
                    })}
                </tr>
            }
        })
        .collect_view();
    view! {
        <div class=TABLE_CONTAINER>
            <table class=TABLE>
                <thead>
                    <tr>
                        <th scope="col" class=TH>"Nutrient"</th>
                        <th scope="col" class=TH>"You need"</th>
                        <th scope="col" class=TH_NUM>"A day"</th>
                        <th scope="col" class=TH_NUM>"Per kg of you"</th>
                        <th scope="col" class=TH_NUM>"Aim"</th>
                        {judged.then(|| view! {
                            <th scope="col" class=TH_NUM>"Your food"</th>
                            <th scope="col" class=TH>"Standing"</th>
                        })}
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
}

fn kind_rows(rows: &[KindCheck], more: bool, title: &'static str, aim: &'static str) -> AnyView {
    let of_group: Vec<AnyView> = rows
        .iter()
        .filter(|k| k.more == more)
        .map(|k| {
            let label = food_kind_label(&k.kind).to_owned();
            let now = a_week(k, k.per_week);
            let aim = format!("{aim} {}", a_week(k, k.aim).to_lowercase());
            let (tone, verdict) = chip(k.verdict);
            view! {
                <tr class=TROW>
                    <th scope="row" class=format!("{TCELL} text-left font-normal")>{label}</th>
                    <td class=TCELL_NUM>{now}</td>
                    <td class=format!("{TCELL_NUM} text-fg-muted")>{aim}</td>
                    <td class=TCELL><Badge tone=tone>{verdict}</Badge></td>
                </tr>
            }
            .into_any()
        })
        .collect();
    view! {
        <tr>
            <th scope="colgroup" colspan="4" class="px-3 pb-1 pt-4 text-left text-xs font-semibold text-fg-muted">{title}</th>
        </tr>
        {of_group}
    }
    .into_any()
}

fn kinds(rows: Vec<KindCheck>) -> impl IntoView {
    view! {
        <div class=TABLE_CONTAINER>
            <table class=TABLE>
                <thead>
                    <tr>
                        <th scope="col" class=TH>"Kind of food"</th>
                        <th scope="col" class=TH_NUM>"A week now"</th>
                        <th scope="col" class=TH_NUM>"Aim"</th>
                        <th scope="col" class=TH>"Standing"</th>
                    </tr>
                </thead>
                <tbody>
                    {kind_rows(&rows, true, "Good for you: eat often", "At least")}
                    {kind_rows(&rows, false, "Keep down", "At most")}
                </tbody>
            </table>
        </div>
    }
}

fn report(n: Nutrition) -> AnyView {
    let app = state();
    let Some(energy) = n.energy else {
        return view! {
            <div class="grid gap-3">
                <p class=MUTED>{format!("To work out what you need, add {}.", n.missing.join(", "))}</p>
                <div class=ACTIONS>
                    <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| app.tab.set(Tab::Plan))>"Open the plan"</Button>
                    <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| app.tab.set(Tab::Body))>"Open Body"</Button>
                </div>
            </div>
        }
        .into_any();
    };
    let judged = !n.kinds.is_empty();
    view! {
        <div class="grid gap-5">
            <div>{figures(n.goal, energy, n.weight, n.score)}</div>
            {(!n.advice.is_empty()).then(|| view! {
                <div class="grid gap-1.5">
                    <span class="text-sm font-medium">"What to change first"</span>
                    <ol class="m-0 grid list-decimal gap-1 pl-5 text-sm">
                        {n.advice.into_iter().map(|a| view! { <li>{a}</li> }).collect_view()}
                    </ol>
                </div>
            })}
            {nutrients(n.nutrients, judged)}
            {if judged {
                kinds(n.kinds).into_any()
            } else {
                view! {
                    <p class=MUTED>
                        {format!(
                            "Your food is compared once {} days of the last 14 are logged and sorted; {} so far.",
                            n.needed_days, n.logged_days
                        )}
                    </p>
                }.into_any()
            }}
            <p class=HINT>
                {format!(
                    "Worked out by fixed formulas, not by a model. Nothing is weighed here, so \"your food\" counts one standard portion of each kind in an entry, over the {} days logged of the last 14: a rough share, not grams eaten. General guidance for a healthy adult, not medical advice.",
                    n.logged_days
                )}
            </p>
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
                            format!("{}: what you need of each nutrient and kind of food, and how the last two weeks compare.", goal.label())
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
