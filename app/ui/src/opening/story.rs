//! What the opening's film is made of: the owner's own days, money, steps
//! and lessons, chosen and worded here and drawn by `film`.

use calendar_types::{Entry, Sky, Weather};
use learn_types::Home;
use move_types::{Load, WatchDay, Workout, number};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use this_is_giedrius_types::plot::PlotData;

use crate::dates::shift_day;
use crate::format;

/// Days of steps the film shows: three rows of four weeks.
pub const STEP_DAYS: i64 = 84;
/// Months of spending it shows at most.
const MONTHS: usize = 12;
/// A month with fewer days than this is not drawn yet.
const MONTH_FROM: usize = 5;
/// How far back and ahead the calendar is read.
pub const BEHIND: i64 = 90;
pub const AHEAD: i64 = 300;
/// The longest title on a post, in characters.
const LONGEST: usize = 30;

/// What was read for the film; `None` where it could not be.
#[derive(Default)]
pub struct Read {
    /// The calendar from [`BEHIND`] days ago to [`AHEAD`] days from now.
    pub entries: Option<Vec<Entry>>,
    /// What was spent by day, from [`spent_from`] to today.
    pub spent: Option<PlotData>,
    pub watch: Option<Vec<WatchDay>>,
    pub workouts: Option<Vec<Workout>>,
    pub learn: Option<Home>,
    pub weather: Option<Weather>,
}

impl Read {
    /// Nothing of the owner's arrived: there is no film to make.
    pub fn is_empty(&self) -> bool {
        self.entries.is_none()
            && self.spent.is_none()
            && self.watch.is_none()
            && self.workouts.is_none()
            && self.learn.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Season {
    Winter,
    Spring,
    Summer,
    Autumn,
}

/// A month of spending.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Month {
    pub name: String,
    pub total: f64,
    pub days: Vec<f64>,
    /// The total, as it is written.
    pub label: String,
}

/// A day of the calendar, past or coming.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub day: String,
    pub title: String,
    /// In how many days, or how many days ago.
    pub away: i64,
}

/// A stage of Learn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    pub title: String,
    /// The lessons of the stages before it.
    pub before: u32,
    pub lessons: u32,
    pub done: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lessons {
    pub done: u32,
    pub all: u32,
    pub stages: Vec<Stage>,
}

/// The film's figures and words.
#[derive(Clone, Debug)]
pub struct Story {
    pub season: Season,
    pub sky: Sky,
    /// 0 for none, 1 for a strong wind.
    pub wind: f64,
    /// Snow lies, whatever falls now.
    pub snow_lies: bool,
    pub months: Vec<Month>,
    /// Each day and its steps, oldest first: [`STEP_DAYS`] of them.
    pub steps: Vec<(String, u32)>,
    /// The last workout: its day, and the heaviest lift in it.
    pub gym: Option<(String, String)>,
    /// What was, oldest first.
    pub done: Vec<Event>,
    /// What comes, nearest first.
    pub ahead: Vec<Event>,
    /// What is on now and what is next.
    pub next: Vec<String>,
    /// The weather on one line; empty when it is not known.
    pub weather: String,
    pub lessons: Lessons,
}

/// The first day whose spending is read: with this month, twelve of them.
/// One more would be more days than a plot by day has (366).
pub fn spent_from(today: &str) -> String {
    format!(
        "{}-01",
        format::add_months(&today[..7.min(today.len())], -11)
    )
}

fn season(today: &str) -> Season {
    match today.get(5..7) {
        Some("03" | "04" | "05") => Season::Spring,
        Some("06" | "07" | "08") => Season::Summer,
        Some("09" | "10" | "11") => Season::Autumn,
        _ => Season::Winter,
    }
}

/// The sky of a season, for when the weather is not known.
fn usual(season: Season) -> (Sky, f64) {
    match season {
        Season::Winter => (Sky::Snow, 0.5),
        Season::Spring | Season::Summer => (Sky::Clear, 0.3),
        Season::Autumn => (Sky::Cloudy, 0.5),
    }
}

/// Days from `a` to `b`, counted no further than the calendar is read.
fn days_between(a: &str, b: &str) -> i64 {
    let (from, to, sign) = if a <= b { (a, b, 1) } else { (b, a, -1) };
    let mut day = from.to_owned();
    let mut n = 0;
    while day.as_str() < to && n < BEHIND + AHEAD {
        day = shift_day(&day, 1);
        n += 1;
    }
    sign * n
}

