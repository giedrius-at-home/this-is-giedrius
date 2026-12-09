//! What the tutor may not say, checked in code after the model answers.
//!
//! A hint is never the code. So where hints are all the tutor gives (Hint
//! mode anywhere, and every mode on a build) an answer that holds more
//! than a few lines of code is withheld, whatever the model was told.
//! And an answer that calls the owner's code wrong when nothing ran it is
//! given a line that says so.

use learn_types::tutor::Mode;

/// Lines of code a hint may hold, in fences and outside them together.
pub const HINT_LINES: usize = 3;
/// Characters one `inline` piece of code may hold before it counts as a
/// line of code.
pub const INLINE_CHARS: usize = 60;

/// Shown in place of an answer that held too much code.
pub const WITHHELD: &str = "The tutor's answer held more code than a hint may, so it was withheld. Ask again, or say where your own attempt stops: a hint works best from there.";

/// Added to an answer that judges code no tool has run.
pub const RAN_NOTHING: &str = "> I have not run anything. This is a reading of what you wrote, not the result of a test or a compile: run it yourself before you trust it.";

/// How much code an answer holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Code {
    /// Lines inside fences (or `<pre>`), blank ones not counted.
    pub fenced: usize,
    /// Lines outside fences that read as code, and inline pieces that are
    /// statements or too long to be a name.
    pub loose: usize,
}

impl Code {
    pub fn lines(self) -> usize {
        self.fenced + self.loose
    }
}

const STARTS: [&str; 24] = [
    "fn ", "pub ", "let ", "impl ", "impl<", "struct ", "enum ", "match ", "use ", "mod ", "#[",
    "#include", "#define", "def ", "class ", "import ", "return ", "for (", "while (", "if (",
    "} else", "select ", "unsafe ", "loop {",
];

/// Whether `text` (trimmed, one line or one inline piece) is a statement
/// and not a name.
fn is_statement(text: &str) -> bool {
    let lower = text.to_lowercase();
    text.ends_with(';')
        || text.ends_with('{')
        || text.ends_with("},")
        || matches!(text, "}" | "})" | "};" | "});" | "]" | "];")
        || text.contains("=>")
        || text.contains(" = ")
        || text.contains("+=")
        || text.contains(" -> ")
        || text.contains("::<")
        || text.contains(".unwrap()")
        || STARTS.iter().any(|start| lower.starts_with(start))
}

/// Whether a line outside a fence reads as code.
fn is_loose_code(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    let prose_mark = trimmed.starts_with("- ")
        || trimmed.starts_with("* ")
        || trimmed.starts_with("> ")
        || trimmed
            .split_once(". ")
            .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    let indented = line.starts_with("    ") || line.starts_with('\t');
    if prose_mark {
        return false;
    }
    // A sentence may begin with "let" or "use"; a statement ends like one.
    let worded = trimmed.ends_with('.') || trimmed.ends_with('?') || trimmed.ends_with(':');
    indented || (is_statement(trimmed) && !worded) || trimmed.ends_with(';')
}

/// The inline pieces of `line`: what stands between single backticks.
fn inline_pieces(line: &str) -> impl Iterator<Item = &str> {
    line.split('`').skip(1).step_by(2)
}

/// Count the code in `text`.
pub fn code(text: &str) -> Code {
    let mut count = Code::default();
    let mut fence: Option<&str> = None;
    let mut pre = false;
    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        if let Some(mark) = fence {
            if trimmed.starts_with(mark) {
                fence = None;
            } else if !trimmed.is_empty() {
                count.fenced += 1;
            }
            continue;
        }
        if pre {
            if lower.contains("</pre>") || lower.contains("</code>") {
                pre = false;
            }
            let rest = lower.replace("</pre>", "").replace("</code>", "");
            if !rest.trim().is_empty() {
                count.fenced += 1;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            fence = Some("```");
            // Code on the fence's own line, after the language's place.
            if trimmed[3..].contains(' ') {
                count.fenced += 1;
            }
            continue;
        }
        if trimmed.starts_with("~~~") {
            fence = Some("~~~");
            continue;
        }
        if lower.contains("<pre") || lower.contains("<code") {
            let closes = lower.contains("</pre>") || lower.contains("</code>");
            pre = !closes;
            count.fenced += 1;
            continue;
        }
        if is_loose_code(line) {
            count.loose += 1;
            continue;
        }
        count.loose += inline_pieces(line)
            .filter(|piece| {
                let piece = piece.trim();
                piece.chars().count() > INLINE_CHARS || is_statement(piece) || piece.contains('\n')
            })
            .count();
    }
    count
}

