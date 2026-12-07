//! Move → Plan & watch → what the watch recorded, read the way a coach
//! would: the last week against the three before it, training minutes a
//! week by kind of exercise, and steps, sleep, pulse and energy day by
//! day. Every figure is the watch's own; nothing here is estimated.

use leptos::prelude::*;
use move_types::{Watch, WatchDay, WatchSession, number};

use super::viz::{FIGURE_TITLE, METERS, Meter, share_of};
use super::{day_label, shift_day};
use crate::ds::charts::{BarChart, Line, LineChart, Series, fmt};
use crate::ds::patterns::MUTED;
use crate::ds::{METRIC_STRIP, Metric, Tone};

/// The days shown, up to today.
const DAYS: usize = 28;

/// Minutes of exercise a week to reach: the World Health Organization's
/// 150 minutes of moderate activity.
const WEEK_MINUTES: f64 = 150.0;

/// Hours of sleep a night an adult needs at least.
const SLEEP_HOURS: f64 = 7.0;

/// The kinds of exercise the weeks are drawn in: name, colour, and what a
/// session's kind holds to be one. A kind keeps its colour whatever else
/// was done; everything else is "Other".
const SPORTS: [(&str, &str, &[&str]); 5] = [
    (
        "Strength",
        "var(--ds-chart-1)",
        &["strength", "weight", "calisthenics", "boot camp"],
    ),
    ("Walking and hiking", "var(--ds-chart-5)", &["walk", "hik"]),
    ("Running", "var(--ds-chart-4)", &["run"]),
    ("Cycling", "var(--ds-chart-2)", &["bik"]),
    ("Swimming", "var(--ds-chart-3)", &["swim"]),
];
const OTHER: (&str, &str) = ("Other", "var(--ds-chart-limit)");

/// Which of [`SPORTS`] a session's kind is; their count for "Other".
fn sport(kind: &str) -> usize {
    let kind = kind.to_lowercase();
    SPORTS
        .iter()
        .position(|(_, _, holds)| holds.iter().any(|word| kind.contains(word)))
        .unwrap_or(SPORTS.len())
}

fn sport_color(kind: &str) -> &'static str {
    SPORTS.get(sport(kind)).map_or(OTHER.1, |s| s.1)
}

/// "7 h 05" from minutes.
fn hours_text(minutes: f64) -> String {
    let minutes = minutes.round().max(0.0) as u32;
    format!("{} h {:02}", minutes / 60, minutes % 60)
}

/// "30 Nov" from a date: the day without its weekday.
fn short_day(date: &str) -> String {
    let label = day_label(date);
    label
        .split_once(' ')
        .map_or(label.clone(), |(_, rest)| rest.to_owned())
}

fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let values: Vec<f64> = values.collect();
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/// The last seven days' average of a figure, and that of the days before
/// them, over `days` (oldest first, `None` for a day without data).
fn week_against_before(
    days: &[Option<WatchDay>],
    pick: impl Fn(&WatchDay) -> Option<f64>,
) -> (Option<f64>, Option<f64>) {
    let cut = days.len().saturating_sub(7);
    let of = |days: &[Option<WatchDay>]| mean(days.iter().flatten().filter_map(&pick));
    (of(&days[cut..]), of(&days[..cut]))
}

/// How the week changed against before, as a chip: "+12%" in the colour
/// of better or worse (`up_is_good`), or nothing within five percent.
fn change(now: Option<f64>, before: Option<f64>, up_is_good: bool) -> Option<(Tone, String)> {
    let (now, before) = (now?, before.filter(|b| *b > 0.0)?);
    let percent = ((now - before) / before * 100.0).round();
    if percent.abs() < 5.0 {
        return None;
    }
    let tone = if (percent > 0.0) == up_is_good {
        Tone::Positive
    } else {
        Tone::Negative
    };
    let sign = if percent > 0.0 { "+" } else { "−" };
    Some((tone, format!("{sign}{}%", number(percent.abs()))))
}

