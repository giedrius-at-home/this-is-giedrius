//! What Move and Learn tell the daily email: their part of the state and
//! their charts, from each app's own log. The server and the Mac app pass
//! it to `Service::run_spending_email`.

use learn_types::Home;
use move_types::{Body, FoodDay, Today, Watch, WatchDay};
use this_is_giedrius_types::notify::{
    ChartColor, ChartKind, ChartLine, ChartSeries, EmailChart, StateTopic,
};

/// Courses in Learn's rows chart, at most.
const COURSES: usize = 8;
/// Days on the watch's day-by-day charts, as on Move's Watch page.
const WATCH_DAYS: u32 = 28;
/// Kinds of exercise with their own colour in the weeks chart; the rest
/// are "Other".
const SPORTS: usize = 4;
/// The week's aim in minutes of exercise and the night's in hours of
/// sleep, as Move's Watch page draws them.
const WEEK_MINUTES: f64 = 150.0;
const SLEEP_HOURS: f64 = 7.0;
/// Weigh-ins on the weight chart, at most.
const WEIGHTS: usize = 30;

fn short(date: &str, format: &str) -> String {
    date.parse::<jiff::civil::Date>()
        .map_or_else(|_| date.to_owned(), |d| d.strftime(format).to_string())
}

fn series(name: &str, color: ChartColor, line: ChartLine, values: Vec<Option<f64>>) -> ChartSeries {
    ChartSeries {
        name: name.into(),
        values,
        color,
        line,
    }
}

fn bars(name: &str, color: ChartColor, values: Vec<Option<f64>>) -> ChartSeries {
    series(name, color, ChartLine::Straight, values)
}

/// A level across the chart: a plan, an aim or an average.
fn level(name: &str, value: f64, len: usize) -> ChartSeries {
    series(
        name,
        ChartColor::Muted,
        ChartLine::Dashed,
        vec![Some(value); len],
    )
}

/// Today's "Gym visits a week".
fn gym_weeks(today: &Today) -> EmailChart {
    EmailChart {
        id: "move_gym_weeks".into(),
        title: "Gym visits a week".into(),
        description: "The last 12 weeks against the plan; weeks start on Monday.".into(),
        about: "Gym visits in each of the last twelve weeks against the weekly plan; the last \
                bar is this week so far"
            .into(),
        kind: ChartKind::Bars,
        labels: today
            .weeks
            .iter()
            .map(|w| short(&w.start, "%-d %b"))
            .collect(),
        series: vec![bars(
            "Visits",
            ChartColor::One,
            today
                .weeks
                .iter()
                .map(|w| Some(f64::from(w.sessions)))
                .collect(),
        )],
        lines: if today.week_target > 0 {
            vec![level(
                "Plan",
                f64::from(today.week_target),
                today.weeks.len(),
            )]
        } else {
            Vec::new()
        },
        partial_last: true,
        label_every: 2,
        ..EmailChart::default()
    }
}

/// Food's "Score, day by day".
fn food_scores(food: &FoodDay) -> EmailChart {
    EmailChart {
        id: "move_food_score".into(),
        title: "Food score, day by day".into(),
        description: "The last two weeks; a day with nothing logged has no bar.".into(),
        about: "The score out of a hundred of each of the last fourteen days of food; a day \
                with nothing logged has no bar"
            .into(),
        kind: ChartKind::Bars,
        labels: food
            .history
            .iter()
            .map(|d| short(&d.date, "%-d %b"))
            .collect(),
        series: vec![bars(
            "Score",
            ChartColor::One,
            food.history
                .iter()
                .map(|d| d.score.map(f64::from))
                .collect(),
        )],
        label_every: 2,
        ..EmailChart::default()
    }
}

/// The watch's "Exercise a week, in minutes": a bar a week, stacked by
/// kind of exercise, against 150 minutes.
fn exercise_weeks(watch: &Watch) -> EmailChart {
    let mut totals: Vec<(String, u32)> = Vec::new();
    for (kind, minutes) in watch.weeks.iter().flat_map(|w| &w.kinds) {
        match totals.iter_mut().find(|t| &t.0 == kind) {
            Some(total) => total.1 += minutes,
            None => totals.push((kind.clone(), *minutes)),
        }
    }
    totals.sort_by_key(|t| std::cmp::Reverse(t.1));
    let named: Vec<String> = totals.iter().take(SPORTS).map(|t| t.0.clone()).collect();
    let minutes = |pick: &dyn Fn(&str) -> bool| -> Vec<Option<f64>> {
        watch
            .weeks
            .iter()
            .map(|week| {
                let sum: u32 = week.kinds.iter().filter(|k| pick(&k.0)).map(|k| k.1).sum();
                (sum > 0).then(|| f64::from(sum))
            })
            .collect()
    };
    let mut stacks: Vec<ChartSeries> = named
        .iter()
        .enumerate()
        .map(|(i, kind)| bars(kind, ChartColor::nth(i), minutes(&|k| k == kind)))
        .collect();
    if totals.len() > SPORTS {
        stacks.push(bars(
            "Other",
            ChartColor::Fixed,
            minutes(&|k| !named.iter().any(|n| n == k)),
        ));
    }
    EmailChart {
        id: "move_exercise_weeks".into(),
        title: "Exercise a week, in minutes".into(),
        description: "The last twelve weeks by kind of exercise, from the watch.".into(),
        about: "Minutes of exercise the watch recorded in each of the last twelve weeks, by \
                kind of exercise, against 150 minutes a week; the last bar is this week so far"
            .into(),
        kind: ChartKind::Bars,
        stacked: true,
        labels: watch
            .weeks
            .iter()
            .map(|w| short(&w.start, "%-d %b"))
            .collect(),
        series: stacks,
        lines: vec![level("150 min a week", WEEK_MINUTES, watch.weeks.len())],
        partial_last: true,
        label_every: 2,
        suffix: " min".into(),
        ..EmailChart::default()
    }
}

