//! Learn: the owner's courses. Plain data, as the UI reads it and the
//! content writes it. Dates are local `YYYY-MM-DD` text.
//!
//! A course is lessons (short steps: text, a figure to play with, a
//! question), labs (work in a terminal) and one build (a project written
//! from a spec). The lesson builders at the foot of this file are how the
//! content crate writes a lesson.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub mod tutor;

/// A stage of the curriculum: courses taken together.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Stage {
    pub id: String,
    pub title: String,
    pub about: String,
    pub courses: Vec<CourseCard>,
}

/// A course on the map.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CourseCard {
    pub id: String,
    pub title: String,
    pub about: String,
    /// Hours the whole course takes, the build included (an estimate).
    pub hours: u32,
    /// Its lessons are written; otherwise only its plan is shown.
    pub ready: bool,
    pub lessons: u32,
    pub lessons_done: u32,
    /// The build's name; empty when the course has none yet.
    pub build: String,
    pub milestones: u32,
    pub milestones_done: u32,
}

/// What to do next: the lesson under way, or the first not started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NextUp {
    pub lesson: String,
    pub lesson_title: String,
    pub course_title: String,
    /// Steps already seen.
    pub reached: u32,
    pub steps: u32,
}

/// How much was done on one day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Day {
    pub date: String,
    /// Steps finished and questions answered.
    pub steps: u32,
}

/// The map with the owner's progress on it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Home {
    pub stages: Vec<Stage>,
    pub next: Option<NextUp>,
    /// Questions due for review today.
    pub due: u32,
    /// Days in a row with something done, today or yesterday included. A
    /// day away from home without study does not break it.
    pub streak: u32,
    /// The event that has the owner away from home today.
    #[serde(default)]
    pub away: Option<String>,
    /// The last fourteen days, oldest first.
    pub days: Vec<Day>,
    pub lessons: u32,
    pub lessons_done: u32,
    pub hours: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LessonKind {
    /// Read, play with a figure, answer.
    #[default]
    Lesson,
    /// Work in a terminal, on the owner's own machine.
    Lab,
}

/// A lesson in its course's list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LessonCard {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub minutes: u32,
    pub kind: LessonKind,
    pub steps: u32,
    pub reached: u32,
    pub done: bool,
}

/// Something to read beside a course: a primary source.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Reading {
    pub title: String,
    pub by: String,
    pub url: String,
    /// What it is for, in a line.
    pub why: String,
}

/// A course opened: its lessons, its build and its reading.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Course {
    pub id: String,
    pub title: String,
    pub about: String,
    pub stage: String,
    pub hours: u32,
    pub ready: bool,
    /// What the owner can do after it.
    pub outcomes: Vec<String>,
    /// For a course not written yet: what it will cover.
    pub topics: Vec<String>,
    pub lessons: Vec<LessonCard>,
    pub build: Option<BuildCard>,
    pub reading: Vec<Reading>,
}

/// A course's build in the course's page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BuildCard {
    pub id: String,
    pub title: String,
    pub about: String,
    pub milestones: u32,
    pub milestones_done: u32,
}

/// A figure to draw: which one, and how it starts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FigureSpec {
    pub id: String,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
}

impl FigureSpec {
    /// The parameter `name` as a number, or `default`.
    pub fn number(&self, name: &str, default: f64) -> f64 {
        self.params
            .get(name)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    /// The parameter `name` as a whole number, or `default`.
    pub fn whole(&self, name: &str, default: i64) -> i64 {
        self.params
            .get(name)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    /// The parameter `name` as text, or `default`.
    pub fn text<'a>(&'a self, name: &str, default: &'a str) -> &'a str {
        self.params.get(name).map_or(default, String::as_str)
    }

    /// Whether `name` is set to something other than "0" or "no".
    pub fn flag(&self, name: &str) -> bool {
        self.params
            .get(name)
            .is_some_and(|v| v != "0" && v != "no" && v != "false")
    }

    /// The same figure with `name` set (the content's way to write one).
    #[must_use]
    pub fn set(mut self, name: &str, value: impl ToString) -> Self {
        self.params.insert(name.to_owned(), value.to_string());
        self
    }
}

/// A figure by its id, with no parameters set.
pub fn fig(id: &str) -> FigureSpec {
    FigureSpec {
        id: id.to_owned(),
        params: BTreeMap::new(),
    }
}

/// What a right answer is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// One of the options.
    Choice {
        options: Vec<String>,
        correct: usize,
    },
    /// Every option that holds, and no other.
    Multi {
        options: Vec<String>,
        correct: Vec<usize>,
    },
    /// A number, within `tolerance` of `value`.
    Number {
        value: f64,
        tolerance: f64,
        /// Written after the box ("ns", "bits"); may be empty.
        unit: String,
    },
    /// A short text: any of `accepted`, compared without case or spaces.
    Word { accepted: Vec<String> },
    /// `items` in their right order; `shown` is the order they start in.
    Order {
        items: Vec<String>,
        shown: Vec<usize>,
    },
    /// The question's figure brought to the state `goal` names.
    Goal { goal: String },
}

/// What the owner gave as an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    Choice(usize),
    Multi(Vec<usize>),
    Text(String),
    /// Indices into `items`, in the order the owner put them.
    Order(Vec<usize>),
    /// Whether the figure says the goal is reached.
    Goal(bool),
}

