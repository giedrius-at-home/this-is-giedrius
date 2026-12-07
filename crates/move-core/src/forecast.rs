//! Where the weight is heading, four weeks on: off until the owner turns
//! it on (Settings → Move), since it needs a couple of months of weighings
//! to mean anything.
//!
//! Two ways to say it: the fitted line of the last four weeks continued
//! (`nutrition::weight`'s Theil-Sen slope), and a time-series model
//! (TimesFM, the one Money forecasts with) given the daily weights. As in
//! Money, the model is believed only where it wins: both forecast the last
//! two weeks from what came before, and the model's answer is used only
//! when it was closer to the weighings than the line was. The model runs
//! on the server; this module prepares the series and judges the two.

use jiff::ToSpan;
use jiff::civil::Date;
use move_types::WeightForecast;

use crate::nutrition::median;
use crate::{Res, days_between};

/// The days the forecast looks ahead, and the days held back to judge on.
pub const HORIZON: usize = 28;
pub const HELD_BACK: usize = 14;
/// At most this much history is given to the model.
const CONTEXT_DAYS: i64 = 180;
/// Weighings, and the days they must span, before anything is forecast.
pub const NEEDED_WEIGHINGS: usize = 20;
pub const NEEDED_SPAN: i64 = 56;

/// The time-series model: the daily weights for the `usize` days after
/// the series it is given.
pub type Model<'a> = &'a dyn Fn(&[f64], usize) -> Res<Vec<f64>>;

/// A daily series from `weighings` (day, kg; any order, one a day) up to
/// `until`: the days between two weighings are filled along the straight
/// line between them, the days after the last hold it.
fn daily(weighings: &[(Date, f64)], until: Date) -> Vec<f64> {
    let mut sorted: Vec<(Date, f64)> = weighings.iter().copied().filter(|w| w.0 <= until).collect();
    sorted.sort_by_key(|w| w.0);
    let Some(first) = sorted.first().copied() else {
        return Vec::new();
    };
    let days = days_between(first.0, until).max(0) as usize + 1;
    let mut out = Vec::with_capacity(days);
    let mut next = 1;
    let mut from = first;
    for i in 0..days {
        let day = first.0.saturating_add((i as i64).days());
        while next < sorted.len() && sorted[next].0 <= day {
            from = sorted[next];
            next += 1;
        }
        out.push(match sorted.get(next) {
            Some(to) => {
                let span = days_between(from.0, to.0) as f64;
                let along = days_between(from.0, day) as f64;
                from.1 + (to.1 - from.1) * along / span
            }
            None => from.1,
        });
    }
    out
}

/// The line through the last four weeks of `weighings` up to `until`,
/// continued: the weight on each of the `horizon` days after it. `None`
/// with fewer than three weighings there.
fn line(weighings: &[(Date, f64)], until: Date, horizon: usize) -> Option<Vec<f64>> {
    let month = until.saturating_sub(27.days());
    let recent: Vec<(f64, f64)> = weighings
        .iter()
        .filter(|w| (month..=until).contains(&w.0))
        .map(|w| (days_between(month, w.0) as f64, w.1))
        .collect();
    if recent.len() < 3 {
        return None;
    }
    let mut slopes: Vec<f64> = recent
        .iter()
        .enumerate()
        .flat_map(|(i, a)| recent[i + 1..].iter().map(move |b| (a, b)))
        .filter(|(a, b)| a.0 != b.0)
        .map(|(a, b)| (b.1 - a.1) / (b.0 - a.0))
        .collect();
    let slope = median(&mut slopes);
    // The line goes through the middle of the points.
    let mut offsets: Vec<f64> = recent.iter().map(|(d, kg)| kg - slope * d).collect();
    let offset = median(&mut offsets);
    Some(
        (1..=horizon)
            .map(|ahead| offset + slope * (27.0 + ahead as f64))
            .collect(),
    )
}

/// How far `forecast` (the days after `from`) was from the weighings that
/// were then taken: the mean of the misses, in kilograms.
fn miss(forecast: &[f64], from: Date, weighings: &[(Date, f64)]) -> Option<f64> {
    let misses: Vec<f64> = weighings
        .iter()
        .filter_map(|(day, kg)| {
            let ahead = usize::try_from(days_between(from, *day)).ok()?;
            Some((forecast.get(ahead.checked_sub(1)?)? - kg).abs())
        })
        .collect();
    (!misses.is_empty()).then(|| misses.iter().sum::<f64>() / misses.len() as f64)
}

