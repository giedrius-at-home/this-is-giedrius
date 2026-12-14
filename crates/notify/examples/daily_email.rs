//! The daily email with made-up figures, as one HTML file to look at:
//! `cargo run -p this-is-giedrius-notify --example daily_email -- out.html`.
//! The charts are drawn as they are for a real email and put in the page
//! as data; the layout is one the persona could have made.

use base64::Engine;
use this_is_giedrius_core::spending_email::daily::{self, Content};
use this_is_giedrius_notify::chart;
use this_is_giedrius_types::notify::{
    BriefFacts, BriefSettings, CalloutTone, ChartColor, ChartKind, ChartLine, ChartSeries,
    EmailBlock, EmailChart, EmailLayout, EmailStat, Palette,
};

fn series(name: &str, color: ChartColor, line: ChartLine, values: Vec<Option<f64>>) -> ChartSeries {
    ChartSeries {
        name: name.into(),
        values,
        color,
        line,
    }
}

fn all(values: &[f64]) -> Vec<Option<f64>> {
    values.iter().copied().map(Some).collect()
}

fn dates(from: u32, to: u32) -> Vec<String> {
    (from..=to).map(|d| format!("{d} Dec")).collect()
}

fn charts() -> Vec<EmailChart> {
    let euro = |id: &str, title: &str, description: &str, kind| EmailChart {
        id: id.into(),
        title: title.into(),
        description: description.into(),
        kind,
        prefix: "€".into(),
        ..EmailChart::default()
    };
    let today = 14_usize;
    let spent: Vec<f64> = (1..=today)
        .scan(0.0, |sum, d| {
            *sum += 22.0 + f64::from((d * 7 % 5) as u32) * 14.0;
            Some(*sum)
        })
        .collect();
    let now = spent[today - 1];
    let end = now / today as f64 * 31.0;
    let six = ["Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
        .map(String::from)
        .to_vec();
    let weeks: Vec<String> = [
        "28 Sep", "5 Oct", "12 Oct", "19 Oct", "26 Oct", "2 Nov", "9 Nov", "16 Nov", "23 Nov",
        "30 Nov", "7 Dec", "14 Dec",
    ]
    .map(String::from)
    .to_vec();
    let month: Vec<String> = (17..=30)
        .map(|d| format!("{d} Nov"))
        .chain(dates(1, 14))
        .collect();
    let wave = |base: f64, swing: f64, step: usize| -> Vec<Option<f64>> {
        (0..28)
            .map(|i| Some(base + swing * (((i * step) % 9) as f64 - 4.0) / 4.0))
            .collect()
    };
    let steps = wave(8600.0, 3900.0, 4);
    let mean = steps.iter().flatten().sum::<f64>() / 28.0;
    vec![
        EmailChart {
            labels: (1..=31).map(|d| d.to_string()).collect(),
            series: vec![
                series(
                    "Actual",
                    ChartColor::One,
                    ChartLine::Step,
                    (0..31).map(|d| spent.get(d).copied()).collect(),
                ),
                series(
                    "Projected",
                    ChartColor::Over,
                    ChartLine::Straight,
                    (1..=31)
                        .map(|d| {
                            (d >= today).then(|| {
                                now + (end - now) * (d - today) as f64 / (31 - today) as f64
                            })
                        })
                        .collect(),
                ),
                series(
                    "Budget pace",
                    ChartColor::Fixed,
                    ChartLine::Straight,
                    (1..=31)
                        .map(|d| Some(1500.0 * f64::from(d) / 31.0))
                        .collect(),
                ),
                series(
                    "Budget",
                    ChartColor::Muted,
                    ChartLine::Dashed,
                    vec![Some(1500.0); 31],
                ),
            ],
            marker: Some((today - 1, "Today".into())),
            ..euro(
                "money_trajectory",
                "Your planned spending",
                "Budget groups and extra payments, day by day through the month.",
                ChartKind::Line,
            )
        },
        EmailChart {
            labels: [
                "Groceries",
                "Eating out",
                "Transport",
                "Fun",
                "Everything else",
            ]
            .map(String::from)
            .to_vec(),
            series: vec![
                series(
                    "Spent",
                    ChartColor::One,
                    ChartLine::Straight,
                    all(&[212.0, 164.0, 48.0, 61.0, 118.0]),
                ),
                series(
                    "Limit",
                    ChartColor::Limit,
                    ChartLine::Straight,
                    all(&[380.0, 120.0, 90.0, 150.0, 260.0]),
                ),
            ],
            notes: [
                "€212 of €380",
                "€164 of €120",
                "€48 of €90",
                "€61 of €150",
                "€118 of €260",
            ]
            .map(String::from)
            .to_vec(),
            ..euro(
                "money_groups",
                "Budget groups this month",
                "",
                ChartKind::Rows,
            )
        },
        EmailChart {
            labels: [
                "Tue 15 Dec",
                "Wed 16 Dec",
                "Thu 17 Dec",
                "Fri 18 Dec",
                "Sat 19 Dec",
                "Sun 20 Dec",
                "Mon 21 Dec",
            ]
            .map(String::from)
            .to_vec(),
            label_every: 1,
            stacked: true,
            series: vec![
                series(
                    "Habits",
                    ChartColor::One,
                    ChartLine::Straight,
                    all(&[21.0, 18.0, 24.0, 39.0, 46.0, 28.0, 19.0]),
                ),
                series(
                    "Planned payments and bills",
                    ChartColor::Four,
                    ChartLine::Straight,
                    all(&[0.0, 11.0, 0.0, 0.0, 0.0, 0.0, 49.0]),
                ),
            ],
            ..euro(
                "money_forecast",
                "Daily spending forecast",
                "The next seven days if your usual habits continue.",
                ChartKind::Bars,
            )
        },
        EmailChart {
            labels: ["14 Dec", "31 Dec", "31 Jan", "28 Feb"]
                .map(String::from)
                .to_vec(),
            label_every: 1,
            series: vec![
                series(
                    "Following plan",
                    ChartColor::One,
                    ChartLine::Smooth,
                    all(&[8200.0, 8420.0, 8900.0, 9380.0]),
                ),
                series(
                    "Current habits",
                    ChartColor::Two,
                    ChartLine::Smooth,
                    all(&[8200.0, 8310.0, 8560.0, 8790.0]),
                ),
                series(
                    "Estimated low",
                    ChartColor::Limit,
                    ChartLine::Smooth,
                    all(&[8200.0, 8150.0, 8180.0, 8200.0]),
                ),
                series(
                    "Estimated high",
                    ChartColor::Limit,
                    ChartLine::Smooth,
                    all(&[8200.0, 8460.0, 8930.0, 9370.0]),
                ),
            ],
            ..euro(
                "money_outlook",
                "Three-month outlook",
                "Where the balance is heading: the plan against your current habits.",
                ChartKind::Line,
            )
        },
        EmailChart {
            labels: six.clone(),
            label_every: 1,
            partial_last: true,
            series: vec![series(
                "Spent",
                ChartColor::One,
                ChartLine::Straight,
                all(&[1840.0, 2010.0, 1760.0, 1920.0, 2140.0, 690.0]),
            )],
            ..euro(
                "money_six_months",
                "The last six months",
                "Spending per month; this month so far is lighter.",
                ChartKind::Bars,
            )
        },
        EmailChart {
            labels: six,
            label_every: 1,
            partial_last: true,
            series: vec![
                series(
                    "Groceries",
                    ChartColor::One,
                    ChartLine::Smooth,
                    all(&[410.0, 432.0, 398.0, 441.0, 455.0, 212.0]),
                ),
                series(
                    "Eating out",
                    ChartColor::Two,
                    ChartLine::Smooth,
                    all(&[150.0, 210.0, 175.0, 230.0, 260.0, 164.0]),
                ),
                series(
                    "Fun",
                    ChartColor::Three,
                    ChartLine::Smooth,
                    all(&[120.0, 95.0, 180.0, 110.0, 140.0, 61.0]),
                ),
                series(
                    "Transport",
                    ChartColor::Four,
                    ChartLine::Smooth,
                    all(&[88.0, 92.0, 79.0, 95.0, 90.0, 48.0]),
                ),
            ],
            ..euro(
                "money_group_trends",
                "Spending groups, month by month",
                "The largest groups over the last six months.",
                ChartKind::Line,
            )
        },
        EmailChart {
            id: "move_gym_weeks".into(),
            title: "Gym visits a week".into(),
            description: "The last 12 weeks against the plan; weeks start on Monday.".into(),
            kind: ChartKind::Bars,
            labels: weeks.clone(),
            label_every: 2,
            partial_last: true,
            series: vec![series(
                "Visits",
                ChartColor::One,
                ChartLine::Straight,
                all(&[2.0, 3.0, 3.0, 1.0, 3.0, 2.0, 3.0, 4.0, 3.0, 2.0, 3.0, 1.0]),
            )],
            lines: vec![series(
                "Plan",
                ChartColor::Muted,
                ChartLine::Dashed,
                vec![Some(3.0); 12],
            )],
            ..EmailChart::default()
        },
        EmailChart {
            id: "move_exercise_weeks".into(),
            title: "Exercise a week, in minutes".into(),
            description: "The last twelve weeks by kind of exercise, from the watch.".into(),
            kind: ChartKind::Bars,
            stacked: true,
            labels: weeks,
            label_every: 2,
            partial_last: true,
            suffix: " min".into(),
            series: vec![
                series(
                    "Strength",
                    ChartColor::One,
                    ChartLine::Straight,
                    all(&[
                        110.0, 165.0, 170.0, 55.0, 160.0, 120.0, 175.0, 220.0, 150.0, 115.0, 165.0,
                        60.0,
                    ]),
                ),
                series(
                    "Walking",
                    ChartColor::Two,
                    ChartLine::Straight,
                    all(&[
                        60.0, 45.0, 80.0, 95.0, 40.0, 70.0, 55.0, 35.0, 90.0, 60.0, 50.0, 25.0,
                    ]),
                ),
                series(
                    "Cycling",
                    ChartColor::Three,
                    ChartLine::Straight,
                    all(&[
                        0.0, 40.0, 0.0, 30.0, 45.0, 0.0, 35.0, 0.0, 50.0, 0.0, 40.0, 0.0,
                    ]),
                ),
            ],
            lines: vec![series(
                "150 min a week",
                ChartColor::Muted,
                ChartLine::Dashed,
                vec![Some(150.0); 12],
            )],
            ..EmailChart::default()
        },
        EmailChart {
            id: "move_steps".into(),
            title: "Steps a day".into(),
            description: "The last four weeks, from the watch.".into(),
            kind: ChartKind::Bars,
            labels: month.clone(),
            label_every: 4,
            series: vec![series(
                "Steps",
                ChartColor::Five,
                ChartLine::Straight,
                steps,
            )],
            lines: vec![series(
                "Your average",
                ChartColor::Muted,
                ChartLine::Dashed,
                vec![Some(mean.round()); 28],
            )],
            ..EmailChart::default()
        },
        EmailChart {
            id: "move_sleep".into(),
            title: "Sleep a night, in hours".into(),
            description: "The last four weeks, from the watch.".into(),
            kind: ChartKind::Bars,
            labels: month.clone(),
            label_every: 4,
            suffix: " h".into(),
            series: vec![series(
                "Asleep",
                ChartColor::One,
                ChartLine::Straight,
                wave(7.1, 1.3, 5),
            )],
            lines: vec![series(
                "7 hours",
                ChartColor::Muted,
                ChartLine::Dashed,
                vec![Some(7.0); 28],
            )],
            ..EmailChart::default()
        },
        EmailChart {
            id: "move_pulse".into(),
            title: "Resting pulse, beats a minute".into(),
            description: "The last four weeks, from the watch.".into(),
            kind: ChartKind::Line,
            labels: month,
            label_every: 4,
            suffix: " bpm".into(),
            series: vec![series(
                "Resting pulse",
                ChartColor::Four,
                ChartLine::Straight,
                wave(56.0, 4.0, 2),
            )],
            ..EmailChart::default()
        },
        EmailChart {
            id: "move_weight".into(),
            title: "Weight".into(),
            description: "Each weigh-in, in kilograms.".into(),
            kind: ChartKind::Line,
            labels: [
                "2 Nov", "9 Nov", "16 Nov", "23 Nov", "30 Nov", "7 Dec", "14 Dec",
            ]
            .map(String::from)
            .to_vec(),
            label_every: 1,
            suffix: " kg".into(),
            series: vec![series(
                "Weight",
                ChartColor::One,
                ChartLine::Straight,
                all(&[82.4, 82.1, 81.6, 81.8, 81.2, 80.9, 80.6]),
            )],
            ..EmailChart::default()
        },
        EmailChart {
            id: "move_food_score".into(),
            title: "Food score, day by day".into(),
            description: "The last two weeks; a day with nothing logged has no bar.".into(),
            kind: ChartKind::Bars,
            labels: dates(1, 14),
            label_every: 2,
            series: vec![series(
                "Score",
                ChartColor::One,
                ChartLine::Straight,
                [
                    58.0, 62.0, 0.0, 49.0, 66.0, 71.0, 64.0, 0.0, 55.0, 68.0, 72.0, 75.0, 79.0,
                    83.0,
                ]
                .iter()
                .map(|v| (*v > 0.0).then_some(*v))
                .collect(),
            )],
            ..EmailChart::default()
        },
        EmailChart {
            id: "learn_days".into(),
            title: "Learning: the last two weeks".into(),
            description: "Steps finished and questions answered a day.".into(),
            kind: ChartKind::Bars,
            labels: dates(1, 14),
            label_every: 2,
            series: vec![series(
                "Steps",
                ChartColor::One,
                ChartLine::Straight,
                all(&[
                    0.0, 6.0, 9.0, 0.0, 0.0, 12.0, 4.0, 0.0, 7.0, 11.0, 8.0, 14.0, 9.0, 13.0,
                ]),
            )],
            ..EmailChart::default()
        },
    ]
}

fn heading(kicker: &str, text: &str) -> EmailBlock {
    EmailBlock::Heading {
        text: text.into(),
        kicker: kicker.into(),
    }
}

fn text(text: &str) -> EmailBlock {
    EmailBlock::Text { text: text.into() }
}

fn chart_block(id: &str) -> EmailBlock {
    EmailBlock::Chart { id: id.into() }
}

fn stat(label: &str, value: &str) -> EmailStat {
    EmailStat {
        label: label.into(),
        value: value.into(),
    }
}

fn layout() -> EmailLayout {
    EmailLayout {
        subject: "Rafael: eating out ate the plan, hombre".into(),
        headline: "Good gym, loud fork.".into(),
        tagline: "Monday in full: the money, the moves and the studying.".into(),
        blocks: vec![
            text(
                "Venga, the short version: the month is under last month's pace, the gym is on \
                 plan, the lessons are moving. And then there is eating out, already past its \
                 whole budget with half the month to go. Madre mía.",
            ),
            EmailBlock::Stats {
                items: vec![
                    stat("Left this month", "€412"),
                    stat("A day", "€24"),
                    stat("Spent yesterday", "€34"),
                ],
            },
            heading("Money", "Slower than last month, with one leak"),
            chart_block("money_trajectory"),
            text(
                "The blue steps under the grey pace line is what I like to see. The leak is one \
                 group, not the whole plan:",
            ),
            chart_block("money_groups"),
            EmailBlock::Callout {
                text: "Eating out is at €164 of €120. No takeaway this week, I mean it.".into(),
                tone: CalloutTone::Warn,
            },
            chart_block("money_forecast"),
            EmailBlock::List {
                items: vec![
                    "Wednesday: the phone bill, €11.".into(),
                    "Next Monday: the gym membership, €49.".into(),
                ],
            },
            heading("Savings", "Two roads to March"),
            chart_block("money_outlook"),
            text(
                "Same starting point, two endings. The gap between the blue line and the \
                 green one is what the habits cost.",
            ),
            chart_block("money_six_months"),
            chart_block("money_group_trends"),
            heading("Move", "The plan held, mostly"),
            EmailBlock::Stats {
                items: vec![
                    stat("Gym this week", "2 of 3"),
                    stat("Last session", "yesterday"),
                ],
            },
            chart_block("move_gym_weeks"),
            chart_block("move_exercise_weeks"),
            chart_block("move_steps"),
            chart_block("move_sleep"),
            chart_block("move_pulse"),
            chart_block("move_weight"),
            chart_block("move_food_score"),
            EmailBlock::Callout {
                text:
                    "Four days in a row of food scoring higher than the week before. Proud of you."
                        .into(),
                tone: CalloutTone::Good,
            },
            heading("Learn", "Six days, no gaps"),
            chart_block("learn_days"),
            text("Next up is the lesson on schedulers. Do it before dinner, not after."),
            EmailBlock::Quote {
                text: "Cook at home twice this week and the plan is back.".into(),
            },
        ],
    }
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "daily-email-sample.html".into());
    // "light" as the second word draws the app's light look.
    let dark = std::env::args().nth(2).as_deref() != Some("light");
    let content = Content {
        facts: BriefFacts {
            date: "2026-12-14".into(),
            weekday: "Monday".into(),
            ..BriefFacts::default()
        },
        warning: Vec::new(),
        charts: charts(),
    };
    let settings = BriefSettings {
        persona: this_is_giedrius_types::notify::Persona::Rafael,
        ..BriefSettings::default()
    };
    let message = daily::message(&layout(), &content, &settings, true, dark);
    let mut html = message.html_body.expect("the daily email has HTML");
    for image in &message.images {
        let png = chart::png(image, Palette::of(dark)).expect("a chart is drawn");
        let data = base64::engine::general_purpose::STANDARD.encode(png);
        html = html.replace(
            &format!("cid:{}", image.cid()),
            &format!("data:image/png;base64,{data}"),
        );
    }
    std::fs::write(&out, html).expect("the sample is written");
    println!("{out}");
}
