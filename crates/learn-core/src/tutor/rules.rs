//! The route and the gaps, by plain rules over saved progress. No model
//! is asked: the tutor may put a route into words, and never changes it.
//!
//! The route, in order:
//! 1. Questions that are due come first.
//! 2. The lesson to work on is the one under way, or else the first not
//!    finished. A lesson it stands on (see `learn_content::links`) that
//!    is not finished, or that did not hold, comes before it.
//! 3. A course whose lessons are done, or whose build is begun, offers
//!    the build's next milestone.
//!
//! A gap is a lesson with a question missed twice or more, or with a
//! mistake made with the tutor (an explanation judged wrong, a build's
//! test that needed the whole hint ladder). Each names what shows it. A
//! gap not set aside is offered practice questions the model writes; what
//! is answered there is not looked at here.
//!
//! What the model judged (a check called wrong or partly right) is the
//! model's word, not saved progress: it never changes the route, it is
//! shown among a gap's evidence as the tutor's unchecked judgement (once
//! a spot and a day), and it never alone makes a new lesson worth
//! writing. The hint ladder climbed to its top is counted in code, and
//! counts as progress does.

use std::collections::{BTreeMap, BTreeSet};

use learn_content::links;
use learn_content::map::{self, CourseDef};
use learn_types::tutor::{Decision, Evidence, Gap, Move, Proposal, Route, RouteItem, Spot};
use learn_types::{Lesson, Step};

use crate::{count, lesson_of};

/// Questions in one review sitting (as `Service::reviews` hands out).
pub const SITTING: usize = 20;
/// Lessons to go back to that one route names, at most.
const MAX_BACK: usize = 2;
/// Pieces of evidence after which a lesson is taken not to have held.
const NOT_HELD: usize = 3;
/// Times one question is missed before another lesson is proposed.
const MISSED_OFTEN: u32 = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub reached: u32,
    pub done: bool,
    /// The day it was last worked on.
    pub updated: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answered {
    pub question: String,
    pub at: String,
    pub correct: bool,
}

/// What kind of mistake was made with the tutor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    /// What the owner wrote in Check was judged wrong or partly right.
    Check,
    /// Hints were asked up to the last rung.
    Ladder,
}

impl NoteKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Ladder => "ladder",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "check" => Some(Self::Check),
            "ladder" => Some(Self::Ladder),
            _ => None,
        }
    }

    fn what(self) -> &'static str {
        match self {
            Self::Check => {
                "The tutor's judgement, not checked: your reasoning was wrong or only partly right"
            }
            Self::Ladder => "You needed every rung of the hint ladder",
        }
    }

    /// Whether it is the model's judgement rather than something counted.
    fn judged(self) -> bool {
        self == Self::Check
    }
}

/// A mistake made with the tutor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub at: String,
    pub spot: Spot,
    pub kind: NoteKind,
}

/// Everything the rules look at: Learn's saved data on one day.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub today: String,
    pub lessons: BTreeMap<String, Progress>,
    /// Every answer given, oldest first.
    pub answers: Vec<Answered>,
    /// The questions due today or before, with their day, oldest first.
    pub due: Vec<(String, String)>,
    /// Milestones ticked, by build.
    pub ticked: BTreeMap<String, BTreeSet<String>>,
    pub notes: Vec<Note>,
    /// What the owner decided about a gap, and when, by lesson.
    pub decisions: BTreeMap<String, (Decision, String)>,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

impl Seen {
    fn done(&self, lesson: &str) -> bool {
        self.lessons.get(lesson).is_some_and(|p| p.done)
    }

    /// Each question's answers: how often asked, how often missed, the
    /// last day it was missed, and whether its latest answer was wrong.
    fn tallies(&self) -> BTreeMap<&str, Tally> {
        let mut out: BTreeMap<&str, Tally> = BTreeMap::new();
        for answer in &self.answers {
            let tally = out.entry(answer.question.as_str()).or_default();
            tally.asked += 1;
            tally.last_wrong = !answer.correct;
            if !answer.correct {
                tally.missed += 1;
                tally.last_missed.clone_from(&answer.at);
            }
        }
        out
    }