/// One figure of the last week, with the weeks before under it.
fn figure(
    label: &'static str,
    days: &[Option<WatchDay>],
    pick: impl Fn(&WatchDay) -> Option<f64>,
    up_is_good: bool,
    text: impl Fn(f64) -> String,
) -> Option<AnyView> {
    let (now, before) = week_against_before(days, pick);
    let shown = now.or(before)?;
    let facts = match (now, before) {
        (Some(_), Some(before)) => vec![("Three weeks before".to_owned(), text(before))],
        (None, Some(_)) => vec![("Last seven days".to_owned(), "No data".to_owned())],
        _ => Vec::new(),
    };
    let chip = change(now, before, up_is_good);
    let shown = text(shown);
    Some(match chip {
        Some(chip) => {
            view! { <Metric label=label chip=chip facts=facts>{shown}</Metric> }.into_any()
        }
        None => view! { <Metric label=label facts=facts>{shown}</Metric> }.into_any(),
    })
}

/// The sessions of the last four weeks, kind by kind: how often, how
/// long, how far and at what pulse.
fn by_kind(sessions: &[WatchSession], since: &str) -> AnyView {
    struct Kind {
        name: String,
        times: u32,
        minutes: u32,
        km: f64,
        pulses: Vec<f64>,
    }
    let mut kinds: Vec<Kind> = Vec::new();
    for s in sessions.iter().filter(|s| s.date.as_str() >= since) {
        let at = match kinds.iter().position(|k| k.name == s.kind) {
            Some(at) => at,
            None => {
                kinds.push(Kind {
                    name: s.kind.clone(),
                    times: 0,
                    minutes: 0,
                    km: 0.0,
                    pulses: Vec::new(),
                });
                kinds.len() - 1
            }
        };
        let kind = &mut kinds[at];
        kind.times += 1;
        kind.minutes += s.minutes;
        kind.km += s.distance_km.unwrap_or(0.0);
        kind.pulses.extend(s.avg_hr.map(f64::from));
    }
    kinds.sort_by_key(|k| std::cmp::Reverse(k.minutes));
    let most = kinds.first().map_or(1, |k| k.minutes);
    kinds
        .into_iter()
        .map(|k| {
            let mut value = format!("{}× · {}", k.times, hours_text(f64::from(k.minutes)));
            if k.km > 0.0 {
                value.push_str(&format!(" · {} km", number((k.km * 10.0).round() / 10.0)));
            }
            if let Some(pulse) = mean(k.pulses.into_iter()) {
                value.push_str(&format!(" · {} bpm", number(pulse.round())));
            }
            view! {
                <Meter
                    label=k.name.clone()
                    value=value
                    share=share_of(f64::from(k.minutes), f64::from(most))
                    color=sport_color(&k.name)
                    dot=true
                />
            }
        })
        .collect_view()
        .into_any()
}

