//! The tools the model may ask for, behind one interface.
//!
//! `lookup_lesson` reads the fixed lessons and works everywhere. The
//! tools that run the owner's code (tests, a compile, Miri, sanitizers)
//! run only on the owner's laptop, through the desktop app: from the web
//! there is [`NotHere`], which runs nothing and says so. The laptop's
//! own implementation of [`Tools`] comes with the desktop work.

use learn_types::Step;
use learn_types::tutor::{Spot, Tool, ToolRun, ToolState};

/// Characters of a lesson handed to the model in one lookup, at most.
const MAX_LOOKUP: usize = 6_000;
/// Characters of one step in a lookup, at most.
const MAX_STEP: usize = 900;

/// The tools that run the owner's code, wherever the tutor is running.
pub trait Tools {
    /// Whether `tool` can be used here, and why not.
    fn state(&self, tool: Tool) -> ToolState;

    /// Run `tool` on the owner's work at `spot`. `asked` is what the
    /// model asked for (a test's name, a file). It must not claim a run
    /// that did not happen: `ran` is false unless the tool really ran.
    fn run(&self, tool: Tool, spot: &Spot, asked: &str) -> ToolRun;
}

/// Why the tools that run code are not available from the web.
pub const ONLY_ON_LAPTOP: &str = "Only on your laptop, through the desktop app.";

/// The web's tools: nothing that runs code is available.
#[derive(Clone, Copy, Debug, Default)]
pub struct NotHere;

impl Tools for NotHere {
    fn state(&self, tool: Tool) -> ToolState {
        ToolState {
            tool,
            available: false,
            why: ONLY_ON_LAPTOP.to_owned(),
        }
    }

    fn run(&self, tool: Tool, _spot: &Spot, asked: &str) -> ToolRun {
        ToolRun {
            tool,
            asked: asked.to_owned(),
            ran: false,
            passed: false,
            output: format!(
                "{} is not available here: it runs {}",
                tool.name(),
                ONLY_ON_LAPTOP.to_lowercase()
            ),
        }
    }
}

/// Every tool's state: the lookup always works, the rest are `tools`'.
pub fn states(tools: &dyn Tools) -> Vec<ToolState> {
    Tool::ALL
        .into_iter()
        .map(|tool| {
            if tool.runs_code() {
                let mut state = tools.state(tool);
                state.tool = tool;
                state
            } else {
                ToolState {
                    tool,
                    available: true,
                    why: String::new(),
                }
            }
        })
        .collect()
}

fn shortened(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{cut} […]")
}

/// The fixed text of the lesson `id`, step by step, for the model to
/// point back to. With `about`, the steps that mention it come first and
/// the others are left out when there is no room. `answers` says whether
/// the questions' answers and explanations are included.
pub fn lookup_lesson(id: &str, about: &str, answers: bool) -> ToolRun {
    let asked = if about.trim().is_empty() {
        id.to_owned()
    } else {
        format!("{id} ({})", about.trim())
    };
    let Some(lesson) = learn_content::lesson(id.trim()) else {
        return ToolRun {
            tool: Tool::LookupLesson,
            asked,
            ran: true,
            passed: false,
            output: format!("There is no lesson \"{}\".", id.trim()),
        };
    };
    let needle = about.trim().to_lowercase();
    let mut steps: Vec<(usize, bool, String)> = lesson
        .steps
        .iter()
        .enumerate()
        .map(|(at, step)| {
            let text = match step {
                Step::Text { body } => body.clone(),
                Step::Figure { caption, .. } => format!("(a figure) {caption}"),
                Step::Do { body } => format!("(in a terminal) {body}"),
                Step::Question(q) if answers => {
                    format!(
                        "(a question) {}\nAnswer: {}\n{}",
                        q.prompt,
                        q.answer.shown(),
                        q.explain
                    )
                }
                Step::Question(q) => format!("(a question) {}", q.prompt),
            };
            let hit = !needle.is_empty() && text.to_lowercase().contains(&needle);
            (at, hit, shortened(&text, MAX_STEP))
        })
        .collect();
    // Steps that mention what was asked about first; each kept in order.
    steps.sort_by_key(|(at, hit, _)| (!*hit, *at));
    let mut kept = Vec::new();
    let mut room = MAX_LOOKUP;
    for (at, _, text) in steps {
        let size = text.chars().count();
        if size > room {
            break;
        }
        room -= size;
        kept.push((at, text));
    }
    kept.sort_by_key(|(at, _)| *at);
    let mut output = format!(
        "Lesson {} \"{}\" ({}). {}\n",
        lesson.id, lesson.title, lesson.course_title, lesson.summary
    );
    for (at, text) in kept {
        output.push_str(&format!("\nStep {}: {text}\n", at + 1));
    }
    ToolRun {
        tool: Tool::LookupLesson,
        asked,
        ran: true,
        passed: true,
        output,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot() -> Spot {
        Spot::Build {
            build: "riscv".into(),
            milestone: "m1_decode".into(),
        }
    }

    #[test]
    fn nothing_runs_from_the_web() {
        let states = states(&NotHere);
        assert_eq!(states.len(), Tool::ALL.len());
        for state in &states {
            assert_eq!(state.available, state.tool == Tool::LookupLesson);
            assert_eq!(state.why.is_empty(), state.available);
        }
        for tool in Tool::ALL.into_iter().filter(|t| t.runs_code()) {
            let run = NotHere.run(tool, &spot(), "m1_decode");
            assert!(!run.ran && !run.passed, "{tool:?}");
            assert!(run.output.contains("not available here"));
            assert!(run.output.contains(tool.name()));
        }
    }

    #[test]
    fn a_lesson_is_looked_up_from_the_fixed_text() {
        let run = lookup_lesson("bits.binary", "", true);
        assert!(run.ran && run.passed);
        assert!(
            run.output
                .starts_with("Lesson bits.binary \"Two symbols are enough\"")
        );
        assert!(run.output.contains("Step 1:"));
        assert!(run.output.contains("Answer: "));
        assert!(run.output.chars().count() < MAX_LOOKUP + 1_000);
        // Without the answers: a hint cannot let slip what it was not given.
        let blind = lookup_lesson("bits.binary", "", false);
        assert!(!blind.output.contains("Answer: "));
        assert!(blind.output.contains("(a question)"));
        let missing = lookup_lesson("bits.nothing", "", true);
        assert!(missing.ran && !missing.passed);
        assert!(missing.output.contains("no lesson"));
    }

    #[test]
    fn a_lookup_brings_what_was_asked_about() {
        let lesson = learn_content::lesson("bits.cache").expect("lesson");
        let last = lesson.steps.len();
        let word = "miss";
        let run = lookup_lesson("bits.cache", word, false);
        assert_eq!(run.asked, "bits.cache (miss)");
        let mentions = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Text { body } if body.to_lowercase().contains(word)))
            .count();
        assert!(mentions > 0);
        // The steps come out in the lesson's order, numbered as the page numbers them.
        let numbers: Vec<usize> = run
            .output
            .lines()
            .filter_map(|l| l.strip_prefix("Step ")?.split_once(':')?.0.parse().ok())
            .collect();
        assert!(!numbers.is_empty() && numbers.is_sorted());
        assert!(numbers.iter().all(|n| (1..=last).contains(n)));
    }
}
