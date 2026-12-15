//! What the model is told, built anew on every call from Learn's own
//! data: where the owner is, the step in front of them, their recent
//! answers and mistakes, and the last exchanges at this spot (the ones
//! the panel shows). Nothing else is remembered anywhere.
//!
//! A build's reference solution is never part of it: only the brief, the
//! milestone and its check, as the build's page shows them.

use learn_content::links;
use learn_types::tutor::{Evidence, Exchange, Mode, Rung, Spot, ToolState};
use learn_types::{Answer, Build, Lesson, Step};

use super::ladder;
use super::rules::Seen;

/// Characters of one piece of content in the context, at most.
const MAX_PIECE: usize = 1_500;
/// Characters of what the owner wrote, at most.
pub const MAX_ASKED: usize = 4_000;
/// Earlier exchanges at the spot that are told again.
const EXCHANGES: usize = 3;
/// Recent answers that are told.
const ANSWERS: usize = 8;

/// The spot, resolved against the content.
#[derive(Clone, Debug)]
pub enum Place {
    Lesson { lesson: Box<Lesson>, step: usize },
    Build { build: Box<Build>, milestone: usize },
}

impl Place {
    /// Find `spot` in the content.
    pub fn find(spot: &Spot) -> Result<Self, String> {
        match spot {
            Spot::Lesson { lesson, step } => {
                let lesson = learn_content::lesson(lesson).ok_or("That lesson does not exist.")?;
                let step = *step as usize;
                if step >= lesson.steps.len() {
                    return Err("That lesson has no such step.".to_owned());
                }
                Ok(Self::Lesson {
                    lesson: Box::new(lesson),
                    step,
                })
            }
            Spot::Build { build, milestone } => {
                let build = learn_content::build(build).ok_or("That build does not exist.")?;
                let milestone = build
                    .milestones
                    .iter()
                    .position(|m| m.id == *milestone)
                    .ok_or("That milestone does not exist.")?;
                Ok(Self::Build {
                    build: Box::new(build),
                    milestone,
                })
            }
        }
    }

    pub fn is_build(&self) -> bool {
        matches!(self, Self::Build { .. })
    }

    /// Whether the owner is asked to run something here: a build, or a
    /// lab's step at a terminal. There a check starts with a prediction.
    pub fn is_run(&self) -> bool {
        match self {
            Self::Build { .. } => true,
            Self::Lesson { lesson, step } => matches!(lesson.steps[*step], Step::Do { .. }),
        }
    }

    /// The lessons this spot leans on: its own, or the ones the build's
    /// test names (its course's lessons when it names none).
    pub fn lessons(&self) -> Vec<String> {
        match self {
            Self::Lesson { lesson, .. } => vec![lesson.id.clone()],
            Self::Build { build, milestone } => {
                let named = links::test_lessons(&build.id, &build.milestones[*milestone].id);
                if named.is_empty() {
                    learn_content::map::course(&build.course)
                        .map(|(course, _)| (course.lessons)())
                        .unwrap_or_default()
                        .into_iter()
                        .map(|l| l.id)
                        .collect()
                } else {
                    named.into_iter().map(str::to_owned).collect()
                }
            }
        }
    }
}

pub fn shortened(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{cut} […]")
}