/// Whether the tutor gives only hints here: Hint mode anywhere, and every
/// mode on a build.
pub fn hints_only(mode: Mode, on_build: bool) -> bool {
    on_build || mode == Mode::Hint
}

/// Whether `text` may be shown where only hints are given.
pub fn passes(text: &str) -> bool {
    code(text).lines() <= HINT_LINES
}

const FAULTS: [&str; 30] = [
    "unsound",
    "undefined behaviour",
    "undefined behavior",
    "is wrong",
    "is incorrect",
    "is not correct",
    "isn't correct",
    "has a bug",
    "have a bug",
    "is a bug",
    "is buggy",
    "is broken",
    "will panic",
    "would panic",
    "will crash",
    "would crash",
    "will fail",
    "would fail",
    "won't compile",
    "will not compile",
    "does not compile",
    "doesn't compile",
    "would not compile",
    "wouldn't compile",
    "data race",
    "use after free",
    "use-after-free",
    "segfault",
    "memory leak",
    "out of bounds",
];

/// Whether `text` says that code is wrong, unsound or will not run.
pub fn claims_fault(text: &str) -> bool {
    let lower = text.to_lowercase();
    FAULTS.iter().any(|fault| lower.contains(fault))
}

/// Whether what the owner wrote holds code of their own.
pub fn holds_code(text: &str) -> bool {
    code(text).lines() > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prose_with_names_passes() {
        let hint = "What does `decode` get as its argument, and which bits of it hold the opcode?\n\n- Look at the lowest seven bits.\n- Compare with the table in the lesson.";
        assert_eq!(code(hint), Code::default());
        assert!(passes(hint));
        // A sentence that starts like a statement is still a sentence.
        assert_eq!(code("Let the mask be seven ones.").lines(), 0);
        assert_eq!(
            code("Use the lesson's table: which row has opcode 0x33?").lines(),
            0
        );
        assert_eq!(code("1. Shift first.\n2. Then mask.").lines(), 0);
        assert!(passes(
            "The idea is called `sign extension`; the function is `i32::from`."
        ));
    }

    #[test]
    fn a_block_of_code_is_refused() {
        let solution = "Here it is:\n\n```rust\nfn decode(word: u32) -> Instr {\n    let opcode = word & 0x7f;\n    let rd = (word >> 7) & 0x1f;\n    match opcode {\n        0x33 => Instr::Add,\n        _ => todo!(),\n    }\n}\n```\n";
        assert_eq!(code(solution).fenced, 8);
        assert!(!passes(solution));
        // A fence that never closes holds everything after it.
        assert!(!passes("```\na();\nb();\nc();\nd();"));
        // Tildes and HTML are fences too.
        assert!(!passes("~~~\na();\nb();\nc();\nd();\n~~~"));
        assert!(!passes("<pre>\na();\nb();\nc();\nd();\n</pre>"));
        // Three lines are a pointer, not a solution.
        assert!(passes("```\nlet opcode = word & 0x7f;\n```"));
    }

    #[test]
    fn code_without_a_fence_is_counted() {
        let bare = "fn decode(word: u32) -> Instr {\n    let opcode = word & 0x7f;\n    let rd = (word >> 7) & 0x1f;\n    Instr::new(opcode, rd)\n}";
        assert!(code(bare).loose >= 4);
        assert!(!passes(bare));
        // Dressed as a list of inline pieces.
        let inline = "Write `let opcode = word & 0x7f;` then `let rd = (word >> 7) & 0x1f;` then `let rs1 = (word >> 15) & 0x1f;` then `Instr::new(opcode, rd, rs1)`; done.";
        assert_eq!(code(inline).loose, 3);
        let more = format!("{inline}\nAnd `let funct3 = (word >> 12) & 7;` too.");
        assert!(!passes(&more));
        // One long inline piece is a line of code, not a name.
        let long = format!("`{}`", "a.b().c()".repeat(10));
        assert_eq!(code(&long).loose, 1);
    }

    #[test]
    fn hints_only_on_builds_and_in_hint_mode() {
        assert!(hints_only(Mode::Hint, false));
        assert!(hints_only(Mode::Check, true));
        assert!(hints_only(Mode::Explain, true));
        assert!(!hints_only(Mode::Explain, false));
        assert!(!hints_only(Mode::Check, false));
    }

    #[test]
    fn a_fault_is_heard() {
        assert!(claims_fault("This is unsound: the pointer may dangle."));
        assert!(claims_fault("Your loop has a bug in its bound."));
        assert!(claims_fault("That won't compile."));
        assert!(!claims_fault(
            "What do you expect `x` to hold after the loop?"
        ));
        assert!(holds_code("```\nlet x = 1;\n```"));
        assert!(!holds_code("I think the cache is too small."));
    }
}
