//! The tools the model may ask for, behind one interface.
//!
//! `lookup_lesson` reads the fixed lessons and works everywhere. The
//! tools that run the owner's code (tests, a compile, Miri, sanitizers)
//! run only on the owner's laptop, through the desktop app: from the web
//! there is [`NotHere`], which runs nothing and says so. The laptop's
//! own implementation of [`Tools`] is the desktop app's (the `laptop`
//! part of `learn-commands`): it runs a milestone's fixed check, and
//! nothing the model names.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use learn_types::Step;
use learn_types::tutor::{Spot, Tool, ToolRun, ToolState};

use super::context::shortened;

/// Characters of a lesson handed to the model in one lookup, at most.
const MAX_LOOKUP: usize = 6_000;
/// Characters of one step in a lookup, at most.
const MAX_STEP: usize = 900;

/// The tools that run the owner's code, wherever the tutor is running.
///
/// The contract, for every implementation: what the model names
/// (`asked`) is the model's, not the owner's. Before anything touches
/// the file system, `asked` goes through [`inside`] with the root of the
/// owner's own build crate, and nothing it refuses is run or read: not
/// the reference solutions (`learn/builds/.reference`, in any case of
/// letters), not a glob, not a path out of the crate (`..`, an absolute
/// path, a symbolic link that leads out). The tutor checks [`allowed`]
/// before it calls [`Tools::run`]; that does not replace this.
pub trait Tools {
    /// Whether `tool` can be used here, and why not.
    fn state(&self, tool: Tool) -> ToolState;

    /// Run `tool` on the owner's work at `spot`. `asked` is what the
    /// model asked for (a test's name, a file). It must not claim a run
    /// that did not happen: `ran` is false unless the tool really ran.
    fn run(&self, tool: Tool, spot: &Spot, asked: &str) -> ToolRun;

    /// The folder that holds the owner's builds, where these tools run
    /// them (empty until the owner sets it); `None` where nothing runs.
    fn folder(&self) -> Option<String> {
        None
    }

    /// How long one run may take, at most; zero where nothing runs. The
    /// tutor starts no run that the rest of its deadline could not wait
    /// for, with one more turn of the model after it.
    fn limit(&self) -> Duration {
        Duration::ZERO
    }
}

/// Said instead of a run there was no time left for.
pub const NO_TIME: &str =
    "Not run: no time left in this question for a run and an answer about it. Ask again to run it.";

/// Said when the model names the reference solutions.
pub const NOT_THE_REFERENCE: &str = "The reference solutions are not the tutor's to use.";
/// Said when the model names something outside the owner's build.
pub const ONLY_THE_BUILD: &str =
    "Only the files of your own build can be named, by a plain path inside it.";

/// Whether what the model asked a tool for may be passed on, read as
/// words alone: no reference solution in any case of letters, no hidden
/// folder, no glob, no `..`, no absolute or home path.
pub fn allowed(asked: &str) -> Result<(), String> {
    let lower = asked.to_lowercase();
    if lower.contains(".ref") {
        return Err(NOT_THE_REFERENCE.to_owned());
    }
    if asked.contains(['*', '?', '[', ']', '{', '}', '~', '$', '`']) {
        return Err(ONLY_THE_BUILD.to_owned());
    }
    for word in asked.split_whitespace() {
        // A flag (`--test`) is not a path.
        if word.starts_with('-') {
            continue;
        }
        let path = Path::new(word);
        let outside = path.is_absolute()
            || word.starts_with(['/', '\\'])
            || word.contains(":\\")
            || word
                .split(['/', '\\'])
                .any(|part| part == ".." || (part.starts_with('.') && part != "."));
        if outside {
            return Err(ONLY_THE_BUILD.to_owned());
        }
    }
    Ok(())
}

/// The path `asked` names inside the build crate at `root`, after
/// [`allowed`], with every symbolic link followed: refused when it leads
/// out of the crate. A path that does not exist yet is judged by the
/// nearest folder above it that does.
pub fn inside(root: &Path, asked: &str) -> Result<PathBuf, String> {
    allowed(asked)?;
    let root = root.canonicalize().map_err(|_| ONLY_THE_BUILD.to_owned())?;
    let wanted = root.join(asked.trim());
    let mut existing = wanted.as_path();
    let mut rest = Vec::new();
    // A link that leads nowhere is there too: it is followed, and fails.
    while existing.symlink_metadata().is_err() {
        let Some(parent) = existing.parent() else {
            return Err(ONLY_THE_BUILD.to_owned());
        };
        if let Some(name) = existing.file_name() {
            rest.push(name.to_owned());
        }
        existing = parent;
    }
    let mut real = existing
        .canonicalize()
        .map_err(|_| ONLY_THE_BUILD.to_owned())?;
    for name in rest.into_iter().rev() {
        real.push(name);
    }
    let within = real.starts_with(&root)
        && real
            .strip_prefix(&root)
            .is_ok_and(|rel| rel.components().all(|c| matches!(c, Component::Normal(_))));
    if within {
        allowed(&real.strip_prefix(&root).unwrap_or(&real).to_string_lossy())?;
        Ok(real)
    } else {
        Err(ONLY_THE_BUILD.to_owned())
    }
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
    fn only_the_owners_build_may_be_named() {
        for refused in [
            ".REFERENCE/riscv-emu/src/lib.rs",
            "learn/builds/.Reference/riscv-emu",
            ".ref*",
            "../.reference",
            "../../etc/passwd",
            "/etc/passwd",
            "~/code",
            "src/*.rs",
            "src/.hidden",
            "C:\\Users",
        ] {
            assert!(allowed(refused).is_err(), "{refused}");
        }
        assert_eq!(allowed(".REFERENCE"), Err(NOT_THE_REFERENCE.to_owned()));
        for fine in [
            "m1_decode",
            "--test m7_cache",
            "src/lib.rs",
            "./src/lib.rs",
            "tests/m1_decode.rs",
        ] {
            assert_eq!(allowed(fine), Ok(()), "{fine}");
        }
        // On the laptop: the crate's own files, and no link out of it.
        let dir = std::env::temp_dir().join(format!("learn-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("riscv-emu");
        let elsewhere = dir.join("elsewhere");
        std::fs::create_dir_all(root.join("src")).expect("dir");
        std::fs::create_dir_all(&elsewhere).expect("dir");
        std::fs::write(root.join("src/lib.rs"), "").expect("file");
        std::fs::write(elsewhere.join("lib.rs"), "").expect("file");
        let real_root = root.canonicalize().expect("root");
        assert_eq!(
            inside(&root, "src/lib.rs"),
            Ok(real_root.join("src/lib.rs"))
        );
        assert_eq!(
            inside(&root, "src/new.rs"),
            Ok(real_root.join("src/new.rs"))
        );
        assert!(inside(&root, "../elsewhere/lib.rs").is_err());
        assert!(inside(&root, ".REFERENCE/lib.rs").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&elsewhere, root.join("out")).expect("link");
            std::os::unix::fs::symlink(dir.join("nowhere"), root.join("dangling")).expect("link");
            assert!(inside(&root, "out/lib.rs").is_err());
            assert!(inside(&root, "out/new.rs").is_err());
            assert!(inside(&root, "dangling").is_err());
        }
        let _ = std::fs::remove_dir_all(dir);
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