impl Answer {
    /// Whether `given` is right. A number that cannot be read is `Err`
    /// with what to type instead.
    pub fn check(&self, given: &Given) -> Result<bool, String> {
        Ok(match (self, given) {
            (Self::Choice { correct, .. }, Given::Choice(i)) => i == correct,
            (Self::Multi { correct, .. }, Given::Multi(picked)) => {
                let mut picked = picked.clone();
                picked.sort_unstable();
                picked.dedup();
                let mut correct = correct.clone();
                correct.sort_unstable();
                picked == correct
            }
            (
                Self::Number {
                    value, tolerance, ..
                },
                Given::Text(text),
            ) => {
                let typed = number(text)?;
                (typed - value).abs() <= tolerance.abs() + f64::EPSILON * value.abs()
            }
            (Self::Word { accepted }, Given::Text(text)) => {
                let typed = squashed(text);
                if typed.is_empty() {
                    return Err("Type an answer first.".to_owned());
                }
                accepted.iter().any(|a| squashed(a) == typed)
            }
            (Self::Order { items, .. }, Given::Order(order)) => {
                order.len() == items.len() && order.iter().enumerate().all(|(at, i)| at == *i)
            }
            (Self::Goal { .. }, Given::Goal(reached)) => *reached,
            _ => false,
        })
    }

    /// The right answer in words, for the explanation.
    pub fn shown(&self) -> String {
        match self {
            Self::Choice { options, correct } => options.get(*correct).cloned().unwrap_or_default(),
            Self::Multi { options, correct } => correct
                .iter()
                .filter_map(|i| options.get(*i).cloned())
                .collect::<Vec<_>>()
                .join("; "),
            Self::Number { value, unit, .. } => {
                let figure = plain(*value);
                if unit.is_empty() {
                    figure
                } else {
                    format!("{figure} {unit}")
                }
            }
            Self::Word { accepted } => accepted.first().cloned().unwrap_or_default(),
            Self::Order { items, .. } => items.join(" → "),
            Self::Goal { .. } => String::new(),
        }
    }
}

/// A number without a needless ".0", and without float noise.
pub fn plain(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.0}")
    } else {
        let text = format!("{value:.6}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// Lower case, with spaces and underscores taken out.
fn squashed(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

/// A typed number: "12,5", "12.5", "1/8", "0x1F", "0b101", "1e6",
/// "16,777,216" and "16 777 216" are all read.
pub fn number(text: &str) -> Result<f64, String> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .collect();
    let sorry = || format!("\"{text}\" is not a number. Type digits, like 12.5 or 1/8.");
    if text.is_empty() {
        return Err("Type a number first.".to_owned());
    }
    if let Some((top, bottom)) = text.split_once('/') {
        let (top, bottom) = (number(top)?, number(bottom)?);
        if bottom == 0.0 {
            return Err("A fraction cannot be over zero.".to_owned());
        }
        return Ok(top / bottom);
    }
    let lower = text.to_lowercase();
    let (negative, digits) = match lower.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, lower.as_str()),
    };
    let sign = if negative { -1.0 } else { 1.0 };
    for (prefix, radix) in [("0x", 16), ("0b", 2)] {
        if let Some(rest) = digits.strip_prefix(prefix) {
            #[allow(clippy::cast_precision_loss)]
            return u64::from_str_radix(rest, radix)
                .map(|n| sign * n as f64)
                .map_err(|_| sorry());
        }
    }
    let commas = digits.matches(',').count();
    let cleaned = if commas == 0 {
        digits.to_owned()
    } else if commas == 1 && !digits.contains('.') {
        // One comma: a decimal comma ("12,5", "0,125") unless it cuts off
        // exactly three digits from something other than zero ("1,234").
        let (whole, part) = digits.split_once(',').unwrap_or((digits, ""));
        if part.len() == 3 && whole != "0" && !whole.is_empty() {
            format!("{whole}{part}")
        } else {
            format!("{whole}.{part}")
        }
    } else {
        digits.replace(',', "")
    };
    cleaned
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .map(|n| sign * n)
        .ok_or_else(sorry)
}

