//! What the other apps have for the day on screen, each read with its own
//! command, so one that does not answer leaves the rest standing.

use leptos::prelude::*;
use serde_json::json;
use this_is_giedrius_types::gateway::Direction;
use this_is_giedrius_types::notify::DaySummary;
use this_is_giedrius_types::report::Dashboard;
use this_is_giedrius_types::report::plans::PlanStatus;

use super::state;
use crate::api::{Loaded, NoArgs, load};
use crate::ds::patterns::{HINT, MUTED};
use crate::ds::{Button, Card, CardHeader, CardTitle, Heading, Icon, Lucide, Size, Variant, money};
use crate::{Tab, moves, open_learn, open_money, open_move};

/// A payment expected on a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub day: String,
    pub text: String,
}

/// The bills and planned payments not paid yet, by day.
pub fn dues(report: &Dashboard) -> Vec<Due> {
    let bills = std::iter::once(&report.subscriptions)
        .chain(&report.next_month_subscriptions)
        .flat_map(|s| &s.scheduled_payments)
        .filter(|p| p.paid_on.is_none())
        .map(|p| Due {
            day: p.due_on.clone(),
            text: format!("{}, {}", p.name, money(p.amount.amount, &p.amount.currency)),
        });
    let plans = report
        .planned_payments
        .iter()
        .filter(|p| p.status != PlanStatus::Paid)
        .map(|p| Due {
            day: p.due_on.clone(),
            text: format!(
                "{}, {}{}",
                p.name,
                money(p.amount.amount, &p.amount.currency),
                if p.direction == Direction::Inflow {
                    " coming in"
                } else {
                    ""
                }
            ),
        });
    let mut all: Vec<Due> = bills.chain(plans).collect();
    all.sort_by(|a, b| (&a.day, &a.text).cmp(&(&b.day, &b.text)));
    all.dedup();
    all
}

/// What Move has for a day; `today` adds what only today can say.
fn move_lines(t: &move_types::Today, today: bool, past: bool) -> Vec<String> {
    let mut lines = Vec::new();
    match (&t.workout, &t.gym_rest) {
        (Some(w), _) if w.title.is_empty() => lines.push("Workout logged".to_owned()),
        (Some(w), _) => lines.push(format!("Workout logged: {}", w.title)),
        (None, Some(event)) => lines.push(format!("No gym: {event}")),
        (None, None) if t.planned_today && past => {
            lines.push("Planned gym day, nothing logged".to_owned());
        }
        (None, None) if t.planned_today => lines.push("Gym day".to_owned()),
        (None, None) => lines.push("No gym planned".to_owned()),
    }
    if today {
        lines.push(format!(
            "{} of {} sessions this week",
            t.week_sessions, t.week_target
        ));
        if !t.measure_due.is_empty() {
            lines.push(format!("To measure: {}", t.measure_due.join(", ")));
        }
    }
    if today || past {
        lines.push(match t.food_entries {
            0 => "No food logged".to_owned(),
            1 => "1 food logged".to_owned(),
            n => format!("{n} foods logged"),
        });
    }
    lines
}

fn learn_lines(home: &learn_types::Home) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(event) = &home.away {
        lines.push(format!("Away: {event}"));
    }
    lines.push(match home.due {
        0 => "No reviews due".to_owned(),
        1 => "1 question to review".to_owned(),
        n => format!("{n} questions to review"),
    });
    if let Some(next) = &home.next {
        lines.push(format!("Next lesson: {}", next.lesson_title));
    }
    lines
}

/// One app's lines with the way into it.
fn row(
    name: &'static str,
    icon: Icon,
    lines: Option<Result<Vec<String>, String>>,
    open: impl Fn() + Send + Sync + 'static,
) -> impl IntoView {
    let body = match lines {
        None => view! { <p class=MUTED>"Loading…"</p> }.into_any(),
        Some(Err(why)) => view! { <p class=HINT>{format!("Not available: {why}")}</p> }.into_any(),
        Some(Ok(lines)) => view! {
            <ul class="grid gap-0.5 text-sm">
                {lines.into_iter().map(|l| view! { <li class="break-words">{l}</li> }).collect_view()}
            </ul>
        }
        .into_any(),
    };
    view! {
        <li class="flex items-start justify-between gap-3 border-t border-line py-3 first:border-t-0 first:pt-0">
            <div class="grid min-w-0 gap-1">
                <h3 class="flex items-center gap-1.5 text-sm font-semibold"><Lucide icon size=15 />{name}</h3>
                {body}
            </div>
            <Button variant=Variant::Secondary size=Size::Sm label=format!("Open {name}") on_click=Callback::new(move |_| open())>"Open"</Button>
        </li>
    }
}

#[component]
pub fn FromApps(report: Loaded<Dashboard>) -> impl IntoView {
    let app = state();
    let moves = load::<move_types::Today, _>("move_today", move || {
        app.fresh.track();
        json!({ "date": app.day.get() })
    });
    let learn = load::<learn_types::Home, _>("learn_home", move || {
        app.fresh.track();
        json!({ "today": app.today.get() })
    });
    let spent = load::<DaySummary, _>("day_summary", move || {
        app.fresh.track();
        NoArgs {}
    });
    let is_today = move || app.day.get() == app.today.get();
    let move_row = move || {
        let (day, today) = (app.day.get(), app.today.get());
        // The day before's answer is not this day's.
        let lines = moves
            .data
            .get()
            .filter(|r| r.as_ref().map_or(true, |t| t.date == day))
            .map(|r| r.map(|t| move_lines(&t, day == today, day < today)));
        row("Move", Icon::Activity, lines, move || {
            open_move(moves::Tab::Today)
        })
    };
    let money_row = move || {
        let day = app.day.get();
        let lines = report.data.get().map(|r| {
            r.map(|report| {
                let mut lines: Vec<String> = dues(&report)
                    .into_iter()
                    .filter(|d| d.day == day)
                    .map(|d| format!("Due: {}", d.text))
                    .collect();
                if lines.is_empty() {
                    lines.push("Nothing due".to_owned());
                }
                if is_today()
                    && let Some(Ok(summary)) = spent.data.get()
                {
                    lines.extend(summary.totals.iter().map(|t| {
                        format!(
                            "Spent {} of {} for today",
                            money(t.spent, &t.currency),
                            money(t.allowance, &t.currency)
                        )
                    }));
                }
                lines
            })
        });
        row("Money", Icon::Wallet, lines, || open_money(Tab::Overview))
    };
    let learn_row = move || {
        is_today().then(|| {
            let lines = learn.data.get().map(|r| r.map(|home| learn_lines(&home)));
            row("Learn", Icon::GraduationCap, lines, open_learn)
        })
    };
    view! {
        <Card>
            <CardHeader>
                <CardTitle level=Heading::H2>"From your apps"</CardTitle>
            </CardHeader>
            <ul class="m-0 list-none p-0">
                {move_row}
                {money_row}
                {learn_row}
            </ul>
        </Card>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_says_why_there_is_no_gym() {
        let mut day = move_types::Today {
            planned_today: true,
            week_target: 3,
            ..Default::default()
        };
        assert_eq!(move_lines(&day, false, false), ["Gym day"]);
        assert_eq!(
            move_lines(&day, false, true),
            ["Planned gym day, nothing logged", "No food logged"]
        );
        day.planned_today = false;
        day.gym_rest = Some("In Lithuania".into());
        assert_eq!(
            move_lines(&day, true, false),
            [
                "No gym: In Lithuania",
                "0 of 3 sessions this week",
                "No food logged"
            ]
        );
    }
}