    /// Why a finished lesson is taken not to have held, if it is: two
    /// questions last answered wrong, or one and the hint ladder climbed
    /// to its top at one of its steps, or two such climbs. A check the
    /// tutor judged wrong does not count: that is the model's word.
    fn shaky(&self, lesson: &str) -> Option<Vec<String>> {
        let mut evidence: Vec<String> = self
            .tallies()
            .into_iter()
            .filter(|(question, tally)| lesson_of(question) == lesson && tally.last_wrong)
            .map(|(question, tally)| {
                format!("{question}: last answered wrong on {}", tally.last_missed)
            })
            .collect();
        let wrong = evidence.len();
        let notes: Vec<String> = self
            .notes
            .iter()
            .filter(|note| !note.kind.judged())
            .filter_map(|note| match &note.spot {
                Spot::Lesson { lesson: l, step } if l == lesson => Some(format!(
                    "step {}: {} on {}",
                    step + 1,
                    note.kind.what().to_lowercase(),
                    note.at
                )),
                _ => None,
            })
            .collect();
        let held = wrong + notes.len() < 2;
        evidence.extend(notes);
        (!held).then_some(evidence)
    }
}

#[derive(Clone, Debug, Default)]
struct Tally {
    asked: u32,
    missed: u32,
    last_missed: String,
    last_wrong: bool,
}

/// Every written course with its lessons, in the curriculum's order.
fn courses() -> Vec<(CourseDef, Vec<Lesson>)> {
    map::stages()
        .into_iter()
        .flat_map(|s| s.courses)
        .map(|c| {
            let lessons = (c.lessons)();
            (c, lessons)
        })
        .filter(|(_, lessons)| !lessons.is_empty())
        .collect()
}

/// What to do now, in order.
pub fn route(seen: &Seen) -> Route {
    let mut items = Vec::new();
    let courses = courses();

    // 1. What is due comes first.
    if let Some((_, oldest)) = seen.due.first() {
        let n = seen.due.len();
        let mut from: Vec<&str> = seen.due.iter().map(|(q, _)| lesson_of(q)).collect();
        from.dedup();
        from.truncate(3);
        let why = if n >= SITTING {
            format!(
                "{} are due, a full sitting or more: review before anything new.",
                plural(n, "question", "questions")
            )
        } else {
            format!(
                "{} due today. A question answered on the day it is due is the cheapest way to keep it.",
                plural(n, "question is", "questions are")
            )
        };
        items.push(RouteItem {
            what: Move::Review,
            id: String::new(),
            title: "Review".to_owned(),
            why,
            evidence: vec![
                format!("The oldest has been due since {oldest}"),
                format!("From: {}", from.join(", ")),
            ],
        });
    }

    // 2. The lesson to work on, and what it stands on.
    let in_order: Vec<&Lesson> = courses.iter().flat_map(|(_, lessons)| lessons).collect();
    let under_way = in_order
        .iter()
        .enumerate()
        .filter_map(|(at, lesson)| {
            let progress = seen.lessons.get(&lesson.id)?;
            (!progress.done && progress.reached > 0).then_some((&progress.updated, at, *lesson))
        })
        .max_by_key(|(updated, at, _)| ((*updated).clone(), *at))
        .map(|(_, _, lesson)| lesson);
    let current = under_way.or_else(|| in_order.iter().find(|l| !seen.done(&l.id)).copied());
    if let Some(current) = current {
        let title_of = |id: &str| {
            in_order
                .iter()
                .find(|l| l.id == id)
                .map_or_else(|| id.to_owned(), |l| l.title.clone())
        };
        let mut back = 0;
        for before in links::link(&current.id).requires {
            if back >= MAX_BACK || !in_order.iter().any(|l| l.id == before) {
                continue;
            }
            let item = if !seen.done(&before) {
                let reached = seen.lessons.get(&before).map_or(0, |p| p.reached);
                Some(RouteItem {
                    what: Move::Back,
                    title: title_of(&before),
                    why: format!(
                        "\"{}\" stands on this lesson, and it is not finished.",
                        current.title
                    ),
                    evidence: vec![format!("{before}: {reached} steps reached, not done")],
                    id: before,
                })
            } else {
                seen.shaky(&before).map(|evidence| RouteItem {
                    what: Move::Back,
                    title: title_of(&before),
                    why: format!(
                        "\"{}\" stands on this lesson, and it did not hold: go through it again first.",
                        current.title
                    ),
                    evidence,
                    id: before,
                })
            };
            if let Some(item) = item {
                back += 1;
                items.push(item);
            }
        }
        let progress = seen.lessons.get(&current.id).cloned().unwrap_or_default();
        let steps = current.steps.len();
        let (why, evidence) = if progress.reached > 0 {
            (
                "The lesson under way: finish it before starting another.".to_owned(),
                format!(
                    "{}: step {} of {steps}, last worked on {}",
                    current.id,
                    progress.reached.min(count(steps)),
                    progress.updated
                ),
            )
        } else {
            (
                "The first lesson of the road that is not finished.".to_owned(),
                format!("{}: not started", current.id),
            )
        };
        items.push(RouteItem {
            what: Move::Next,
            id: current.id.clone(),
            title: current.title.clone(),
            why,
            evidence: vec![evidence],
        });
    }

    // 3. A build whose course is read, or that is begun.
    for (course, lessons) in &courses {
        let Some(build) = course.project.map(|p| p()) else {
            continue;
        };
        let ticked = seen.ticked.get(&build.id);
        let done = build
            .milestones
            .iter()
            .filter(|m| ticked.is_some_and(|t| t.contains(&m.id)))
            .count();
        let read = lessons.iter().all(|l| seen.done(&l.id));
        let Some(next) = build
            .milestones
            .iter()
            .find(|m| !ticked.is_some_and(|t| t.contains(&m.id)))
        else {
            continue;
        };
        if !read && done == 0 {
            continue;
        }
        let why = if read {
            format!(
                "Every lesson of \"{}\" is done: the build is where it becomes yours.",
                course.title
            )
        } else {
            "This build is begun: keep it moving beside the lessons.".to_owned()
        };
        items.push(RouteItem {
            what: Move::Build,
            id: build.id.clone(),
            title: format!("{}: {}", build.title, next.title),
            why,
            evidence: vec![
                format!("{done} of {} milestones ticked", build.milestones.len()),
                format!("Next: {}", next.check),
            ],
        });
        break;
    }
    Route { items }
}