/// The forecast made on `today` from `weighings`, or what is missing to
/// make one. `model(series, horizon)` answers the model's daily weights
/// for the days after `series`.
pub fn weight(
    weighings: &[(Date, f64)],
    today: Date,
    model_name: &str,
    model: Model<'_>,
) -> Res<WeightForecast> {
    let start = today.saturating_sub(CONTEXT_DAYS.days());
    let known: Vec<(Date, f64)> = weighings
        .iter()
        .copied()
        .filter(|w| (start..=today).contains(&w.0))
        .collect();
    let span = known
        .iter()
        .map(|w| w.0)
        .min()
        .map_or(0, |first| days_between(first, today));
    if known.len() < NEEDED_WEIGHINGS || span < NEEDED_SPAN {
        return Err(format!(
            "A forecast needs {NEEDED_WEIGHINGS} weighings over {NEEDED_SPAN} days; there are {} over {span}.",
            known.len()
        ));
    }
    // Judge both on the last two weeks, forecast from what came before.
    let cut = today.saturating_sub((HELD_BACK as i64).days());
    let held: Vec<(Date, f64)> = known.iter().copied().filter(|w| w.0 > cut).collect();
    let model_miss = model(&daily(&known, cut), HELD_BACK)
        .ok()
        .and_then(|f| miss(&f, cut, &held));
    let line_miss = line(&known, cut, HELD_BACK).and_then(|f| miss(&f, cut, &held));
    let by_line = line(&known, today, HORIZON).and_then(|f| f.last().copied());
    let model_wins = matches!((model_miss, line_miss), (Some(m), Some(l)) if m < l);
    let by_model = if model_wins {
        model(&daily(&known, today), HORIZON)?
            .last()
            .copied()
            .filter(|kg| (20.0..=400.0).contains(kg))
    } else {
        None
    };
    let (kg, method) = match (by_model, by_line) {
        (Some(kg), _) => (kg, model_name.to_owned()),
        (None, Some(kg)) => (kg, "the fitted line".to_owned()),
        (None, None) => {
            return Err("A forecast needs three weighings in the last four weeks.".into());
        }
    };
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    Ok(WeightForecast {
        made_on: today.to_string(),
        on: today.saturating_add((HORIZON as i64).days()).to_string(),
        kg: tenth(kg),
        method,
        model_miss: model_miss.map(tenth),
        line_miss: line_miss.map(tenth),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        text.parse().unwrap()
    }

    /// A weighing every third day from 1 September, losing `per_day`.
    fn course(per_day: f64) -> Vec<(Date, f64)> {
        (0..33)
            .map(|i| {
                let on = day("2026-09-01").saturating_add((3 * i).days());
                (on, 106.0 - per_day * (3 * i) as f64)
            })
            .collect()
    }

    #[test]
    fn days_between_weighings_are_filled_along_the_line() {
        let series = daily(
            &[(day("2026-12-01"), 104.0), (day("2026-12-05"), 102.0)],
            day("2026-12-07"),
        );
        assert_eq!(series, [104.0, 103.5, 103.0, 102.5, 102.0, 102.0, 102.0]);
    }

    #[test]
    fn the_model_is_used_only_where_it_was_closer() {
        let weighings = course(0.05);
        let today = day("2026-12-06");
        // A model that says the weight stays where it is: wrong on a
        // steady loss, so the line is kept.
        let flat = |series: &[f64], horizon: usize| Ok(vec![*series.last().unwrap(); horizon]);
        let kept = weight(&weighings, today, "TimesFM", &flat).unwrap();
        assert_eq!(kept.method, "the fitted line");
        assert_eq!(kept.on, "2027-01-03");
        // 96 days at 0.05 kg a day, then 28 more.
        assert_eq!(kept.kg, 99.8);
        assert!(kept.model_miss.unwrap() > kept.line_miss.unwrap());

        // The weight stopped falling a month ago; the line of the weeks
        // before the cut still points down, a model that sees it does not.
        let mut stalled = course(0.05);
        for w in stalled.iter_mut().filter(|w| w.0 > day("2026-11-08")) {
            w.1 = 102.6;
        }
        let stalled: Vec<_> = stalled
            .into_iter()
            .filter(|w| w.0 <= day("2026-11-08") || w.0 > day("2026-11-20"))
            .collect();
        let won = weight(&stalled, today, "TimesFM", &flat).unwrap();
        assert_eq!((won.method.as_str(), won.kg), ("TimesFM", 102.6));

        // A model that fails is never an error: the line answers.
        let down = |_: &[f64], _: usize| Err("no model".to_owned());
        assert_eq!(
            weight(&weighings, today, "TimesFM", &down).unwrap().kg,
            99.8
        );
    }

    #[test]
    fn too_little_history_says_what_is_missing() {
        let few: Vec<_> = course(0.05).into_iter().rev().take(5).collect();
        let why = weight(&few, day("2026-12-06"), "TimesFM", &|_, _| unreachable!()).unwrap_err();
        assert_eq!(
            why,
            "A forecast needs 20 weighings over 56 days; there are 5 over 12."
        );
    }
}
