//! Learn's content: the curriculum ([`map`]), each course's lessons and
//! build, and the figures the lessons are played on ([`kit`]).
//!
//! The server reads the text from here; the UI (compiled to WASM) takes
//! only [`figure`], so a lesson's words are not shipped with the app.

pub mod bits;
pub mod capstone;
pub mod datacentre;
pub mod dataflow;
pub mod formats;
pub mod gpus;
pub mod kit;
pub mod lakehouse;
pub mod links;
pub mod linux;
pub mod map;
pub mod networks;
pub mod operations;
pub mod parallel;
pub mod performance;
pub mod quantum;
pub mod query;
pub mod rust;
pub mod schedulers;
pub mod serving;
pub mod storage;
pub mod streaming;
pub mod training;

use learn_types::{Build, FigureSpec, Lesson};

/// The figure `spec` names, started as it says.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn kit::Figure>> {
    [
        bits::figure,
        linux::figure,
        rust::figure,
        performance::figure,
        formats::figure,
        query::figure,
        dataflow::figure,
        streaming::figure,
        lakehouse::figure,
        parallel::figure,
        serving::figure,
        training::figure,
        gpus::figure,
        quantum::figure,
        capstone::figure,
        networks::figure,
        schedulers::figure,
        storage::figure,
        operations::figure,
        datacentre::figure,
    ]
    .into_iter()
    .find_map(|course| course(spec))
}

/// The lesson `id` (`course.name`), with the lesson after it.
pub fn lesson(id: &str) -> Option<Lesson> {
    let (course_id, _) = id.split_once('.')?;
    let (course, _) = map::course(course_id)?;
    let lessons = (course.lessons)();
    let at = lessons.iter().position(|l| l.id == id)?;
    let next = lessons.get(at + 1).map(|l| (l.id.clone(), l.title.clone()));
    let mut lesson = lessons.into_iter().nth(at)?;
    course.title.clone_into(&mut lesson.course_title);
    lesson.next = next;
    Some(lesson)
}