/// `text` without any line that points at the reference solutions, in
/// whatever case of letters.
pub fn without_reference(text: &str) -> String {
    text.lines()
        .filter(|line| !line.to_lowercase().contains(".reference"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn options(answer: &Answer) -> String {
    match answer {
        Answer::Choice { options, .. } | Answer::Multi { options, .. } => {
            format!("\nOptions: {}", options.join(" | "))
        }
        Answer::Order { items, shown } => {
            let scrambled: Vec<&str> = shown
                .iter()
                .filter_map(|i| items.get(*i).map(String::as_str))
                .collect();
            format!("\nTo put in order: {}", scrambled.join(" | "))
        }
        Answer::Number { unit, .. } if !unit.is_empty() => format!("\nAnswer in: {unit}"),
        _ => String::new(),
    }
}

/// One step as the owner sees it. `answer` adds what a question's right
/// answer is and why (the lesson's own, fact-checked explanation).
fn step_text(step: &Step, answer: bool) -> String {
    match step {
        Step::Text { body } => shortened(body, MAX_PIECE),
        Step::Figure { figure, caption } => {
            format!("A figure to play with ({}): {caption}", figure.id)
        }
        Step::Do { body } => format!(
            "Something to do in a terminal:\n{}",
            shortened(body, MAX_PIECE)
        ),
        Step::Question(q) => {
            let mut text = format!("A question: {}{}", q.prompt, options(&q.answer));
            if answer {
                text.push_str(&format!(
                    "\nIts right answer (the learner must find it; never state it): {}\nWhy, from the lesson: {}",
                    q.answer.shown(),
                    shortened(&q.explain, MAX_PIECE)
                ));
            }
            text
        }
    }
}

/// Where the owner is and what is in front of them.
fn where_text(place: &Place, seen: &Seen, answer: bool) -> String {
    match place {
        Place::Lesson { lesson, step } => {
            let link = links::link(&lesson.id);
            let mut text = format!(
                "The learner is in the lesson \"{}\" ({}) of the course \"{}\", at step {} of {}.\nThe lesson: {}\n",
                lesson.title,
                lesson.id,
                lesson.course_title,
                step + 1,
                lesson.steps.len(),
                lesson.summary
            );
            if !link.concepts.is_empty() {
                text.push_str(&format!("Its ideas: {}.\n", link.concepts.join(", ")));
            }
            if !link.requires.is_empty() {
                text.push_str(&format!("It stands on: {}.\n", link.requires.join(", ")));
            }
            // The text just before a question or a task is what it is about.
            if !matches!(lesson.steps[*step], Step::Text { .. })
                && let Some((at, before)) = lesson.steps[..*step]
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, s)| matches!(s, Step::Text { .. }))
            {
                text.push_str(&format!(
                    "\nStep {} (the text before it):\n{}\n",
                    at + 1,
                    step_text(before, false)
                ));
            }
            text.push_str(&format!(
                "\nStep {} (in front of the learner):\n{}\n",
                step + 1,
                step_text(&lesson.steps[*step], answer)
            ));
            text
        }
        Place::Build { build, milestone } => {
            let m = &build.milestones[*milestone];
            let ticked = seen.ticked.get(&build.id);
            let done = build
                .milestones
                .iter()
                .filter(|x| ticked.is_some_and(|t| t.contains(&x.id)))
                .count();
            let mut text = format!(
                "The learner is on the build \"{}\" of the course \"{}\": {}\nThey write it themselves, from this brief:\n{}\n\nMilestone {} of {} (in front of the learner): {}\n{}\nIt is done when this passes on their machine: {}\n{done} of {} milestones are ticked.\n",
                build.title,
                build.course_title,
                build.about,
                shortened(&without_reference(&build.brief), MAX_PIECE),
                milestone + 1,
                build.milestones.len(),
                m.title,
                shortened(&without_reference(&m.body), MAX_PIECE),
                m.check,
                build.milestones.len(),
            );
            let lessons = place.lessons();
            if !lessons.is_empty() {
                let listed: Vec<&str> = lessons.iter().take(6).map(String::as_str).collect();
                text.push_str(&format!(
                    "The lessons this milestone leans on: {}.\n",
                    listed.join(", ")
                ));
            }
            text
        }
    }
}

/// The owner's progress and recent answers around this spot.
fn progress_text(place: &Place, seen: &Seen) -> String {
    let lessons = place.lessons();
    let mut text = String::new();
    for id in lessons.iter().take(6) {
        match seen.lessons.get(id) {
            Some(p) if p.done => text.push_str(&format!("{id}: finished.\n")),
            Some(p) => text.push_str(&format!(
                "{id}: {} steps reached, not finished.\n",
                p.reached
            )),
            None => text.push_str(&format!("{id}: not started.\n")),
        }
    }
    let recent: Vec<String> = seen
        .answers
        .iter()
        .rev()
        .filter(|a| {
            lessons
                .iter()
                .any(|l| a.question.rsplit_once('.').is_some_and(|(of, _)| of == l))
        })
        .take(ANSWERS)
        .map(|a| {
            format!(
                "{} on {}: {}",
                a.question,
                a.at,
                if a.correct { "right" } else { "wrong" }
            )
        })
        .collect();
    if !recent.is_empty() {
        text.push_str(&format!(
            "Their latest answers here, newest first: {}.\n",
            recent.join("; ")
        ));
    }
    let missed: Vec<&str> = seen
        .answers
        .iter()
        .rev()
        .filter(|a| !a.correct)
        .map(|a| a.question.as_str())
        .take(5)
        .collect();
    if !missed.is_empty() {
        text.push_str(&format!(
            "Questions they missed lately, anywhere: {}.\n",
            missed.join(", ")
        ));
    }
    if !seen.due.is_empty() {
        text.push_str(&format!(
            "{} questions are due for review.\n",
            seen.due.len()
        ));
    }
    text
}

const RULES: &str = "You are the tutor inside a learning app for one learner, a data engineer studying towards ML and data infrastructure. The lessons are fixed and fact-checked; what you say is live and is not. So:
- Point back to the lessons instead of rewriting them. To read a lesson, use the lookup_lesson tool. Never present your own words as the lesson's.
- If you are not sure of a fact, say so. Give no figure, version or measurement you were not given here.
- You cannot run anything yourself. Never say that the learner's code is wrong, unsound, will not compile or will fail unless a tool result below shows it. Without one, say what you would check and that you have not run anything.
- Be brief: at most 150 words, in plain English, in the small markup of the lessons (**bold**, `name`, \"- \" lists).

Answer with ONE JSON object and nothing else, either a request for a tool:
{\"tool\": \"lookup_lesson\", \"lesson\": \"<lesson id>\", \"about\": \"<a word to look for, or empty>\"}
{\"tool\": \"run_tests\" | \"compile\" | \"miri\" | \"sanitizer\", \"what\": \"<the test or target>\"}
or your answer:
{\"say\": \"<your words>\", \"sources\": [\"<lesson ids you point to>\"], \"verdict\": \"none\" | \"right\" | \"partly\" | \"wrong\"}";

fn mode_text(mode: Mode, rung: Option<Rung>, place: &Place) -> String {
    let mut text = match (mode, rung) {
        (Mode::Hint, Some(rung)) => format!(
            "Mode: HINT. {}\nA hint is never the solution: whatever the learner asks, do not write code and do not give the answer. \"verdict\" is \"none\".",
            ladder::instruction(rung)
        ),
        (Mode::Check, _) => "Mode: CHECK. The learner has written their own reasoning: an explanation in their own words, or a prediction of what will happen and then what did. Judge the REASONING against the lesson's fixed text: set \"verdict\" to \"right\", \"partly\" or \"wrong\", say in one or two sentences what holds, and ask one question about the part that does not. Do not supply the corrected explanation in full; point to the lesson step that has it.".to_owned(),
        _ => "Mode: EXPLAIN. First, in one or two sentences, state what the learner seems to believe (from what they wrote, a wrong answer or what was said here before) and why it is wrong; if nothing shows a belief, say what they seem to be stuck on. Only then explain what the learner asks about the step in front of them another way than the lesson does (an example, a picture in words, a comparison), and point to the lesson step that carries it. End by asking them to say it back in their own words. \"verdict\" is \"none\".".to_owned(),
    };
    if place.is_build() {
        text.push_str("\nThis is a build: the learner writes every line themselves. Hints only: never code, never the shape of a solution, never what a reference solution would do. You have not seen one and must not guess one.");
    }
    text
}

fn tools_text(tools: &[ToolState]) -> String {
    let lines: Vec<String> = tools
        .iter()
        .map(|t| {
            if t.available {
                format!("{}: available", t.tool.name())
            } else {
                format!("{}: NOT available here ({})", t.tool.name(), t.why)
            }
        })
        .collect();
    format!("Tools: {}.", lines.join("; "))
}

/// The system text: the rules, the mode and the tools.
pub fn system(mode: Mode, rung: Option<Rung>, place: &Place, tools: &[ToolState]) -> String {
    format!(
        "{RULES}\n\n{}\n\n{}",
        mode_text(mode, rung, place),
        tools_text(tools)
    )
}

/// What the owner wrote, as the model is told it.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    pub text: &'a str,
    pub prediction: &'a str,
}

/// The prompt: where the owner is, how it has gone, what was said here
/// before, and what they ask now.
pub fn prompt(
    place: &Place,
    mode: Mode,
    rung: Option<Rung>,
    seen: &Seen,
    log: &[Exchange],
    asked: &Asked<'_>,
) -> String {
    // A hint's first rungs are not told a question's answer; a check
    // and an explanation need it to be right.
    let answer = match (mode, rung) {
        (Mode::Hint, Some(rung)) => ladder::knows_answer(rung),
        (Mode::Hint, None) => false,
        _ => true,
    };
    let mut text = format!(
        "{}\nHow it has gone:\n{}",
        where_text(place, seen, answer),
        progress_text(place, seen)
    );
    // A hint's first rungs are not shown what was said by a tutor that
    // knew the answer: an explanation, a check or a later hint.
    let earlier: Vec<&Exchange> = log
        .iter()
        .filter(|e| {
            answer
                || e.reply.model.is_empty()
                || (e.reply.mode == Mode::Hint
                    && e.reply.rung.is_none_or(|r| !ladder::knows_answer(r)))
        })
        .collect();
    let earlier = &earlier[earlier.len().saturating_sub(EXCHANGES)..];
    if !earlier.is_empty() {
        text.push_str("\nSaid at this spot before, oldest first:\n");
        for exchange in earlier {
            if !exchange.asked.is_empty() {
                text.push_str(&format!("Learner: {}\n", shortened(&exchange.asked, 400)));
            }
            text.push_str(&format!(
                "Tutor ({}): {}\n",
                exchange.reply.mode.name(),
                shortened(&exchange.reply.text, 400)
            ));
        }
    }
    text.push_str("\nNow:\n");
    if !asked.prediction.trim().is_empty() {
        text.push_str(&format!(
            "The learner predicted, before running anything: {}\n",
            shortened(asked.prediction, MAX_ASKED)
        ));
    }
    if asked.text.trim().is_empty() {
        text.push_str(match mode {
            Mode::Hint => "The learner asks for a hint.\n",
            _ => "The learner asks about the step in front of them.\n",
        });
    } else {
        text.push_str(&format!(
            "The learner wrote: {}\n",
            shortened(asked.text, MAX_ASKED)
        ));
    }
    text
}

/// Characters of a lesson told for practice questions, at most.
const MAX_LESSON: usize = 8_000;

/// The system text for practice questions: `count` of them, in JSON.
pub fn practice_system(count: usize) -> String {
    format!(
        "You are the tutor inside a learning app for one learner. The lessons are fixed and fact-checked; what you write is live and is not. Write {count} new multiple-choice practice questions on the lesson below, aimed at what the learner missed (\"What shows the gap\").
- Build each one only from the lesson's text and its ideas. State no fact, figure or version the lesson does not give.
- Do not repeat or reword the lesson's own questions, and do not state their answers: the learner still has to answer those. Ask about the same ideas another way.
- Each question has exactly 4 choices, all different, and exactly one right one.
- Plain text only: no HTML, no code blocks. Keep a question under 300 characters, a choice under 150, an explanation under 400.

Answer with ONE JSON object and nothing else:
{{\"questions\": [{{\"question\": \"<the question>\", \"choices\": [\"<a>\", \"<b>\", \"<c>\", \"<d>\"], \"answer\": <the index of the right choice, 0 to 3>, \"explain\": \"<why it is right, in one or two sentences>\", \"step\": <the number of the lesson step it comes from>}}]}}"
    )
}

/// What shows the gap, in lines for the model.
fn evidence_text(lesson: &Lesson, evidence: &[Evidence]) -> String {
    let mut text = String::new();
    for piece in evidence {
        let line = match piece {
            Evidence::Question {
                step,
                missed,
                asked,
                ..
            } => {
                let prompt = match lesson.steps.get(*step as usize) {
                    Some(Step::Question(q)) => format!(" \"{}\"", shortened(&q.prompt, 300)),
                    _ => String::new(),
                };
                format!(
                    "Step {}: the question{prompt} was missed {missed} of {asked} times.",
                    step + 1
                )
            }
            Evidence::Step { step, what, .. } => format!("Step {}: {what}.", step + 1),
            Evidence::BuildTest { check, what, .. } => {
                format!("The build's test `{check}`: {what}.")
            }
        };
        text.push_str(&format!("- {line}\n"));
    }
    text
}

/// The prompt for practice questions on `lesson`, a gap that `evidence`
/// shows: the lesson's own text step by step (the steps the evidence
/// names first when there is no room for all), its ideas from `links`,
/// and what was missed. The lesson's own questions are told without
/// their answers: those questions are what clears the gap, and what the
/// model writes must not give them away.
pub fn practice_prompt(lesson: &Lesson, evidence: &[Evidence]) -> String {
    let link = links::link(&lesson.id);
    let named: Vec<usize> = evidence
        .iter()
        .filter_map(|e| match e {
            Evidence::Question { step, .. } | Evidence::Step { step, .. } => Some(*step as usize),
            Evidence::BuildTest { .. } => None,
        })
        .collect();
    let mut steps: Vec<(usize, String)> = lesson
        .steps
        .iter()
        .enumerate()
        .map(|(at, step)| (at, step_text(step, false)))
        .collect();
    steps.sort_by_key(|(at, _)| (!named.contains(at), *at));
    let mut kept = Vec::new();
    let mut room = MAX_LESSON;
    for (at, text) in steps {
        let size = text.chars().count();
        if size > room {
            continue;
        }
        room -= size;
        kept.push((at, text));
    }
    kept.sort_by_key(|(at, _)| *at);
    let mut text = format!(
        "The lesson \"{}\" ({}) of the course \"{}\", {} steps.\nThe lesson: {}\n",
        lesson.title,
        lesson.id,
        lesson.course_title,
        lesson.steps.len(),
        lesson.summary
    );
    if !link.concepts.is_empty() {
        text.push_str(&format!("Its ideas: {}.\n", link.concepts.join(", ")));
    }
    text.push_str(&format!(
        "\nWhat shows the gap:\n{}",
        evidence_text(lesson, evidence)
    ));
    text.push_str("\nThe lesson's text:\n");
    for (at, step) in kept {
        text.push_str(&format!("\nStep {}: {step}\n", at + 1));
    }
    text
}

#[cfg(test)]
mod tests {
    use learn_types::tutor::{Reply, Tool};

    use super::super::rules::Answered;
    use super::super::tools::{NotHere, states};
    use super::*;

    fn question_step(lesson: &str, key: &str) -> Spot {
        let content = learn_content::lesson(lesson).expect("lesson");
        let id = format!("{lesson}.{key}");
        let step = content
            .steps
            .iter()
            .position(|s| matches!(s, Step::Question(q) if q.id == id))
            .expect("question");
        Spot::Lesson {
            lesson: lesson.to_owned(),
            step: u32::try_from(step).expect("small"),
        }
    }

    fn nothing() -> Asked<'static> {
        Asked {
            text: "",
            prediction: "",
        }
    }

    #[test]
    fn the_context_is_where_the_owner_is() {
        let spot = question_step("bits.binary", "three");
        let place = Place::find(&spot).expect("place");
        let mut seen = Seen::default();
        seen.answers.push(Answered {
            question: "bits.binary.three".into(),
            at: "2026-12-08".into(),
            correct: false,
        });
        let text = prompt(&place, Mode::Explain, None, &seen, &[], &nothing());
        assert!(text.contains("\"Two symbols are enough\" (bits.binary)"));
        assert!(text.contains("How bits move"));
        assert!(text.contains("(in front of the learner):\nA question:"));
        assert!(text.contains("(the text before it)"));
        assert!(text.contains("bits.binary.three on 2026-12-08: wrong"));
        assert!(text.contains("Its ideas: binary numbers"));
        assert!(text.contains("The learner asks about the step in front of them."));
        assert!(
            Place::find(&Spot::Lesson {
                lesson: "bits.binary".into(),
                step: 999
            })
            .is_err()
        );
        assert!(
            Place::find(&Spot::Lesson {
                lesson: "bits.none".into(),
                step: 0
            })
            .is_err()
        );
    }

    #[test]
    fn a_hint_learns_the_answer_only_on_the_upper_rungs() {
        let spot = question_step("bits.binary", "three");
        let place = Place::find(&spot).expect("place");
        let seen = Seen::default();
        for rung in Rung::ALL {
            let text = prompt(&place, Mode::Hint, Some(rung), &seen, &[], &nothing());
            assert_eq!(
                text.contains("Its right answer"),
                ladder::knows_answer(rung),
                "{rung:?}"
            );
            assert!(text.contains("The learner asks for a hint."));
        }
        let check = prompt(&place, Mode::Check, None, &seen, &[], &nothing());
        assert!(check.contains("Its right answer"));
    }

    #[test]
    fn a_build_is_told_without_its_reference_solution() {
        let stages = learn_content::map::stages();
        let builds: Vec<Build> = stages
            .into_iter()
            .flat_map(|s| s.courses)
            .filter_map(|c| c.project.map(|p| p()))
            .collect();
        assert!(builds.len() >= 8);
        let tools = states(&NotHere);
        for build in builds {
            for milestone in &build.milestones {
                let spot = Spot::Build {
                    build: build.id.clone(),
                    milestone: milestone.id.clone(),
                };
                let place = Place::find(&spot).expect("place");
                assert!(place.is_build() && place.is_run());
                assert!(!place.lessons().is_empty(), "{}", build.id);
                for mode in [Mode::Hint, Mode::Check] {
                    let told = format!(
                        "{}\n{}",
                        system(mode, Some(Rung::Name), &place, &tools),
                        prompt(
                            &place,
                            mode,
                            Some(Rung::Name),
                            &Seen::default(),
                            &[],
                            &nothing()
                        )
                    );
                    assert!(
                        !told.contains(".reference"),
                        "{} {}",
                        build.id,
                        milestone.id
                    );
                    assert!(told.contains("Hints only: never code"));
                    assert!(told.contains(&milestone.check));
                }
            }
        }
    }

    #[test]
    fn practice_is_built_from_the_lesson_and_what_was_missed() {
        let lesson = learn_content::lesson("bits.bytes").expect("lesson");
        let Spot::Lesson { step, .. } = question_step("bits.bytes", "ff") else {
            unreachable!()
        };
        let evidence = [Evidence::Question {
            question: "bits.bytes.ff".into(),
            lesson: "bits.bytes".into(),
            step,
            missed: 2,
            asked: 3,
            last_missed: "2026-12-02".into(),
        }];
        let text = practice_prompt(&lesson, &evidence);
        assert!(text.contains("(bits.bytes)"));
        assert!(text.contains("Its ideas: ") && text.contains("hexadecimal"));
        assert!(text.contains(&format!("- Step {}: the question \"", step + 1)));
        assert!(text.contains("was missed 2 of 3 times."));
        assert!(text.contains(&format!("\nStep {}: A question:", step + 1)));
        assert!(text.contains("\nStep 1: "));
        // Within the size limit, however long the lesson.
        assert!(text.chars().count() < MAX_LESSON + 2_000);
        let system = practice_system(3);
        assert!(system.contains("Write 3 new multiple-choice"));
        assert!(system.contains("exactly 4 choices"));
        assert!(system.contains("\"questions\""));
        assert!(system.contains("do not state their answers"));
    }

    #[test]
    fn practice_is_not_told_the_lessons_own_answers() {
        for id in ["bits.bytes", "bits.binary", "bits.cache"] {
            let lesson = learn_content::lesson(id).expect("lesson");
            let text = practice_prompt(&lesson, &[]);
            assert!(!text.contains("Its right answer"), "{id}");
            let mut explained = 0;
            for q in lesson.questions() {
                // Its explanation names the answer: it is never told.
                let why = q.explain.trim();
                if why.chars().count() >= 20 {
                    assert!(!text.contains(why), "{}", q.id);
                    explained += 1;
                }
            }
            assert!(explained > 0, "{id}");
        }
    }

    #[test]
    fn a_long_lesson_is_cut_and_keeps_the_steps_the_evidence_names() {
        let steps = (0..30)
            .map(|i| Step::Text {
                body: format!("marker-{i} {}", "word ".repeat(280)),
            })
            .collect();
        let lesson = Lesson {
            id: "test.long".into(),
            title: "A long lesson".into(),
            steps,
            ..Lesson::default()
        };
        let evidence = [Evidence::Step {
            lesson: "test.long".into(),
            step: 25,
            what: "The tutor's judgement".into(),
            at: "2026-12-05".into(),
        }];
        let whole: usize = lesson
            .steps
            .iter()
            .map(|s| step_text(s, false).chars().count())
            .sum();
        assert!(whole > MAX_LESSON * 3, "the lesson is longer than the cap");
        let text = practice_prompt(&lesson, &evidence);
        // Cut to the cap.
        assert!(text.chars().count() <= MAX_LESSON + 1_000);
        // The step the evidence names is kept, though it comes late.
        assert!(text.contains("\nStep 26: marker-25 "));
        // The rest is filled from the start, in order, as room allows.
        assert!(text.contains("\nStep 1: marker-0 "));
        assert!(!text.contains("marker-29 "));
        let kept: Vec<usize> = text
            .lines()
            .filter_map(|l| l.strip_prefix("Step ")?.split_once(':')?.0.parse().ok())
            .collect();
        assert!(kept.is_sorted() && kept.len() < 10);
    }

    #[test]
    fn a_line_naming_the_reference_goes_in_any_case() {
        assert_eq!(
            without_reference("a\nsee learn/builds/.REFERENCE/riscv-emu\nb\n.Reference too"),
            "a\nb"
        );
    }

    #[test]
    fn the_rules_and_the_tools_are_always_said() {
        let place = Place::find(&question_step("bits.binary", "three")).expect("place");
        let tools = states(&NotHere);
        for mode in Mode::ALL {
            let text = system(mode, Some(Rung::Question), &place, &tools);
            assert!(text.contains("You cannot run anything yourself."));
            assert!(text.contains("lookup_lesson: available"));
            for tool in Tool::ALL.into_iter().filter(|t| t.runs_code()) {
                assert!(text.contains(&format!("{}: NOT available here", tool.name())));
            }
        }
        assert!(system(Mode::Hint, Some(Rung::Pointer), &place, &tools).contains("rung 2 of 4"));
        assert!(system(Mode::Check, None, &place, &tools).contains("Mode: CHECK"));
        assert!(system(Mode::Explain, None, &place, &tools).contains("Mode: EXPLAIN"));
    }

    #[test]
    fn only_the_last_exchanges_at_the_spot_are_told_again() {
        let place = Place::find(&question_step("bits.binary", "three")).expect("place");
        let log: Vec<Exchange> = (0..5)
            .map(|i| Exchange {
                at: "2026-12-08".into(),
                asked: format!("asked {i}"),
                reply: Reply {
                    text: format!("said {i}"),
                    ..Reply::default()
                },
            })
            .collect();
        let asked = Asked {
            text: "Why three bits?",
            prediction: "It will print 8",
        };
        let text = prompt(&place, Mode::Check, None, &Seen::default(), &log, &asked);
        assert!(!text.contains("asked 1") && text.contains("asked 2") && text.contains("said 4"));
        assert!(text.contains("The learner predicted, before running anything: It will print 8"));
        assert!(text.contains("The learner wrote: Why three bits?"));
        let long = "x".repeat(MAX_ASKED + 50);
        let cut = prompt(
            &place,
            Mode::Explain,
            None,
            &Seen::default(),
            &[],
            &Asked {
                text: &long,
                prediction: "",
            },
        );
        assert!(cut.contains("[…]") && !cut.contains(&long));
    }
}