/// One of the watch's day-by-day charts over `days`, oldest first.
fn watch_days(days: &[&WatchDay], id: &str, title: &str, about: &str, suffix: &str) -> EmailChart {
    EmailChart {
        id: id.into(),
        title: title.into(),
        description: "The last four weeks, from the watch.".into(),
        about: about.into(),
        labels: days.iter().map(|d| short(&d.date, "%-d %b")).collect(),
        label_every: 4,
        suffix: suffix.into(),
        ..EmailChart::default()
    }
}

fn mean(values: &[Option<f64>]) -> Option<f64> {
    let known: Vec<f64> = values.iter().flatten().copied().collect();
    (!known.is_empty()).then(|| known.iter().sum::<f64>() / known.len() as f64)
}

/// The watch's charts: exercise a week, and steps, sleep and resting
/// pulse day by day.
fn watch_charts(watch: &Watch) -> Vec<EmailChart> {
    // Newest first in the log; oldest first on a chart.
    let days: Vec<&WatchDay> = watch.days.iter().rev().collect();
    let column = |pick: &dyn Fn(&WatchDay) -> Option<f64>| -> Vec<Option<f64>> {
        days.iter().map(|d| pick(d)).collect()
    };
    let steps = column(&|d| d.steps.map(f64::from));
    let sleep = column(&|d| d.sleep_minutes.map(|m| f64::from(m) / 60.0));
    let pulse = column(&|d| d.resting_hr.map(f64::from));
    let usual = mean(&steps).unwrap_or(0.0).round();
    vec![
        exercise_weeks(watch),
        EmailChart {
            kind: ChartKind::Bars,
            series: vec![bars("Steps", ChartColor::Five, steps)],
            lines: vec![level("Your average", usual, days.len())],
            ..watch_days(
                &days,
                "move_steps",
                "Steps a day",
                "Steps on the watch on each of the last twenty-eight days, against their average",
                "",
            )
        },
        EmailChart {
            kind: ChartKind::Bars,
            series: vec![bars("Asleep", ChartColor::One, sleep)],
            lines: vec![level("7 hours", SLEEP_HOURS, days.len())],
            ..watch_days(
                &days,
                "move_sleep",
                "Sleep a night, in hours",
                "Hours asleep on each of the last twenty-eight nights, against seven hours",
                " h",
            )
        },
        EmailChart {
            kind: ChartKind::Line,
            series: vec![series(
                "Resting pulse",
                ChartColor::Four,
                ChartLine::Straight,
                pulse,
            )],
            ..watch_days(
                &days,
                "move_pulse",
                "Resting pulse, beats a minute",
                "The resting pulse the watch measured on each of the last twenty-eight days",
                " bpm",
            )
        },
    ]
}

/// Body's "Weight": each weigh-in, oldest first.
fn weight(body: &Body) -> EmailChart {
    let mut weights: Vec<_> = body
        .measurements
        .iter()
        .filter(|m| m.kind.eq_ignore_ascii_case("weight"))
        .take(WEIGHTS)
        .collect();
    weights.reverse();
    EmailChart {
        id: "move_weight".into(),
        title: "Weight".into(),
        description: "Each weigh-in, in kilograms.".into(),
        about: "Body weight at each of the latest weigh-ins, oldest first".into(),
        kind: ChartKind::Line,
        labels: weights.iter().map(|m| short(&m.date, "%-d %b")).collect(),
        label_every: (weights.len() / 6).max(1),
        series: vec![series(
            "Weight",
            ChartColor::One,
            ChartLine::Straight,
            weights.iter().map(|m| Some(m.value)).collect(),
        )],
        suffix: " kg".into(),
        ..EmailChart::default()
    }
}