/// The build `id`: a course's project.
pub fn build(id: &str) -> Option<Build> {
    map::stages()
        .into_iter()
        .flat_map(|s| s.courses)
        .find_map(|c| {
            let mut build = c.project.map(|p| p()).filter(|b| b.id == id)?;
            c.id.clone_into(&mut build.course);
            c.title.clone_into(&mut build.course_title);
            Some(build)
        })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use learn_types::{Answer, Step};

    use super::*;

    /// Every lesson of every course.
    fn lessons() -> Vec<Lesson> {
        map::stages()
            .into_iter()
            .flat_map(|s| s.courses)
            .flat_map(|c| (c.lessons)())
            .collect()
    }

    #[test]
    fn the_map_is_whole() {
        let stages = map::stages();
        assert_eq!(stages.len(), 5);
        let courses: Vec<_> = stages.iter().flat_map(|s| &s.courses).collect();
        assert_eq!(courses.len(), 20, "nineteen courses and the capstone");
        let ids: BTreeSet<_> = courses.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), courses.len(), "a course id is used twice");
        for course in courses {
            let written = !(course.lessons)().is_empty();
            assert!(
                written || !course.topics.is_empty(),
                "{} has no plan",
                course.id
            );
            assert!(
                written || !course.build.0.is_empty(),
                "{} has no build",
                course.id
            );
            assert!(course.hours > 0);
        }
    }

    /// The app shows these lines as they are written, so markup in one
    /// would reach the reader as stray signs.
    #[test]
    fn plain_lines_carry_no_markup() {
        let mut plain: Vec<(String, String)> = Vec::new();
        let mut add = |place: &str, text: &str| plain.push((place.to_owned(), text.to_owned()));
        for stage in map::stages() {
            add("a stage", stage.title);
            add("a stage", stage.about);
            for course in stage.courses {
                add(course.id, course.title);
                add(course.id, course.about);
                add(course.id, course.build.0);
                add(course.id, course.build.1);
                for line in course.outcomes.iter().chain(course.topics) {
                    add(course.id, line);
                }
                for lesson in (course.lessons)() {
                    add(&lesson.id, &lesson.title);
                    add(&lesson.id, &lesson.summary);
                }
                for reading in (course.reading)() {
                    add(course.id, &reading.title);
                    add(course.id, &reading.by);
                    add(course.id, &reading.why);
                }
                if let Some(build) = course.project.map(|p| p()) {
                    add(&build.id, &build.title);
                    add(&build.id, &build.about);
                    for milestone in &build.milestones {
                        add(&build.id, &milestone.title);
                    }
                    for measure in &build.measures {
                        add(&build.id, &measure.label);
                        add(&build.id, &measure.unit);
                    }
                }
            }
        }
        let marked: Vec<_> = plain
            .iter()
            .filter(|(_, text)| text.contains('`') || text.contains("**"))
            .collect();
        assert!(marked.is_empty(), "markup in plain lines: {marked:#?}");
    }

    #[test]
    fn every_lesson_holds_together() {
        let mut ids = BTreeSet::new();
        let mut questions = BTreeSet::new();
        for lesson in lessons() {
            assert!(
                ids.insert(lesson.id.clone()),
                "{} is there twice",
                lesson.id
            );
            assert!(!lesson.summary.is_empty(), "{} has no summary", lesson.id);
            assert!(lesson.steps.len() >= 6, "{} is too short", lesson.id);
            assert!(
                matches!(lesson.steps.first(), Some(Step::Text { .. })),
                "{} does not open with text",
                lesson.id
            );
            assert!(super::lesson(&lesson.id).is_some());
            for step in &lesson.steps {
                match step {
                    Step::Figure {
                        figure: spec,
                        caption,
                    } => {
                        assert!(
                            figure(spec).is_some(),
                            "{}: no figure {}",
                            lesson.id,
                            spec.id
                        );
                        assert!(
                            !caption.is_empty(),
                            "{}: {} has no caption",
                            lesson.id,
                            spec.id
                        );
                    }
                    Step::Question(q) => {
                        assert!(questions.insert(q.id.clone()), "{} is there twice", q.id);
                        assert!(!q.explain.is_empty(), "{} explains nothing", q.id);
                        check_answer(q);
                    }
                    Step::Text { body } | Step::Do { body } => assert!(!body.is_empty()),
                }
            }
        }
    }

    fn check_answer(q: &learn_types::Question) {
        if let Some(spec) = &q.figure {
            assert!(figure(spec).is_some(), "{}: no figure {}", q.id, spec.id);
        }
        match &q.answer {
            Answer::Choice { options, correct } => {
                assert!(options.len() >= 2 && *correct < options.len(), "{}", q.id);
            }
            Answer::Multi { options, correct } => {
                assert!(
                    !correct.is_empty() && correct.iter().all(|c| *c < options.len()),
                    "{}",
                    q.id
                );
            }
            Answer::Number {
                value, tolerance, ..
            } => {
                assert!(value.is_finite() && *tolerance >= 0.0, "{}", q.id);
            }
            Answer::Word { accepted } => assert!(!accepted.is_empty(), "{}", q.id),
            Answer::Order { items, shown } => {
                assert!(items.len() >= 2 && shown.len() == items.len(), "{}", q.id);
            }
            Answer::Goal { goal } => {
                let spec = q
                    .figure
                    .as_ref()
                    .unwrap_or_else(|| panic!("{}: a goal needs a figure", q.id));
                let start = figure(spec).unwrap_or_else(|| panic!("{}: no figure", q.id));
                assert!(
                    !start.reached(goal),
                    "{}: the goal is reached before a move",
                    q.id
                );
                assert!(
                    crate::kit::wanted(goal).count() > 0,
                    "{}: the goal names nothing",
                    q.id
                );
            }
        }
    }

    /// Every figure a lesson uses draws, says what it shows, and survives
    /// each of its own controls being used.
    #[test]
    fn every_figure_draws_and_takes_its_controls() {
        use crate::kit::{Action, Control};
        let specs: Vec<FigureSpec> = lessons()
            .into_iter()
            .flat_map(|l| l.steps)
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure,
                _ => None,
            })
            .collect();
        assert!(!specs.is_empty());
        for spec in specs {
            let mut f = figure(&spec).unwrap_or_else(|| panic!("no figure {}", spec.id));
            let (w, h) = f.size();
            assert!(w > 0 && h > 0);
            assert!(
                !f.draw().is_empty() && !f.readout().is_empty(),
                "{}",
                spec.id
            );
            let kinds: Vec<_> = f.controls().iter().map(Control::id).collect();
            for control in f.controls() {
                let action = match control {
                    Control::Slider { id, max, .. } => Action::Set(id.to_owned(), max),
                    Control::Toggle { id, .. } | Control::Button { id, .. } => {
                        Action::Press(id.to_owned())
                    }
                    Control::Pick { id, options, .. } => {
                        Action::Pick(id.to_owned(), options.len() - 1)
                    }
                };
                f.act(&action);
                f.act(&Action::Tick);
                assert!(!f.draw().is_empty(), "{}", spec.id);
                let now: Vec<_> = f.controls().iter().map(Control::id).collect();
                assert_eq!(kinds, now, "{}: its controls changed", spec.id);
            }
        }
    }
}