/// A title without a flight's number in brackets: "Flight (AB 1234)".
fn plain_title(title: &str) -> String {
    let title = title.trim();
    let flight = |code: &str| {
        let (line, n) = code.split_at_checked(2).unwrap_or(("", ""));
        let n = n.trim_start();
        line.len() == 2
            && line.bytes().all(|b| b.is_ascii_uppercase())
            && !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
    };
    let kept = match title.rsplit_once('(') {
        Some((before, code)) if code.strip_suffix(')').is_some_and(flight) => before.trim_end(),
        _ => title,
    };
    if kept.chars().count() <= LONGEST {
        return kept.to_owned();
    }
    let cut: String = kept.chars().take(LONGEST - 1).collect();
    format!("{}…", cut.trim_end())
}

/// Getting somewhere rather than being there.
fn is_errand(title: &str) -> bool {
    let t = title.to_lowercase();
    ["train", "bus", "stay at", "reservation"]
        .iter()
        .any(|w| t.starts_with(w))
        || t.contains("to ") && t.ends_with("airport")
}

struct Picked {
    title: String,
    day: String,
    away: i64,
    weight: f64,
}

impl Picked {
    fn event(self) -> Event {
        Event {
            day: format::day_month(&self.day),
            title: self.title,
            away: self.away,
        }
    }
}

/// The entries worth a post, in order of day: trips, what has a place and
/// what is near go first, what repeats goes last; one for each day.
fn pick(entries: &[Entry], today: &str, past: bool, most: usize) -> Vec<Picked> {
    let mut found: Vec<Picked> = Vec::new();
    for e in entries {
        let here = if past {
            e.last_day.as_str() < today
        } else {
            e.first_day.as_str() > today
        };
        let title = plain_title(&e.title);
        if !here || e.removed || title.is_empty() {
            continue;
        }
        let same = |p: &Picked| p.title.to_lowercase() == title.to_lowercase();
        if found.iter().any(same) {
            continue;
        }
        let away = days_between(today, &e.first_day).abs();
        let long = days_between(&e.first_day, &e.last_day);
        let mut weight = 0.0;
        if long > 0 {
            weight += 2.0 + (long as f64 / 5.0).min(2.0);
        }
        if !e.location.is_empty() {
            weight += 1.0;
        }
        if away < 31 || (!past && away > 60) {
            weight += 1.5;
        }
        if e.repeating {
            weight -= 2.5;
        }
        if is_errand(&title) {
            weight -= 4.0;
        }
        found.push(Picked {
            title,
            day: e.first_day.clone(),
            away,
            weight,
        });
    }
    found.sort_by(|a, b| b.weight.total_cmp(&a.weight).then(a.away.cmp(&b.away)));
    let mut kept: Vec<Picked> = Vec::new();
    for p in found {
        let room = kept.len() < 4 || (p.weight > 0.0 && kept.len() < most);
        if room && kept.iter().all(|k| k.day != p.day) {
            kept.push(p);
        }
    }
    kept.sort_by(|a, b| a.day.cmp(&b.day));
    kept
}

fn months(spent: &PlotData, today: &str) -> Vec<Month> {
    let Some(series) = spent.series.first() else {
        return Vec::new();
    };
    let mut months: Vec<(String, Decimal, Vec<f64>)> = Vec::new();
    let mut day = spent_from(today);
    for value in &series.values {
        let value = value.unwrap_or_default();
        let month = &day[..7.min(day.len())];
        if months.last().is_none_or(|(m, ..)| m != month) {
            months.push((month.to_owned(), Decimal::ZERO, Vec::new()));
        }
        if let Some((_, total, days)) = months.last_mut() {
            *total += value;
            days.push(value.to_f64().unwrap_or(0.0).max(0.0));
        }
        day = shift_day(&day, 1);
    }
    months.retain(|(_, _, days)| days.len() >= MONTH_FROM);
    let first = months.len().saturating_sub(MONTHS);
    months
        .drain(first..)
        .map(|(month, total, days)| {
            let name = format::month_long(&month);
            Month {
                name: name.split(' ').next().unwrap_or_default().to_owned(),
                total: total.to_f64().unwrap_or(0.0),
                days,
                label: format::money_dp(total, &spent.currency.code, 0),
            }
        })
        .collect()
}

fn steps(watch: &[WatchDay], today: &str) -> Vec<(String, u32)> {
    let on = |day: &str| watch.iter().find(|w| w.date == day).and_then(|w| w.steps);
    // Today counts once the phone has sent it.
    let end = if on(today).is_some() { 0 } else { -1 };
    (1 - STEP_DAYS..=0)
        .map(|n| shift_day(today, end + n))
        .map(|day| (format::day_month(&day), on(&day).unwrap_or(0)))
        .collect()
}