/// Everything the watch recorded up to `today`, as figures and charts.
pub fn figures(w: &Watch, today: &str) -> AnyView {
    if w.days.is_empty() && w.sessions.is_empty() {
        return view! { <p class=MUTED>"No watch data yet."</p> }.into_any();
    }
    // The four weeks up to today, oldest first, a gap where a day has none.
    let dates: Vec<String> = (0..DAYS)
        .rev()
        .map(|back| shift_day(today, -(back as i64)))
        .collect();
    let days: Vec<Option<WatchDay>> = dates
        .iter()
        .map(|date| w.days.iter().find(|d| d.date == *date).cloned())
        .collect();
    let categories: Vec<String> = dates
        .iter()
        .map(|d| {
            d.rsplit('-')
                .next()
                .unwrap_or(d)
                .trim_start_matches('0')
                .to_owned()
        })
        .collect();
    let titles: Vec<String> = dates.iter().map(|d| day_label(d)).collect();
    let column = |pick: &dyn Fn(&WatchDay) -> Option<f64>| -> Vec<Option<f64>> {
        days.iter().map(|d| d.as_ref().and_then(pick)).collect()
    };
    let has = |values: &[Option<f64>]| values.iter().any(Option::is_some);
    let colored = |index: usize, key: &str, label: &str, values: Vec<Option<f64>>, color: &str| {
        let mut series = Series::new(index, key, label, values);
        series.color = color.to_owned();
        series
    };
    let dashed = |key: &str, label: &str, value: f64, count: usize| {
        colored(9, key, label, vec![Some(value); count], OTHER.1).line(Line::Dashed)
    };

    // ---- the week against before ----
    let this_week = w.weeks.last();
    let week_minutes: u32 = this_week.map_or(0, |week| week.kinds.iter().map(|k| k.1).sum());
    let training = this_week.map(|week| {
        let reached = f64::from(week_minutes) >= WEEK_MINUTES;
        let chip = (
            if reached {
                Tone::Positive
            } else {
                Tone::Neutral
            },
            if reached {
                "Reached".to_owned()
            } else {
                format!(
                    "{} min to go",
                    number(WEEK_MINUTES - f64::from(week_minutes))
                )
            },
        );
        view! {
            <Metric
                label="Exercise this week"
                chip=chip
                facts=vec![
                    ("Sessions".to_owned(), week.sessions.to_string()),
                    ("Aim".to_owned(), format!("{} min", number(WEEK_MINUTES))),
                ]
            >
                {format!("{week_minutes} min")}
            </Metric>
        }
        .into_any()
    });
    let strip = [
        training,
        figure(
            "Steps a day",
            &days,
            |d| d.steps.map(f64::from),
            true,
            |v| number(v.round()),
        ),
        figure(
            "Sleep a night",
            &days,
            |d| d.sleep_minutes.map(f64::from),
            true,
            hours_text,
        ),
        figure(
            "Resting pulse",
            &days,
            |d| d.resting_hr.map(f64::from),
            false,
            |v| format!("{} bpm", number(v.round())),
        ),
        figure(
            "Active energy a day",
            &days,
            |d| d.active_kcal,
            true,
            |v| format!("{} kcal", number(v.round())),
        ),
        figure(
            "Distance a day",
            &days,
            |d| d.distance_km,
            true,
            |v| format!("{} km", number((v * 10.0).round() / 10.0)),
        ),
        figure(
            "Heart rate variability",
            &days,
            |d| d.hrv_ms,
            true,
            |v| format!("{} ms", number(v.round())),
        ),
    ]
    .into_iter()
    .flatten()
    .collect_view();

    // ---- training, week by week ----
    let trained = w.weeks.iter().any(|week| week.sessions > 0);
    let weeks = trained.then(|| {
        let names: Vec<(&str, &str)> = SPORTS
            .iter()
            .map(|(name, color, _)| (*name, *color))
            .chain([OTHER])
            .collect();
        let series: Vec<Series> = names
            .iter()
            .enumerate()
            .map(|(i, (name, color))| {
                let values = w
                    .weeks
                    .iter()
                    .map(|week| {
                        let minutes: u32 = week
                            .kinds
                            .iter()
                            .filter(|(kind, _)| sport(kind) == i)
                            .map(|k| k.1)
                            .sum();
                        (minutes > 0).then(|| f64::from(minutes))
                    })
                    .collect();
                colored(i, name, name, values, color)
            })
            .filter(|s| has(&s.values))
            .collect();
        let starts: Vec<String> = w.weeks.iter().map(|week| short_day(&week.start)).collect();
        let since = shift_day(today, -(DAYS as i64 - 1));
        view! {
            <div class="grid gap-1">
                <span class=FIGURE_TITLE>"Exercise a week, in minutes"</span>
                <BarChart
                    categories=starts.clone()
                    titles=starts.iter().map(|s| format!("Week of {s}")).collect()
                    series=series
                    lines=vec![dashed("aim", "150 min a week", WEEK_MINUTES, w.weeks.len())]
                    stacked=true
                    format=fmt(|v| format!("{} min", number(v.round())))
                    height=240
                    y_axis_width=56
                    label_every=2
                    partial_last=true
                    table=true
                    label="Minutes of exercise a week, by kind, the last twelve weeks".to_owned()
                />
            </div>
            <div class="grid gap-3">
                <span class=FIGURE_TITLE>"The last four weeks, by kind of exercise"</span>
                <div class=METERS>{by_kind(&w.sessions, &since)}</div>
            </div>
        }
    });

    // ---- day by day ----
    let steps = column(&|d| d.steps.map(f64::from));
    let steps_chart = has(&steps).then(|| {
        let usual = mean(steps.iter().flatten().copied()).unwrap_or(0.0).round();
        view! {
            <div class="grid gap-1">
                <span class=FIGURE_TITLE>"Steps a day"</span>
                <BarChart
                    categories=categories.clone()
                    titles=titles.clone()
                    series=vec![colored(0, "steps", "Steps", steps, "var(--ds-chart-5)")]
                    lines=vec![dashed("usual", "Your average", usual, DAYS)]
                    format=fmt(|v| number(v.round()))
                    height=200
                    y_axis_width=56
                    label_every=2
                    table=true
                    label="Steps a day, the last four weeks".to_owned()
                />
            </div>
        }
    });
    let hours = |pick: &dyn Fn(&WatchDay) -> Option<u32>| -> Vec<Option<f64>> {
        days.iter()
            .map(|d| d.as_ref().and_then(pick).map(|m| f64::from(m) / 60.0))
            .collect()
    };
    let staged = |d: &WatchDay| {
        d.deep_minutes.is_some() || d.rem_minutes.is_some() || d.light_minutes.is_some()
    };
    let sleep = [
        colored(
            0,
            "deep",
            "Deep",
            hours(&|d| d.deep_minutes),
            "var(--ds-chart-1)",
        ),
        colored(
            1,
            "rem",
            "REM",
            hours(&|d| d.rem_minutes),
            "var(--ds-chart-3)",
        ),
        colored(
            2,
            "light",
            "Light",
            hours(&|d| d.light_minutes),
            "var(--ds-chart-5)",
        ),
        colored(3, "awake", "Awake", hours(&|d| d.awake_minutes), OTHER.1),
        // A night the watch did not tell into stages: its whole length.
        colored(
            4,
            "asleep",
            "Asleep",
            hours(&|d| d.sleep_minutes.filter(|_| !staged(d))),
            "var(--ds-chart-1)",
        ),
    ];
    let sleep: Vec<Series> = sleep.into_iter().filter(|s| has(&s.values)).collect();
    let sleep_chart = (!sleep.is_empty()).then(|| {
        view! {
            <div class="grid gap-1">
                <span class=FIGURE_TITLE>"Sleep a night, in hours"</span>
                <BarChart
                    categories=categories.clone()
                    titles=titles.clone()
                    series=sleep
                    lines=vec![dashed("need", "7 hours", SLEEP_HOURS, DAYS)]
                    stacked=true
                    format=fmt(|v| hours_text(v * 60.0))
                    height=220
                    y_axis_width=56
                    label_every=2
                    table=true
                    label="Sleep a night by stage, the last four weeks".to_owned()
                />
            </div>
        }
    });
    let pulse = column(&|d| d.resting_hr.map(f64::from));
    let pulse_chart = has(&pulse).then(|| view! {
        <div class="grid gap-1">
            <span class=FIGURE_TITLE>"Resting pulse, beats a minute"</span>
            <LineChart
                categories=categories.clone()
                titles=titles.clone()
                series=vec![colored(0, "pulse", "Resting pulse", pulse, "var(--ds-chart-4)").line(Line::Straight)]
                format=fmt(|v| format!("{} bpm", number(v.round())))
                height=180
                y_axis_width=56
                label_every=2
                table=true
                label="Resting pulse, the last four weeks".to_owned()
            />
        </div>
    });
    let hrv = column(&|d| d.hrv_ms);
    let hrv_chart = has(&hrv).then(|| view! {
        <div class="grid gap-1">
            <span class=FIGURE_TITLE>"Heart rate variability, milliseconds"</span>
            <LineChart
                categories=categories.clone()
                titles=titles.clone()
                series=vec![colored(0, "hrv", "Heart rate variability", hrv, "var(--ds-chart-3)").line(Line::Straight)]
                format=fmt(|v| format!("{} ms", number(v.round())))
                height=180
                y_axis_width=56
                label_every=2
                table=true
                label="Heart rate variability, the last four weeks".to_owned()
            />
        </div>
    });
    let active = column(&|d| d.active_kcal);
    let total = column(&|d| d.total_kcal);
    let energy_chart = has(&active).then(|| {
        let lines = if has(&total) {
            vec![
                colored(
                    1,
                    "total",
                    "All day, resting included",
                    total,
                    "var(--ds-chart-1)",
                )
                .line(Line::Straight),
            ]
        } else {
            Vec::new()
        };
        view! {
            <div class="grid gap-1">
                <span class=FIGURE_TITLE>"Energy spent a day, in kilocalories"</span>
                <BarChart
                    categories=categories.clone()
                    titles=titles.clone()
                    series=vec![colored(0, "active", "Active", active, "var(--ds-chart-6)")]
                    lines=lines
                    format=fmt(|v| format!("{} kcal", number(v.round())))
                    height=200
                    y_axis_width=64
                    label_every=2
                    table=true
                    label="Energy spent a day, the last four weeks".to_owned()
                />
            </div>
        }
    });
    view! {
        <div class="grid gap-8">
            <div class=METRIC_STRIP>{strip}</div>
            {weeks}
            {steps_chart}
            {sleep_chart}
            {pulse_chart}
            {hrv_chart}
            {energy_chart}
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_drawn_as_its_sport() {
        assert_eq!(sport("Strength training"), 0);
        assert_eq!(sport("Weightlifting"), 0);
        assert_eq!(sport("Walking"), 1);
        assert_eq!(sport("Hiking"), 1);
        assert_eq!(sport("Running treadmill"), 2);
        assert_eq!(sport("Biking stationary"), 3);
        assert_eq!(sport("Swimming pool"), 4);
        assert_eq!(sport("Yoga"), SPORTS.len());
        assert_eq!(sport_color("Yoga"), OTHER.1);
        assert_ne!(sport_color("Walking"), sport_color("Running"));
    }

    #[test]
    fn the_week_is_read_against_the_weeks_before() {
        let day = |steps: u32| {
            Some(WatchDay {
                steps: Some(steps),
                ..WatchDay::default()
            })
        };
        // Three weeks at 8000, a gap, then a week at 10000.
        let mut days: Vec<Option<WatchDay>> = vec![day(8000); 20];
        days.push(None);
        days.extend(vec![day(10_000); 7]);
        let (now, before) = week_against_before(&days, |d| d.steps.map(f64::from));
        assert_eq!((now, before), (Some(10_000.0), Some(8000.0)));
        assert_eq!(
            change(now, before, true),
            Some((Tone::Positive, "+25%".to_owned()))
        );
        // A pulse going up is the wrong way.
        assert_eq!(
            change(Some(62.0), Some(56.0), false),
            Some((Tone::Negative, "+11%".to_owned()))
        );
        assert_eq!(change(Some(58.0), Some(56.0), false), None);
        assert_eq!(change(Some(58.0), None, false), None);
        // No sleep recorded at all: nothing to read.
        assert_eq!(
            week_against_before(&days, |d| d.sleep_minutes.map(f64::from)),
            (None, None)
        );
        assert_eq!(hours_text(431.0), "7 h 11");
        assert_eq!(short_day("2026-11-30"), "30 Nov");
    }
}