/// The lesson a mistake on a build's test is counted against: the first
/// its line names, or else the last lesson of the build's course.
fn lesson_for_test(build: &str, milestone: &str) -> Option<String> {
    if let Some(lesson) = links::test_lessons(build, milestone).first() {
        return Some((*lesson).to_owned());
    }
    let course = learn_content::build(build)?.course;
    let (course, _) = map::course(&course)?;
    (course.lessons)().last().map(|l| l.id.clone())
}

fn evidence_day(evidence: &Evidence) -> &str {
    match evidence {
        Evidence::Question { last_missed, .. } => last_missed,
        Evidence::BuildTest { at, .. } | Evidence::Step { at, .. } => at,
    }
}

/// What the owner has not got hold of yet, the best shown first.
pub fn gaps(seen: &Seen) -> Vec<Gap> {
    let mut by_lesson: BTreeMap<String, Vec<Evidence>> = BTreeMap::new();
    // The pieces of evidence that are the model's judgement, by lesson.
    let mut judged: BTreeMap<String, usize> = BTreeMap::new();
    // A judgement is one a spot and a day, however often it was made.
    let mut told: BTreeSet<(String, &str)> = BTreeSet::new();
    let mut lessons: BTreeMap<String, Option<Lesson>> = BTreeMap::new();
    let mut lesson = |id: &str| {
        lessons
            .entry(id.to_owned())
            .or_insert_with(|| learn_content::lesson(id))
            .clone()
    };
    for (question, tally) in seen.tallies() {
        if tally.missed < 2 {
            continue;
        }
        let id = lesson_of(question);
        let Some(content) = lesson(id) else { continue };
        let Some(step) = content
            .steps
            .iter()
            .position(|s| matches!(s, Step::Question(q) if q.id == question))
        else {
            continue;
        };
        by_lesson
            .entry(id.to_owned())
            .or_default()
            .push(Evidence::Question {
                question: question.to_owned(),
                lesson: id.to_owned(),
                step: count(step),
                missed: tally.missed,
                asked: tally.asked,
                last_missed: tally.last_missed,
            });
    }
    for note in &seen.notes {
        if note.kind.judged() && !told.insert((note.spot.key(), note.at.as_str())) {
            continue;
        }
        let id = match &note.spot {
            Spot::Lesson { lesson: id, step } => {
                if lesson(id).is_none() {
                    continue;
                }
                by_lesson
                    .entry(id.clone())
                    .or_default()
                    .push(Evidence::Step {
                        lesson: id.clone(),
                        step: *step,
                        what: note.kind.what().to_owned(),
                        at: note.at.clone(),
                    });
                id.clone()
            }
            Spot::Build { build, milestone } => {
                let Some(content) = learn_content::build(build) else {
                    continue;
                };
                let Some(m) = content.milestones.iter().find(|m| m.id == *milestone) else {
                    continue;
                };
                let Some(id) = lesson_for_test(build, milestone) else {
                    continue;
                };
                by_lesson
                    .entry(id.clone())
                    .or_default()
                    .push(Evidence::BuildTest {
                        build: build.clone(),
                        milestone: milestone.clone(),
                        check: m.check.clone(),
                        what: note.kind.what().to_owned(),
                        at: note.at.clone(),
                    });
                id
            }
        };
        if note.kind.judged() {
            *judged.entry(id).or_default() += 1;
        }
    }
    let mut out: Vec<Gap> = by_lesson
        .into_iter()
        .filter_map(|(id, evidence)| {
            let content = lesson(&id)?;
            let concepts: Vec<String> = links::link(&id)
                .concepts
                .iter()
                .map(|c| (*c).to_owned())
                .collect();
            let reading = map::course(&content.course)
                .map(|(course, _)| (course.reading)())
                .unwrap_or_default();
            let missed_often = evidence
                .iter()
                .any(|e| matches!(e, Evidence::Question { missed, .. } if *missed >= MISSED_OFTEN));
            // The lesson there is was tried and did not hold, or there is
            // nothing outside to send the owner to: one more is worth
            // writing. Otherwise the course's own reading comes first.
            // Only what was counted weighs here, not the model's judgement.
            let counted = evidence.len() - judged.get(&id).copied().unwrap_or(0);
            let proposal =
                if counted > 0 && (missed_often || counted >= NOT_HELD || reading.is_empty()) {
                    Proposal::NewLesson {
                        about: if concepts.is_empty() {
                            content.title.clone()
                        } else {
                            concepts.join(", ")
                        },
                    }
                } else {
                    Proposal::Reading { reading }
                };
            // A decision stands until something new shows the gap again.
            let latest = evidence.iter().map(evidence_day).max().unwrap_or_default();
            let decision = seen
                .decisions
                .get(&id)
                .filter(|(_, at)| at.as_str() >= latest)
                .map_or(Decision::Open, |(decision, _)| *decision);
            Some(Gap {
                lesson: id,
                lesson_title: content.title,
                course_title: content.course_title,
                concepts,
                evidence,
                proposal,
                // Practice the model writes is offered for a gap not set
                // aside; the service turns it off with the owner's option.
                practice: decision != Decision::Dismissed,
                decision,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        (a.decision != Decision::Open)
            .cmp(&(b.decision != Decision::Open))
            .then(b.evidence.len().cmp(&a.evidence.len()))
            .then(a.lesson.cmp(&b.lesson))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen() -> Seen {
        Seen {
            today: "2026-12-09".into(),
            ..Seen::default()
        }
    }

    fn finish(seen: &mut Seen, lesson: &str, day: &str) {
        seen.lessons.insert(
            lesson.to_owned(),
            Progress {
                reached: 99,
                done: true,
                updated: day.to_owned(),
            },
        );
    }

    fn answer(seen: &mut Seen, question: &str, day: &str, correct: bool) {
        seen.answers.push(Answered {
            question: question.to_owned(),
            at: day.to_owned(),
            correct,
        });
    }

    fn moves(route: &Route) -> Vec<(Move, &str)> {
        route
            .items
            .iter()
            .map(|i| (i.what, i.id.as_str()))
            .collect()
    }

    #[test]
    fn a_fresh_start_is_the_first_lesson() {
        let route = route(&seen());
        assert_eq!(moves(&route), [(Move::Next, "bits.binary")]);
        assert!(route.items[0].evidence[0].contains("not started"));
        assert!(gaps(&seen()).is_empty());
    }

    #[test]
    fn what_is_due_comes_first() {
        let mut s = seen();
        s.due = vec![
            ("bits.binary.three".into(), "2026-12-07".into()),
            ("bits.bytes.ff".into(), "2026-12-09".into()),
        ];
        let route = route(&s);
        assert_eq!(route.items[0].what, Move::Review);
        assert!(route.items[0].why.starts_with("2 questions are due today"));
        assert!(route.items[0].evidence[0].contains("2026-12-07"));
        assert_eq!(route.items[1].what, Move::Next);
        s.due = (0..SITTING)
            .map(|i| (format!("bits.binary.q{i}"), "2026-12-01".into()))
            .collect();
        assert!(
            super::route(&s).items[0]
                .why
                .contains("before anything new")
        );
    }

    #[test]
    fn the_lesson_under_way_comes_before_the_next_unopened() {
        let mut s = seen();
        finish(&mut s, "bits.binary", "2026-12-01");
        s.lessons.insert(
            "bits.signed".into(),
            Progress {
                reached: 4,
                done: false,
                updated: "2026-12-08".into(),
            },
        );
        let route = route(&s);
        // bits.signed stands on bits.bytes, which was skipped.
        assert_eq!(
            moves(&route),
            [(Move::Back, "bits.bytes"), (Move::Next, "bits.signed")]
        );
        assert!(route.items[0].why.contains("not finished"));
        assert!(route.items[1].evidence[0].contains("step 4 of"));
    }

    #[test]
    fn a_lesson_that_did_not_hold_is_gone_back_to() {
        let mut s = seen();
        finish(&mut s, "bits.binary", "2026-12-01");
        finish(&mut s, "bits.bytes", "2026-12-02");
        // One miss is ordinary: review deals with it.
        answer(&mut s, "bits.bytes.ff", "2026-12-02", false);
        assert_eq!(moves(&route(&s)), [(Move::Next, "bits.signed")]);
        // Two questions last answered wrong: the lesson did not hold.
        answer(&mut s, "bits.bytes.f0", "2026-12-03", false);
        let again = route(&s);
        assert_eq!(
            moves(&again),
            [(Move::Back, "bits.bytes"), (Move::Next, "bits.signed")]
        );
        assert_eq!(again.items[0].evidence.len(), 2);
        assert!(again.items[0].evidence[0].contains("bits.bytes.f0"));
        // Answered right since: it holds again.
        answer(&mut s, "bits.bytes.f0", "2026-12-04", true);
        assert_eq!(moves(&route(&s)), [(Move::Next, "bits.signed")]);
        // The tutor judging a check wrong is the model's word: however
        // often, it does not change the route.
        for day in ["2026-12-05", "2026-12-06", "2026-12-07"] {
            s.notes.push(Note {
                at: day.into(),
                spot: Spot::Lesson {
                    lesson: "bits.bytes".into(),
                    step: 3,
                },
                kind: NoteKind::Check,
            });
        }
        assert_eq!(moves(&route(&s)), [(Move::Next, "bits.signed")]);
        // One wrong answer and the whole hint ladder, counted in code,
        // count as two.
        s.notes.push(Note {
            at: "2026-12-08".into(),
            spot: Spot::Lesson {
                lesson: "bits.bytes".into(),
                step: 3,
            },
            kind: NoteKind::Ladder,
        });
        let noted = route(&s);
        assert_eq!(noted.items[0].what, Move::Back);
        assert_eq!(noted.items[0].evidence.len(), 2);
        assert!(noted.items[0].evidence[1].starts_with("step 4: you needed every rung"));
    }

    #[test]
    fn the_tutors_judgement_is_labelled_and_never_alone_a_new_lesson() {
        let mut s = seen();
        let at_step = |day: &str| Note {
            at: day.into(),
            spot: Spot::Lesson {
                lesson: "bits.bytes".into(),
                step: 3,
            },
            kind: NoteKind::Check,
        };
        // Four judgements on three days, two of them on one day.
        for day in ["2026-12-05", "2026-12-05", "2026-12-06", "2026-12-07"] {
            s.notes.push(at_step(day));
        }
        let found = gaps(&s);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].evidence.len(), 3, "once a spot and a day");
        assert!(found[0].evidence.iter().all(|e| matches!(
            e,
            Evidence::Step { what, .. } if what.starts_with("The tutor's judgement, not checked")
        )));
        // Three pieces of evidence, all of them the model's: reading, not
        // a new lesson.
        assert!(matches!(&found[0].proposal, Proposal::Reading { .. }));
        // With three misses of a question counted, a new lesson is proposed.
        for day in ["2026-12-01", "2026-12-02", "2026-12-03"] {
            answer(&mut s, "bits.bytes.ff", day, false);
        }
        assert!(matches!(&gaps(&s)[0].proposal, Proposal::NewLesson { .. }));
    }

    #[test]
    fn a_build_is_offered_when_its_course_is_read_or_it_is_begun() {
        let mut s = seen();
        assert!(!route(&s).items.iter().any(|i| i.what == Move::Build));
        s.ticked
            .entry("riscv".into())
            .or_default()
            .insert("m1_decode".into());
        let begun = route(&s);
        let build = begun.items.last().expect("an item");
        assert_eq!((build.what, build.id.as_str()), (Move::Build, "riscv"));
        assert!(build.title.ends_with("Registers and the ALU"));
        assert!(build.why.contains("begun"));
        assert_eq!(build.evidence[1], "Next: cargo test --test m2_arithmetic");
        let mut read = seen();
        let (course, _) = map::course("bits").expect("bits");
        for lesson in (course.lessons)() {
            finish(&mut read, &lesson.id, "2026-12-01");
        }
        let route = route(&read);
        let build = route
            .items
            .iter()
            .find(|i| i.what == Move::Build)
            .expect("the build");
        assert!(build.why.contains("Every lesson"));
        assert!(build.evidence[0].starts_with("0 of "));
    }

    #[test]
    fn a_gap_names_what_shows_it() {
        let mut s = seen();
        answer(&mut s, "bits.bytes.ff", "2026-12-01", false);
        assert!(gaps(&s).is_empty(), "one miss is not a gap");
        answer(&mut s, "bits.bytes.ff", "2026-12-02", false);
        answer(&mut s, "bits.bytes.ff", "2026-12-03", true);
        let found = gaps(&s);
        assert_eq!(found.len(), 1);
        let gap = &found[0];
        assert_eq!(gap.lesson, "bits.bytes");
        assert_eq!(gap.lesson_title, "Hex, bytes and what memory looks like");
        assert!(gap.concepts.iter().any(|c| c == "hexadecimal"));
        let step = learn_content::lesson("bits.bytes")
            .expect("lesson")
            .steps
            .iter()
            .position(|s| matches!(s, Step::Question(q) if q.id == "bits.bytes.ff"))
            .expect("the question");
        assert_eq!(
            gap.evidence,
            [Evidence::Question {
                question: "bits.bytes.ff".into(),
                lesson: "bits.bytes".into(),
                step: count(step),
                missed: 2,
                asked: 3,
                last_missed: "2026-12-02".into(),
            }]
        );
        // The course has reading, and the lesson was missed only twice.
        assert!(matches!(&gap.proposal, Proposal::Reading { reading } if !reading.is_empty()));
        // Missed a third time: the lesson there is did not do it.
        answer(&mut s, "bits.bytes.ff", "2026-12-04", false);
        let found = gaps(&s);
        assert!(matches!(
            &found[0].proposal,
            Proposal::NewLesson { about } if about.contains("hexadecimal")
        ));
    }

    #[test]
    fn a_build_test_is_evidence_for_the_lesson_it_leans_on() {
        let mut s = seen();
        s.notes.push(Note {
            at: "2026-12-05".into(),
            spot: Spot::Build {
                build: "riscv".into(),
                milestone: "m7_cache".into(),
            },
            kind: NoteKind::Ladder,
        });
        // A note about something that is no longer there shows nothing.
        s.notes.push(Note {
            at: "2026-12-05".into(),
            spot: Spot::Build {
                build: "riscv".into(),
                milestone: "gone".into(),
            },
            kind: NoteKind::Ladder,
        });
        let found = gaps(&s);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lesson, "bits.cache");
        assert!(matches!(
            &found[0].evidence[0],
            Evidence::BuildTest { check, what, .. }
                if check == "cargo test --test m7_cache" && what.contains("every rung")
        ));
    }

    #[test]
    fn a_decision_stands_until_the_gap_shows_again() {
        let mut s = seen();
        answer(&mut s, "bits.bytes.ff", "2026-12-01", false);
        answer(&mut s, "bits.bytes.ff", "2026-12-02", false);
        s.decisions.insert(
            "bits.bytes".into(),
            (Decision::Dismissed, "2026-12-03".into()),
        );
        assert_eq!(gaps(&s)[0].decision, Decision::Dismissed);
        // A gap set aside is offered no practice.
        assert!(!gaps(&s)[0].practice);
        answer(&mut s, "bits.bytes.ff", "2026-12-06", false);
        assert_eq!(gaps(&s)[0].decision, Decision::Open);
        assert!(gaps(&s)[0].practice);
        // Open gaps come before decided ones.
        answer(&mut s, "bits.binary.three", "2026-12-01", false);
        answer(&mut s, "bits.binary.three", "2026-12-02", false);
        s.decisions.insert(
            "bits.binary".into(),
            (Decision::Accepted, "2026-12-08".into()),
        );
        let found = gaps(&s);
        assert_eq!(
            found.iter().map(|g| g.lesson.as_str()).collect::<Vec<_>>(),
            ["bits.bytes", "bits.binary"]
        );
    }
}