fn gym(workouts: &[Workout]) -> Option<(String, String)> {
    let last = workouts.iter().max_by(|a, b| a.date.cmp(&b.date))?;
    let heaviest = last
        .exercises
        .iter()
        .filter(|e| e.load == Load::Weight)
        .flat_map(|e| e.sets.iter().map(move |s| (&e.name, s.kg)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let what = match heaviest {
        Some((name, kg)) => format!("{name} {} kg", number(kg)),
        None if last.title.is_empty() => "Workout".to_owned(),
        None => last.title.clone(),
    };
    Some((format::day_month(&last.date), what))
}

fn lessons(home: &Home) -> Lessons {
    let mut before = 0;
    let stages = home
        .stages
        .iter()
        .map(|s| {
            let all: u32 = s.courses.iter().map(|c| c.lessons).sum();
            let done: u32 = s.courses.iter().map(|c| c.lessons_done).sum();
            before += all;
            Stage {
                title: s.title.clone(),
                before: before - all,
                lessons: all,
                done,
            }
        })
        .collect();
    Lessons {
        done: home.lessons_done,
        all: home.lessons.max(1),
        stages,
    }
}

/// "Amsterdam: 3°, rain".
pub fn weather_line(w: &Weather) -> String {
    // Without this, half a degree of frost would read "-0°".
    let degrees = w.celsius.round() as i64;
    let sign = if degrees < 0 { "\u{2212}" } else { "" };
    format!("{}: {sign}{}°, {}", w.place, degrees.abs(), w.sky.word())
}

pub fn tell(read: &Read, today: &str) -> Story {
    let entries = read.entries.as_deref().unwrap_or_default();
    let ahead = pick(entries, today, false, 8);
    let now = entries.iter().find(|e| {
        e.first_day.as_str() <= today && e.last_day.as_str() >= today && !e.removed && !e.repeating
    });
    let next = ahead.first().map(|p| {
        let when = if p.away == 1 {
            "Tomorrow".to_owned()
        } else {
            format::day_month(&p.day)
        };
        format!("{when}: {}", p.title)
    });
    let now = now.map(|e| format!("Now: {}", plain_title(&e.title)));
    let season = season(today);
    let (sky, wind) = match &read.weather {
        Some(w) => (w.sky, (w.wind_kmh / 45.0).clamp(0.06, 1.1)),
        None => usual(season),
    };
    Story {
        season,
        sky,
        wind,
        snow_lies: read.weather.as_ref().is_some_and(|w| w.snow_lies),
        months: read
            .spent
            .as_ref()
            .map(|s| months(s, today))
            .unwrap_or_default(),
        steps: steps(read.watch.as_deref().unwrap_or_default(), today),
        gym: read.workouts.as_deref().and_then(gym),
        done: pick(entries, today, true, 8)
            .into_iter()
            .map(Picked::event)
            .collect(),
        ahead: ahead.into_iter().map(Picked::event).collect(),
        next: [now, next].into_iter().flatten().collect(),
        weather: read.weather.as_ref().map(weather_line).unwrap_or_default(),
        lessons: read.learn.as_ref().map(lessons).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use calendar_types::Origin;
    use this_is_giedrius_types::plot::PlotSeries;

    use super::*;

    const TODAY: &str = "2026-12-10";

    fn entry(title: &str, first: &str, last: &str) -> Entry {
        Entry {
            id: title.to_owned(),
            calendar_id: String::new(),
            google_id: None,
            title: title.to_owned(),
            location: String::new(),
            all_day: true,
            first_day: first.to_owned(),
            last_day: last.to_owned(),
            starts_at: None,
            ends_at: None,
            repeating: false,
            origin: Origin::App,
            plain: false,
            removed: false,
        }
    }

    #[test]
    fn the_calendar_is_told_by_day_without_what_is_gone_or_twice() {
        let mut gone = entry("Cancelled", "2026-12-12", "2026-12-12");
        gone.removed = true;
        let read = Read {
            entries: Some(vec![
                entry("Fair", "2026-12-01", "2026-12-02"),
                entry("Visit", "2026-12-09", "2026-12-11"),
                entry("Flight home (AB 1234)", "2026-12-20", "2026-12-20"),
                entry("Lunch", "2026-12-11", "2026-12-11"),
                entry("lunch", "2026-12-14", "2026-12-14"),
                gone,
            ]),
            ..Read::default()
        };
        let story = tell(&read, TODAY);
        let event = |day: &str, title: &str, away| Event {
            day: day.to_owned(),
            title: title.to_owned(),
            away,
        };
        assert_eq!(story.done, [event("1 Dec", "Fair", 9)]);
        assert_eq!(
            story.ahead,
            [
                event("11 Dec", "Lunch", 1),
                event("20 Dec", "Flight home", 10)
            ]
        );
        assert_eq!(story.next, ["Now: Visit", "Tomorrow: Lunch"]);
    }

    #[test]
    fn trips_go_before_what_repeats_and_each_day_has_one() {
        let mut entries: Vec<Entry> = (11..=20)
            .map(|d| {
                let day = format!("2026-12-{d}");
                let mut e = entry(&format!("Class {d}"), &day, &day);
                e.repeating = true;
                e
            })
            .collect();
        entries.push(entry("Mountains", "2026-12-15", "2026-12-19"));
        let picked = pick(&entries, TODAY, false, 8);
        assert_eq!(picked.len(), 4);
        assert!(picked.iter().any(|p| p.title == "Mountains"));
        assert!(picked.iter().all(|p| p.title != "Class 15"));
    }

    #[test]
    fn titles_are_short_and_errands_known() {
        assert_eq!(plain_title(" Dinner (late) "), "Dinner (late)");
        assert_eq!(plain_title("Out (KL123)"), "Out");
        assert_eq!(plain_title(&"ė".repeat(40)).chars().count(), LONGEST);
        assert!(is_errand("Train to the coast"));
        assert!(is_errand("Taxi to the airport"));
        assert!(!is_errand("Concert"));
    }

    #[test]
    fn spending_is_split_in_months() {
        assert_eq!(spent_from(TODAY), "2026-01-01");
        // January to March, and three days of April: too few to draw.
        let values = vec![Some(Decimal::from(2)); 31 + 28 + 31 + 3];
        let spent = PlotData {
            categories: Vec::new(),
            titles: Vec::new(),
            series: vec![PlotSeries {
                key: String::new(),
                label: String::new(),
                draw: Default::default(),
                values,
                reference: false,
                unit: Default::default(),
            }],
            partial_last: false,
            insight: None,
            currency: this_is_giedrius_types::report::Currency::eur(),
            unit: Default::default(),
            subtitle: Vec::new(),
            left_out: 0,
        };
        let months = months(&spent, TODAY);
        let told: Vec<_> = months
            .iter()
            .map(|m| (m.name.as_str(), m.days.len(), m.label.as_str()))
            .collect();
        assert_eq!(
            told,
            [
                ("January", 31, "€62"),
                ("February", 28, "€56"),
                ("March", 31, "€62")
            ]
        );
    }

    #[test]
    fn spending_is_never_read_over_more_days_than_a_plot_has() {
        let mut day = "2027-01-01".to_owned();
        while day.as_str() < "2029-01-01" {
            let days = days_between(&spent_from(&day), &day) + 1;
            assert!(days > 300 && days <= 366, "{day}: {days}");
            day = shift_day(&day, 1);
        }
    }

    #[test]
    fn steps_end_yesterday_until_today_is_sent() {
        let mut watch = vec![WatchDay {
            date: "2026-12-09".into(),
            steps: Some(7000),
            ..WatchDay::default()
        }];
        let told = steps(&watch, TODAY);
        assert_eq!(told.len(), 84);
        assert_eq!(told[83], ("9 Dec".to_owned(), 7000));
        watch.push(WatchDay {
            date: TODAY.into(),
            steps: Some(10),
            ..WatchDay::default()
        });
        assert_eq!(steps(&watch, TODAY)[83], ("10 Dec".to_owned(), 10));
    }

    #[test]
    fn the_weather_sets_the_sky_and_the_season_when_it_is_not_known() {
        let weather = Weather {
            place: "Oslo".into(),
            sky: Sky::Rain,
            celsius: -0.4,
            wind_kmh: 90.0,
            snow_lies: true,
        };
        assert_eq!(weather_line(&weather), "Oslo: 0°, rain");
        let story = tell(
            &Read {
                weather: Some(weather),
                ..Read::default()
            },
            "2027-04-02",
        );
        assert_eq!((story.season, story.sky), (Season::Spring, Sky::Rain));
        assert!(story.snow_lies && story.wind <= 1.1);
        let story = tell(&Read::default(), TODAY);
        assert_eq!((story.season, story.sky), (Season::Winter, Sky::Snow));
        assert!(story.weather.is_empty());
    }
}
