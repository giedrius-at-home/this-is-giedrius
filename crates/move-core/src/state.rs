//! The state: Move as it stands when a model is asked for feedback, in
//! plain lines under headings: the week as the newsletter tells it, and the
//! longer view behind it (the goal, the food of two weeks, training over
//! twelve weeks, the watch over four). Money writes its own
//! (`this_is_giedrius_core::state`).

use jiff::ToSpan;
use move_types::{Load, Nutrition, Verdict, WatchDay, food_kind_label, number};

use crate::newsletter::Section;
use crate::{Res, Service, day};

/// Exercises told, at most: the ones done most.
const EXERCISES: usize = 10;
/// The watch's longer view, in days.
const WATCH_DAYS: i64 = 28;

fn verdict(v: Verdict) -> String {
    v.label().to_lowercase()
}

fn goal(n: &Nutrition) -> Vec<String> {
    let mut lines = vec![format!("Goal: {}.", n.goal.label())];
    if let Some(e) = &n.energy {
        lines.push(format!(
            "Energy: spends about {} kcal a day, should eat {}.",
            number(e.spent.round()),
            number(e.target.round())
        ));
    }
    if let Some(b) = &n.balance {
        lines.push(format!(
            "Eats about {} kcal a day by the weight's course, give or take {}: {}.",
            number(b.eaten.round()),
            number(b.margin.round()),
            verdict(b.verdict)
        ));
    }
    if let Some(w) = &n.weight {
        lines.push(format!(
            "Weight moves {} kg a week over four weeks, {} to {} is the aim: {}.",
            number((w.per_week * 100.0).round() / 100.0),
            number(w.aim_low),
            number(w.aim_high),
            verdict(w.verdict)
        ));
    }
    if let Some(f) = &n.forecast {
        lines.push(format!(
            "Weight forecast: {} kg on {}.",
            number((f.kg * 10.0).round() / 10.0),
            f.on
        ));
    }
    if !n.missing.is_empty() {
        lines.push(format!("Not known: {}.", n.missing.join(", ")));
    }
    lines
}

fn food(n: &Nutrition) -> Vec<String> {
    let mut lines = Vec::new();
    for c in &n.nutrients {
        if let Some(v) = c.verdict {
            lines.push(format!(
                "{}: {} g a day is the aim, {}.",
                c.label,
                number(c.grams.round()),
                verdict(v)
            ));
        }
    }
    for k in &n.kinds {
        lines.push(format!(
            "{}: {} {} a week, {} {}: {}.",
            food_kind_label(&k.kind),
            number((k.per_week * 10.0).round() / 10.0),
            if k.kind == "alcohol" {
                "drinks"
            } else {
                "days"
            },
            if k.more { "at least" } else { "at most" },
            number(k.aim),
            verdict(k.verdict)
        ));
    }
    lines.extend(n.advice.iter().cloned());
    lines
}

/// Averages of the watch's days, each over the days that have it.
fn watch(days: &[WatchDay]) -> Vec<String> {
    let mean = |pick: fn(&WatchDay) -> Option<f64>| {
        let values: Vec<f64> = days.iter().filter_map(pick).collect();
        (!values.is_empty()).then(|| (values.iter().sum::<f64>() / values.len() as f64).round())
    };
    let mut parts = Vec::new();
    if let Some(v) = mean(|d| d.steps.map(f64::from)) {
        parts.push(format!("{} steps a day", number(v)));
    }
    if let Some(v) = mean(|d| d.sleep_minutes.map(f64::from)) {
        let minutes = v as u32;
        parts.push(format!("{} h {} min of sleep", minutes / 60, minutes % 60));
    }
    if let Some(v) = mean(|d| d.resting_hr.map(f64::from)) {
        parts.push(format!("a resting heart rate of {}", number(v)));
    }
    if let Some(v) = mean(|d| d.hrv_ms) {
        parts.push(format!("a heart rate variability of {} ms", number(v)));
    }
    if parts.is_empty() {
        Vec::new()
    } else {
        vec![format!("On average {}.", parts.join(", "))]
    }
}

impl Service {
    /// The longer view on `date`, behind the week's own sections.
    pub(crate) fn background(&self, date: &str) -> Res<Vec<Section>> {
        let nutrition = self.nutrition(date)?;
        let mut training = Vec::new();
        let today = self.today(date)?;
        let weeks = today.weeks;
        // While the plan rests, a falling count says nothing.
        if today.gym_rest.is_none() && weeks.iter().any(|w| w.sessions > 0) {
            let counts: Vec<String> = weeks.iter().map(|w| w.sessions.to_string()).collect();
            training.push(format!(
                "Gym sessions a week, oldest first, this week last: {}.",
                counts.join(", ")
            ));
        }
        let mut known = self.known_exercises()?;
        known.sort_by_key(|e| std::cmp::Reverse(e.times));
        for e in known.iter().take(EXERCISES) {
            let history = self.exercise_history(&e.name)?;
            let mut of_load = history
                .iter()
                .filter(|d| d.load == e.load && d.date.as_str() <= date);
            let Some(first) = of_load.next() else {
                continue;
            };
            let last = of_load.next_back().unwrap_or(first);
            let unit = if e.load == Load::Assist {
                "kg help"
            } else {
                "kg"
            };
            training.push(if e.load == Load::Body {
                format!("{}: done {} times, last on {}.", e.name, e.times, last.date)
            } else {
                format!(
                    "{}: done {} times, {} {unit} on {} and {} on {}.",
                    e.name,
                    e.times,
                    number(first.best_kg),
                    first.date,
                    number(last.best_kg),
                    last.date
                )
            });
        }
        let from = day(date)?
            .saturating_sub((WATCH_DAYS - 1).days())
            .to_string();
        let mut watched = self.watch(WATCH_DAYS as u32, date)?.days;
        watched.retain(|d| d.date >= from);
        let mut out = vec![
            section("Goal and energy", goal(&nutrition)),
            section("Food over two weeks", food(&nutrition)),
            section("Training over twelve weeks", training),
            section("Watch over four weeks", watch(&watched)),
        ];
        out.retain(|s| !s.lines.is_empty());
        Ok(out)
    }

    /// Everything Move knows on `date`, summed up: the seven days that end
    /// on it, and the longer view.
    pub fn state(&self, date: &str) -> Res<Vec<Section>> {
        let issue = self.newsletter(date)?;
        Ok(issue
            .sections
            .into_iter()
            .map(|s| section(s.plain_heading(), s.lines.clone()))
            .chain(issue.background)
            .collect())
    }
}

fn section(heading: &str, lines: Vec<String>) -> Section {
    Section {
        heading: heading.to_owned(),
        lines,
    }
}