/// A question: asked in a lesson, and again later as review.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Question {
    /// Its name for good (`course.lesson.key`): review history hangs on it.
    pub id: String,
    pub prompt: String,
    pub answer: Answer,
    /// Shown after an answer, right or wrong: why the answer is the answer.
    pub explain: String,
    /// Offered after a wrong answer; may be empty.
    #[serde(default)]
    pub hint: String,
    /// A figure to work the answer out on (required for a goal).
    #[serde(default)]
    pub figure: Option<FigureSpec>,
}

/// One step of a lesson.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// Prose in the small markup the UI reads (`**bold**`, `` `code` ``,
    /// fenced blocks, `- ` lists, `> ` notes).
    Text {
        body: String,
    },
    /// A figure to play with, and what to try on it.
    Figure {
        figure: FigureSpec,
        caption: String,
    },
    Question(Question),
    /// Something to do in a terminal, ticked when done.
    Do {
        body: String,
    },
}

/// A lesson opened.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Lesson {
    /// `course.name`.
    pub id: String,
    pub course: String,
    pub course_title: String,
    pub title: String,
    pub summary: String,
    pub minutes: u32,
    pub kind: LessonKind,
    pub steps: Vec<Step>,
    /// Steps already seen (the lesson opens there).
    pub reached: u32,
    pub done: bool,
    /// The lesson after this one in the course: its id and title.
    pub next: Option<(String, String)>,
}

/// A question that has come due, with where it is from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Review {
    pub question: Question,
    pub lesson: String,
    pub lesson_title: String,
    pub course_title: String,
}

/// A part of a build: done when its check passes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Milestone {
    pub id: String,
    pub title: String,
    /// What to build, in the lesson markup.
    pub body: String,
    /// The command that shows it works ("cargo test m1").
    pub check: String,
    /// The day it was ticked; empty until then.
    #[serde(default)]
    pub done_at: String,
}

/// One figure the owner measured on their own build.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Entry {
    pub id: String,
    pub at: String,
    pub value: f64,
    pub note: String,
}

/// Something a build is measured by ("instructions a second").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Measure {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub lower_is_better: bool,
    #[serde(default)]
    pub entries: Vec<Entry>,
}

/// A course's project: written from a spec, checked by tests and by the
/// owner's own measurements, and published.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Build {
    pub id: String,
    pub course: String,
    pub course_title: String,
    pub title: String,
    pub about: String,
    /// The spec, in the lesson markup.
    pub brief: String,
    /// Where its starter and tests are in this repository.
    pub path: String,
    pub milestones: Vec<Milestone>,
    pub measures: Vec<Measure>,
    /// Where the owner published it; empty until then.
    #[serde(default)]
    pub published: String,
}

// How the content writes a lesson.

