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
        let courses = map::stages().into_iter().flat_map(|s| s.courses);
        for (course, lessons) in courses.map(|c| (c.id, (c.lessons)())) {
            // `lesson` finds a lesson by the course its id names, then in
            // that course's lessons: an id under its own course is found.
            // Asking it for every lesson would build each course's lessons
            // again for each of them (most of this test's time), so it is
            // asked for the last of each course, the one found last.
            if let Some(last) = lessons.last() {
                let found = super::lesson(&last.id).expect("found");
                assert_eq!((found.id.as_str(), found.next), (last.id.as_str(), None));
            }
            for lesson in lessons {
                check_lesson(course, lesson, &mut ids, &mut questions);
            }
        }
    }

    fn check_lesson(
        course: &str,
        lesson: Lesson,
        ids: &mut BTreeSet<String>,
        questions: &mut BTreeSet<String>,
    ) {
        {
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
            assert_eq!(
                lesson.id.split_once('.').map(|(c, _)| c),
                Some(course),
                "{} is not under its course",
                lesson.id
            );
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

    /// The width of `c` in a sans-serif face, in ems: Helvetica's
    /// advances. The faces the app uses (San Francisco, Segoe UI, Roboto)
    /// measured in Chrome at 1.07 to 1.09 times these on the figures'
    /// labels; [`text_box`] adds a tenth to that.
    fn em(c: char) -> f64 {
        match c {
            'i' | 'j' | 'l' => 0.222,
            '\'' | '|' => 0.26,
            ' ' | '.' | ',' | ':' | ';' | '!' | 'f' | 't' | 'I' | '/' | '\\' | '[' | ']' | '·' => {
                0.278
            }
            '(' | ')' | '-' | 'r' | '`' | '{' | '}' => 0.334,
            '"' => 0.355,
            '*' => 0.389,
            'J' | 'c' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' => 0.5,
            'a'
            | 'b'
            | 'd'
            | 'e'
            | 'g'
            | 'h'
            | 'n'
            | 'o'
            | 'p'
            | 'q'
            | 'u'
            | 'L'
            | '#'
            | '$'
            | '?'
            | '_'
            | '0'..='9' => 0.556,
            '+' | '<' | '=' | '>' | '~' | '^' | '−' | '×' | '÷' => 0.584,
            'F' | 'T' | 'Z' => 0.611,
            'A' | 'B' | 'E' | 'K' | 'P' | 'S' | 'V' | 'X' | 'Y' | '&' => 0.667,
            'C' | 'D' | 'H' | 'N' | 'R' | 'U' | 'w' => 0.722,
            'G' | 'O' | 'Q' => 0.778,
            'M' | 'm' => 0.833,
            '%' => 0.889,
            'W' => 0.944,
            '@' => 1.015,
            '\u{2009}' | '\u{202f}' => 0.17,
            // Greek, arrows, superscripts, symbols: as wide as most.
            _ => 0.6,
        }
    }

    /// A label's box as (left, right, top, bottom), judged on the wide
    /// side from its classes, as the app's stylesheet sizes them.
    fn text_box(x: f64, y: f64, class: &str, text: &str) -> (f64, f64, f64, f64) {
        let has = |name: &str| class.split_whitespace().any(|c| c == name);
        let size = if has("lf-digit") {
            20.0
        } else if has("lf-big") {
            17.0
        } else if has("lf-small") {
            11.0
        } else if has("lf-tiny") {
            9.5
        } else {
            13.0
        };
        let mut wide = if has("lf-mono") || has("lf-digit") {
            text.chars().count() as f64 * 0.6 * size
        } else {
            text.chars().map(em).sum::<f64>() * size * 1.1
        };
        if has("lf-bold") || has("lf-big") || has("lf-digit") {
            wide *= 1.06;
        }
        let left = if has("lf-mid") {
            x - wide / 2.0
        } else if has("lf-end") {
            x - wide
        } else {
            x
        };
        (left, left + wide, y - 0.8 * size, y + 0.25 * size)
    }

    /// Every label of a drawing with its box, moved by the groups it is
    /// in: (box, text).
    fn labels(drawn: &str) -> Vec<((f64, f64, f64, f64), String)> {
        let attr = |tag: &str, name: &str| -> Option<String> {
            let from = tag.find(&format!(" {name}=\""))? + name.len() + 3;
            let to = from + tag[from..].find('"')?;
            Some(tag[from..to].to_owned())
        };
        let mut out = Vec::new();
        let mut moved = vec![(0.0, 0.0)];
        let mut rest = drawn;
        while let Some(at) = rest.find('<') {
            rest = &rest[at..];
            let end = rest.find('>').expect("a tag ends");
            let tag = &rest[..=end];
            if tag.starts_with("<g") {
                let (dx, dy) = *moved.last().expect("a group");
                let by = attr(tag, "transform")
                    .and_then(|t| {
                        let inner = t.strip_prefix("translate(")?.strip_suffix(')')?;
                        let mut parts = inner.split([' ', ',']).filter(|p| !p.is_empty());
                        Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
                    })
                    .unwrap_or((0.0, 0.0));
                // An empty group, `<g/>`, has nothing to move.
                if !tag.ends_with("/>") {
                    moved.push((dx + by.0, dy + by.1));
                }
            } else if tag.starts_with("</g") {
                moved.pop();
            } else if tag.starts_with("<text") {
                let close = rest.find("</text>").expect("a text ends");
                let mut body = String::new();
                let mut inside = false;
                for c in rest[end + 1..close].chars() {
                    match c {
                        '<' => inside = true,
                        '>' => inside = false,
                        _ if !inside => body.push(c),
                        _ => {}
                    }
                }
                let body = body
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&amp;", "&");
                let number = |name: &str| -> f64 {
                    attr(tag, name)
                        .and_then(|v| v.parse().ok())
                        .unwrap_or_else(|| panic!("a number {name} in {tag}"))
                };
                let (dx, dy) = *moved.last().expect("a group");
                let class = attr(tag, "class").unwrap_or_default();
                if !body.trim().is_empty() {
                    out.push((
                        text_box(number("x") + dx, number("y") + dy, &class, &body),
                        body,
                    ));
                }
                rest = &rest[close + "</text>".len()..];
                continue;
            }
            rest = &rest[end + 1..];
        }
        out
    }

    /// No label of any figure, as a lesson first shows it, runs past the
    /// edge of its drawing: the page clips the drawing there. The widths
    /// are estimates on the wide side, so a label passes here with a
    /// little room to spare in a browser.
    #[test]
    fn every_label_stays_inside_its_figure() {
        // The measure itself: a moved, centred label, and one cut off.
        let drawn = r#"<g transform="translate(10 20)"><text x="200" y="10" class="lf-text lf-mid lf-small">100</text></g><text x="392" y="10" class="lf-text lf-small">100</text>"#;
        let found = labels(drawn);
        assert_eq!(found.len(), 2);
        let ((left, right, top, _), _) = found[0];
        assert!(left > 198.0 && left < 201.0 && right > 219.0 && right < 222.0);
        assert!((top - 21.2).abs() < 1e-9);
        assert!(found[1].0.1 > 400.0);
        let mut seen = BTreeSet::new();
        let mut bad = Vec::new();
        let mut checked = 0;
        for lesson in lessons() {
            for step in &lesson.steps {
                let spec = match step {
                    Step::Figure { figure, .. } => figure,
                    Step::Question(q) => match &q.figure {
                        Some(figure) => figure,
                        None => continue,
                    },
                    _ => continue,
                };
                if !seen.insert(format!("{spec:?}")) {
                    continue;
                }
                let f = figure(spec).unwrap_or_else(|| panic!("no figure {}", spec.id));
                let (w, h) = f.size();
                let (w, h) = (f64::from(w), f64::from(h));
                for ((left, right, top, bottom), text) in labels(&f.draw()) {
                    checked += 1;
                    if left < 0.0 || right > w || top < 0.0 || bottom > h {
                        bad.push(format!(
                            "{} {} {:?}: \"{text}\" at x {left:.0} to {right:.0} of {w}, y {top:.0} to {bottom:.0} of {h}",
                            lesson.id, spec.id, spec.params
                        ));
                    }
                }
            }
        }
        assert!(checked > 10_000, "only {checked} labels found");
        assert!(
            bad.is_empty(),
            "{} labels leave their figure:\n{}",
            bad.len(),
            bad.join("\n")
        );
    }
}