/// Move's charts on `date`, each as Move itself draws it: the gym weeks
/// (Today), the food scores (Food), the watch's weeks and days (Watch) and
/// the weight (Body). One whose figures cannot be read, or that has
/// nothing to show, is left out.
pub fn move_charts(moves: &move_core::Service, date: &str) -> Vec<EmailChart> {
    let mut charts = Vec::new();
    match moves.today(date) {
        Ok(today) => charts.push(gym_weeks(&today)),
        Err(why) => eprintln!("daily email: no gym chart ({why})"),
    }
    match moves.food_day(date) {
        Ok(food) => charts.push(food_scores(&food)),
        Err(why) => eprintln!("daily email: no food chart ({why})"),
    }
    match moves.watch(WATCH_DAYS, date) {
        Ok(watch) => charts.extend(watch_charts(&watch)),
        Err(why) => eprintln!("daily email: no watch charts ({why})"),
    }
    match moves.body() {
        Ok(body) => charts.push(weight(&body)),
        Err(why) => eprintln!("daily email: no weight chart ({why})"),
    }
    charts.retain(|c| c.has_data() && c.labels.len() > 1);
    charts
}

fn of(done: u32, all: u32, what: &str) -> String {
    format!("{done} of {all} {what}")
}

/// Learn's state from its home page: totals, the streak, what is due and
/// next, and each course under way.
pub fn learn_state(home: &Home) -> Vec<StateTopic> {
    if home.lessons == 0 {
        return Vec::new();
    }
    let mut lines = vec![format!(
        "Lessons done: {}.",
        of(home.lessons_done, home.lessons, "in the whole curriculum")
    )];
    if let Some(event) = &home.away {
        lines.push(format!(
            "Away from home ({event}): a day without study breaks no streak."
        ));
    }
    lines.push(match home.streak {
        0 if home.away.is_some() => "No streak to keep.".to_owned(),
        0 => "No streak: nothing was done today or yesterday.".to_owned(),
        1 => "Streak: 1 day with something done.".to_owned(),
        n => format!("Streak: {n} days in a row with something done."),
    });
    let today = home.days.last().map_or(0, |d| d.steps);
    lines.push(format!(
        "Steps finished and questions answered today: {today}."
    ));
    lines.push(format!("Questions due for review today: {}.", home.due));
    if let Some(next) = &home.next {
        lines.push(format!(
            "Next up: \"{}\" in {} ({}).",
            next.lesson_title,
            next.course_title,
            of(next.reached, next.steps, "steps seen")
        ));
    }
    let mut out = vec![StateTopic {
        topic: "Learning".into(),
        lines,
    }];
    let courses: Vec<String> = home
        .stages
        .iter()
        .flat_map(|s| &s.courses)
        .filter(|c| c.lessons_done > 0 || c.milestones_done > 0)
        .map(|c| {
            let mut line = format!("{}: {}", c.title, of(c.lessons_done, c.lessons, "lessons"));
            if c.milestones > 0 {
                line.push_str(&format!(
                    ", {} of its build \"{}\"",
                    of(c.milestones_done, c.milestones, "milestones"),
                    c.build
                ));
            }
            line + "."
        })
        .collect();
    if !courses.is_empty() {
        out.push(StateTopic {
            topic: "Courses under way".into(),
            lines: courses,
        });
    }
    out
}

/// Learn's charts: the home page's "The last two weeks", and the courses
/// under way against their lessons.
pub fn learn_charts(home: &Home) -> Vec<EmailChart> {
    let mut courses: Vec<_> = home
        .stages
        .iter()
        .flat_map(|s| &s.courses)
        .filter(|c| c.lessons > 0 && c.lessons_done > 0)
        .collect();
    courses.sort_by_key(|c| std::cmp::Reverse(c.lessons_done));
    courses.truncate(COURSES);
    vec![
        EmailChart {
            id: "learn_days".into(),
            title: "Learning: the last two weeks".into(),
            description: "Steps finished and questions answered a day.".into(),
            about: "Steps finished and questions answered in Learn on each of the last \
                    fourteen days"
                .into(),
            kind: ChartKind::Bars,
            labels: home.days.iter().map(|d| short(&d.date, "%-d %b")).collect(),
            label_every: 2,
            series: vec![bars(
                "Steps",
                ChartColor::One,
                home.days.iter().map(|d| Some(f64::from(d.steps))).collect(),
            )],
            ..EmailChart::default()
        },
        EmailChart {
            id: "learn_courses".into(),
            title: "Courses under way".into(),
            about: "Each course that has been started: lessons done against all its lessons".into(),
            kind: ChartKind::Rows,
            labels: courses.iter().map(|c| c.title.clone()).collect(),
            series: vec![
                bars(
                    "Done",
                    ChartColor::One,
                    courses
                        .iter()
                        .map(|c| Some(f64::from(c.lessons_done)))
                        .collect(),
                ),
                bars(
                    "Lessons",
                    ChartColor::Limit,
                    courses.iter().map(|c| Some(f64::from(c.lessons))).collect(),
                ),
            ],
            suffix: " lessons".into(),
            notes: courses
                .iter()
                .map(|c| of(c.lessons_done, c.lessons, "lessons"))
                .collect(),
            ..EmailChart::default()
        },
    ]
}