impl Lesson {
    /// A lesson of `course` named `name` (its id is `course.name`).
    pub fn new(course: &str, name: &str, title: &str, minutes: u32) -> Self {
        Self {
            id: format!("{course}.{name}"),
            course: course.to_owned(),
            title: title.to_owned(),
            minutes,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn lab(mut self) -> Self {
        self.kind = LessonKind::Lab;
        self
    }

    #[must_use]
    pub fn summary(mut self, summary: &str) -> Self {
        summary.clone_into(&mut self.summary);
        self
    }

    #[must_use]
    pub fn text(mut self, body: &str) -> Self {
        self.steps.push(Step::Text {
            body: body.trim().to_owned(),
        });
        self
    }

    #[must_use]
    pub fn figure(mut self, figure: FigureSpec, caption: &str) -> Self {
        self.steps.push(Step::Figure {
            figure,
            caption: caption.to_owned(),
        });
        self
    }

    /// Something to do in a terminal.
    #[must_use]
    pub fn task(mut self, body: &str) -> Self {
        self.steps.push(Step::Do {
            body: body.trim().to_owned(),
        });
        self
    }

    fn ask(mut self, key: &str, prompt: &str, answer: Answer, explain: &str) -> Self {
        self.steps.push(Step::Question(Question {
            id: format!("{}.{key}", self.id),
            prompt: prompt.trim().to_owned(),
            answer,
            explain: explain.trim().to_owned(),
            hint: String::new(),
            figure: None,
        }));
        self
    }

    /// One right option out of several.
    #[must_use]
    pub fn choice(
        self,
        key: &str,
        prompt: &str,
        options: &[&str],
        correct: usize,
        explain: &str,
    ) -> Self {
        let options = options.iter().map(|o| (*o).to_owned()).collect();
        self.ask(key, prompt, Answer::Choice { options, correct }, explain)
    }

    /// Every option that holds.
    #[must_use]
    pub fn multi(
        self,
        key: &str,
        prompt: &str,
        options: &[&str],
        correct: &[usize],
        explain: &str,
    ) -> Self {
        let options = options.iter().map(|o| (*o).to_owned()).collect();
        let correct = correct.to_vec();
        self.ask(key, prompt, Answer::Multi { options, correct }, explain)
    }

    /// A number, exact.
    #[must_use]
    pub fn number(self, key: &str, prompt: &str, value: f64, unit: &str, explain: &str) -> Self {
        self.about(key, prompt, value, 0.0, unit, explain)
    }

    /// A number, right within `tolerance`.
    #[must_use]
    pub fn about(
        self,
        key: &str,
        prompt: &str,
        value: f64,
        tolerance: f64,
        unit: &str,
        explain: &str,
    ) -> Self {
        let answer = Answer::Number {
            value,
            tolerance,
            unit: unit.to_owned(),
        };
        self.ask(key, prompt, answer, explain)
    }

    /// A short text; the first of `accepted` is shown as the answer.
    #[must_use]
    pub fn word(self, key: &str, prompt: &str, accepted: &[&str], explain: &str) -> Self {
        let accepted = accepted.iter().map(|a| (*a).to_owned()).collect();
        self.ask(key, prompt, Answer::Word { accepted }, explain)
    }

    /// `items` given in their right order; they are shown scrambled.
    #[must_use]
    pub fn order(self, key: &str, prompt: &str, items: &[&str], explain: &str) -> Self {
        let shown = scrambled(items.len());
        let items = items.iter().map(|i| (*i).to_owned()).collect();
        self.ask(key, prompt, Answer::Order { items, shown }, explain)
    }

    /// Bring `figure` to the state `goal` names.
    #[must_use]
    pub fn goal(
        mut self,
        key: &str,
        prompt: &str,
        figure: FigureSpec,
        goal: &str,
        explain: &str,
    ) -> Self {
        let answer = Answer::Goal {
            goal: goal.to_owned(),
        };
        self = self.ask(key, prompt, answer, explain);
        if let Some(Step::Question(q)) = self.steps.last_mut() {
            q.figure = Some(figure);
        }
        self
    }

    /// A figure to work the last question out on.
    #[must_use]
    pub fn with(mut self, figure: FigureSpec) -> Self {
        if let Some(Step::Question(q)) = self.steps.last_mut() {
            q.figure = Some(figure);
        }
        self
    }

    /// A hint for the last question, offered after a wrong answer.
    #[must_use]
    pub fn hint(mut self, hint: &str) -> Self {
        if let Some(Step::Question(q)) = self.steps.last_mut() {
            hint.clone_into(&mut q.hint);
        }
        self
    }

    /// The lesson's questions, in order.
    pub fn questions(&self) -> impl Iterator<Item = &Question> {
        self.steps.iter().filter_map(|s| match s {
            Step::Question(q) => Some(q),
            _ => None,
        })
    }

    /// Its line in the course's list, with nothing done yet.
    pub fn card(&self) -> LessonCard {
        LessonCard {
            id: self.id.clone(),
            title: self.title.clone(),
            summary: self.summary.clone(),
            minutes: self.minutes,
            kind: self.kind,
            steps: u32::try_from(self.steps.len()).unwrap_or(u32::MAX),
            reached: 0,
            done: false,
        }
    }
}

/// A starting order for `n` items that is never the right one (for two or
/// more): the second half first, each half backwards.
fn scrambled(n: usize) -> Vec<usize> {
    let half = n / 2;
    let order: Vec<usize> = (half..n).rev().chain((0..half).rev()).collect();
    if n > 1 && order.iter().enumerate().all(|(at, i)| at == *i) {
        return (0..n).rev().collect();
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_typed() {
        assert_eq!(number("12,5"), Ok(12.5));
        assert_eq!(number("0,125"), Ok(0.125));
        assert_eq!(number("1,234"), Ok(1234.0));
        assert_eq!(number("16,777,216"), Ok(16_777_216.0));
        assert_eq!(number("16 777 216"), Ok(16_777_216.0));
        assert_eq!(number("1/8"), Ok(0.125));
        assert_eq!(number("0x1F"), Ok(31.0));
        assert_eq!(number("0b101"), Ok(5.0));
        assert_eq!(number("-3"), Ok(-3.0));
        assert_eq!(number("1e6"), Ok(1e6));
        assert!(number("lots").is_err());
        assert!(number("").is_err());
        assert!(number("1/0").is_err());
    }

    #[test]
    fn answers_are_checked() {
        let n = Answer::Number {
            value: 0.125,
            tolerance: 0.001,
            unit: String::new(),
        };
        assert_eq!(n.check(&Given::Text("1/8".into())), Ok(true));
        assert_eq!(n.check(&Given::Text("0.2".into())), Ok(false));
        assert!(n.check(&Given::Text("?".into())).is_err());
        let w = Answer::Word {
            accepted: vec!["0xFF".into(), "ff".into()],
        };
        assert_eq!(w.check(&Given::Text(" 0xff ".into())), Ok(true));
        assert_eq!(w.check(&Given::Text("FF".into())), Ok(true));
        assert_eq!(w.check(&Given::Text("fe".into())), Ok(false));
        let m = Answer::Multi {
            options: vec!["a".into(), "b".into(), "c".into()],
            correct: vec![2, 0],
        };
        assert_eq!(m.check(&Given::Multi(vec![0, 2])), Ok(true));
        assert_eq!(m.check(&Given::Multi(vec![0])), Ok(false));
        let o = Answer::Order {
            items: vec!["a".into(), "b".into(), "c".into()],
            shown: scrambled(3),
        };
        assert_eq!(o.check(&Given::Order(vec![0, 1, 2])), Ok(true));
        assert_eq!(o.check(&Given::Order(vec![1, 0, 2])), Ok(false));
    }

    #[test]
    fn a_scramble_is_never_the_answer() {
        for n in 2..9 {
            let order = scrambled(n);
            let mut sorted = order.clone();
            sorted.sort_unstable();
            assert_eq!(sorted, (0..n).collect::<Vec<_>>());
            assert!(order.iter().enumerate().any(|(at, i)| at != *i), "{n}");
        }
    }

    #[test]
    fn a_lesson_is_built_in_order() {
        let lesson = Lesson::new("bits", "binary", "Two symbols", 10)
            .text("Hello.")
            .figure(fig("bit-register").set("bits", 8), "Flip a bit.")
            .choice("first", "Which?", &["a", "b"], 1, "Because.")
            .hint("Think.")
            .goal("make", "Make 5.", fig("bit-register"), "value=5", "101.");
        assert_eq!(lesson.id, "bits.binary");
        assert_eq!(lesson.steps.len(), 4);
        let ids: Vec<&str> = lesson.questions().map(|q| q.id.as_str()).collect();
        assert_eq!(ids, ["bits.binary.first", "bits.binary.make"]);
        assert_eq!(
            lesson.questions().next().map(|q| q.hint.as_str()),
            Some("Think.")
        );
        assert!(
            lesson
                .questions()
                .nth(1)
                .is_some_and(|q| q.figure.is_some())
        );
        assert_eq!(plain(256.0), "256");
        assert_eq!(plain(0.125), "0.125");
    }
}
