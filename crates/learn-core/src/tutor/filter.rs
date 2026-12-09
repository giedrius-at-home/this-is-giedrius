//! What the tutor may not say, checked in code after the model answers.
//!
//! A hint is never the code. So where hints are all the tutor gives (Hint
//! mode anywhere, and every mode on a build) an answer with a block of
//! code, or with more than two lines that read as code, is withheld,
//! whatever the model was told. In a lesson an explanation may show a
//! little code, up to a cap. And an answer that calls the owner's code
//! wrong when no run showed it is given a line that says so.
//!
//! The count errs towards calling a line code: a withheld hint costs one
//! more request, a solution that slips through costs the build.

use learn_types::tutor::Mode;

/// Lines that read as code a hint may hold. A fenced block is never
/// allowed in one: this is room for a formula or a miscounted sentence.
pub const HINT_LINES: usize = 2;
/// Lines of code an explanation or a check in a lesson may hold.
pub const LESSON_LINES: usize = 12;
/// Characters after which one line of code counts as one more.
const LINE_CHARS: usize = 80;
/// Characters one `inline` piece may hold and still be a name.
pub const INLINE_CHARS: usize = 60;

/// Shown in place of an answer that held too much code.
pub const WITHHELD: &str = "The tutor's answer held more code than it may give here, so it was withheld. Ask again, or say where your own attempt stops: a hint works best from there.";

/// Added to an answer that judges code no run has shown wrong.
pub const RAN_NOTHING: &str = "> I have not run anything. This is a reading, not the result of a test or a compile: run it yourself before you trust it.";

/// How much code an answer holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Code {
    /// Lines inside fences (or `<pre>`), blank ones not counted.
    pub fenced: usize,
    /// Lines outside fences that read as code, and inline pieces that
    /// are more than a name.
    pub loose: usize,
}

impl Code {
    pub fn lines(self) -> usize {
        self.fenced + self.loose
    }
}

/// How a line of code begins. Compared as written: code is lower case
/// where a sentence starts with a capital ("let x" against "Let x be").
const STARTS: [&str; 36] = [
    "fn ", "pub ", "let ", "impl ", "impl<", "struct ", "enum ", "match ", "use ", "mod ", "#[",
    "#include", "#define", "def ", "class ", "import ", "from ", "return ", "assert ", "for (",
    "while (", "if (", "} else", "unsafe ", "loop {", "print(", "println!", "select ", "SELECT ",
    "FROM ", "WHERE ", "GROUP BY", "ORDER BY", "HAVING ", "JOIN ", "INSERT ",
];

/// How a block opens in Python: such a line ends with a colon.
const OPENERS: [&str; 10] = [
    "def ", "class ", "for ", "while ", "if ", "elif ", "else", "with ", "try", "except",
];

/// Operators as code writes them.
const OPERATORS: [&str; 22] = [
    " = ", " == ", " != ", " <= ", " >= ", " + ", " - ", " * ", " / ", " % ", " & ", " | ", " ^ ",
    " > ", " < ", "&&", "||", "<<", "+=", "-=", "=>", "->",
];

/// Whether `text` holds a shift to the right (and not the end of two
/// generics, as in `Vec<Vec<u8>>` or `collect::<Vec<_>>()`).
fn shifts_right(text: &str) -> bool {
    text.match_indices(">>").any(|(at, _)| {
        text[at + 2..]
            .trim_start()
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

fn has_operator(text: &str) -> bool {
    OPERATORS.iter().any(|op| text.contains(op)) || shifts_right(text)
}

/// Whether `text` calls something with arguments: `touch(tag)`, and not
/// `unwrap()`.
fn calls_with_arguments(text: &str) -> bool {
    text.match_indices('(').any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let inside = text[at + 1..].trim_start();
        before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '!')
            && !inside.starts_with(')')
            && !inside.is_empty()
    })
}

/// Whether an inline piece is only a name: a function, a type, a path, a
/// flag, a word or two. Anything that computes is code.
fn is_name(piece: &str) -> bool {
    let piece = piece.trim();
    if piece.is_empty() {
        return true;
    }
    // An attribute is a name, arguments and all.
    let attribute = piece.starts_with("#[") && piece.ends_with(']');
    piece.chars().count() <= INLINE_CHARS
        && !piece.contains([';', '{', '}'])
        && !has_operator(piece)
        && (attribute || !calls_with_arguments(piece))
}

/// A line without the marks of a list or a quote in front of it.
fn unmarked(line: &str) -> &str {
    let mut rest = line.trim_start();
    loop {
        let before = rest;
        for mark in ["> ", ">", "- ", "* ", "+ "] {
            if let Some(after) = rest.strip_prefix(mark) {
                // A lone ">" is a quote; "*" and "-" need their space.
                rest = after.trim_start();
                break;
            }
        }
        if let Some((number, after)) = rest.split_once(". ")
            && !number.is_empty()
            && number.len() <= 3
            && number.chars().all(|c| c.is_ascii_digit())
        {
            rest = after.trim_start();
        }
        if rest == before {
            return rest;
        }
    }
}

/// Whether a line outside a fence (its marks taken off) reads as code.
fn is_loose_code(line: &str) -> bool {
    let line = line.trim();
    if line.is_empty() {
        return false;
    }
    let ends_a_sentence = line.ends_with(['.', '?', '!', ':']);
    let first = line.split_whitespace().next().unwrap_or_default();
    line.ends_with([';', '{'])
        || matches!(line, "}" | "})" | "};" | "});" | "]" | "];" | ")" | ");")
        || line.ends_with("},")
        || STARTS.iter().any(|start| line.starts_with(start))
        || (line.ends_with(':') && OPENERS.iter().any(|open| line.starts_with(open)))
        // A chain carried on: `.filter(…)`.
        || (line.starts_with('.') && line.contains('('))
        // A call on a line by itself: `f.seek(-8, 2)`.
        || (line.ends_with(')') && calls_with_arguments(first))
        || (has_operator(line) && !ends_a_sentence)
}

/// The inline pieces of `line`: what stands between backticks.
fn inline_pieces(line: &str) -> Vec<&str> {
    line.split('`')
        .filter(|part| !part.is_empty())
        .skip(usize::from(!line.starts_with('`')))
        .step_by(2)
        .collect()
}

/// One line of code, counted: a long one is several.
fn weight(line: &str) -> usize {
    line.trim().chars().count().div_ceil(LINE_CHARS).max(1)
}

/// Count the code in `text`.
pub fn code(text: &str) -> Code {
    let mut count = Code::default();
    let mut fence: Option<&str> = None;
    let mut pre = false;
    for raw in text.lines() {
        // Every kind of space is a space: none hides an indent.
        let spaced: String = raw
            .chars()
            .map(|c| if c.is_whitespace() { ' ' } else { c })
            .collect();
        let line = unmarked(&spaced);
        let lower = line.to_lowercase();
        if let Some(mark) = fence {
            if line.starts_with(mark) {
                fence = None;
            } else if !line.is_empty() {
                count.fenced += weight(line);
            }
            continue;
        }
        if pre {
            let closes = lower.contains("</pre>") || lower.contains("</code>");
            let rest = lower.replace("</pre>", "").replace("</code>", "");
            if !rest.trim().is_empty() {
                count.fenced += weight(&rest);
            }
            pre = !closes;
            continue;
        }
        if let Some(mark) = ["```", "~~~"].into_iter().find(|m| line.starts_with(m)) {
            fence = Some(mark);
            // Code on the fence's own line, after the language's place.
            if line[3..].trim().contains(' ') {
                count.fenced += weight(line);
            }
            continue;
        }
        if let Some(tag) = ["<pre>", "<pre ", "<code>", "<code "]
            .into_iter()
            .find(|tag| lower.contains(tag))
        {
            let closes = lower.contains("</pre>") || lower.contains("</code>");
            // A `<code>` that closes on its line is an inline piece.
            if tag.starts_with("<pre") || !closes {
                pre = !closes;
                let rest = lower
                    .replace("</pre>", "")
                    .replace("</code>", "")
                    .replace("<pre>", "")
                    .replace("<code>", "");
                if !rest.trim().is_empty() {
                    count.fenced += weight(&rest);
                }
                continue;
            }
        }
        if !line.contains('`') && is_loose_code(line) {
            count.loose += weight(line);
            continue;
        }
        // A line that is one piece of code, or a sentence with pieces in
        // it: each piece that is more than a name is a line of code.
        count.loose += inline_pieces(line)
            .into_iter()
            .filter(|piece| !is_name(piece))
            .map(weight)
            .sum::<usize>();
    }
    count
}

/// Whether the tutor gives only hints here: Hint mode anywhere, and every
/// mode on a build.
pub fn hints_only(mode: Mode, on_build: bool) -> bool {
    on_build || mode == Mode::Hint
}

/// Whether `text` may be shown: where only hints are given, no block of
/// code and next to no line of it; in a lesson otherwise, a little.
pub fn passes(text: &str, hints_only: bool) -> bool {
    let code = code(text);
    if hints_only {
        code.fenced == 0 && code.loose <= HINT_LINES
    } else {
        code.lines() <= LESSON_LINES
    }
}

/// Said about code, these are a claim that it is at fault.
const FAULTS: [&str; 32] = [
    "unsound",
    "undefined behaviour",
    "undefined behavior",
    "is wrong",
    "that's wrong",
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
    "off-by-one",
];

/// Where the owner's own code is on the table, these are such a claim
/// too. (In a lesson about overflow, "overflow" alone is not.)
const FAULT_WORDS: [&str; 18] = [
    "wrong",
    "incorrect",
    "bug",
    "panic",
    "crash",
    "overflow",
    "deadlock",
    "dangling",
    "race condition",
    "off by one",
    "doesn't work",
    "does not work",
    "won't work",
    "doesn't handle",
    "does not handle",
    "compile error",
    "fails to compile",
    "leak",
];

/// Added where the tutor speaks of a fault and what it ran passed.
pub const NO_FAULT_SHOWN: &str = "> What I ran passed: no run shows this fault. It is a reading, so check it yourself before you trust it.";

/// Whether `text` says that code is wrong, unsound or will not run.
/// `about_code`: the owner's own code is what is being talked about.
pub fn claims_fault(text: &str, about_code: bool) -> bool {
    let lower = text.to_lowercase();
    FAULTS.iter().any(|fault| lower.contains(fault))
        || (about_code && FAULT_WORDS.iter().any(|fault| lower.contains(fault)))
}

/// Whether what the owner wrote holds code of their own.
pub fn holds_code(text: &str) -> bool {
    code(text).lines() > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hint(text: &str) -> bool {
        passes(text, true)
    }

    #[test]
    fn prose_with_names_passes() {
        let text = "What does `decode` get as its argument, and which bits of it hold the opcode?\n\n- Look at the lowest seven bits.\n- Compare with the table in the lesson.";
        assert_eq!(code(text), Code::default());
        assert!(hint(text));
        // A sentence that starts like a statement is still a sentence.
        assert_eq!(code("Let the mask be seven ones.").lines(), 0);
        assert_eq!(
            code("Use the lesson's table: which row has opcode 0x33?").lines(),
            0
        );
        assert_eq!(code("If the tag matches, what happens:").lines(), 0);
        assert_eq!(code("1. Shift first.\n2. Then mask.").lines(), 0);
        assert!(hint(
            "The idea is called `sign extension`; the function is `i32::from`."
        ));
        // The names the last rung gives.
        let names = "The names you need are `impl From<u32> for Instr`, `#[derive(Debug)]`, `collect::<Vec<_>>()`, `Vec<Vec<u8>>` and `.unwrap()`. Run `cargo test --test m1_decode` in `src/lib.rs`.";
        assert_eq!(code(names), Code::default());
        // A paragraph carried on under a list item is not code.
        let carried = "1. Open step 4 again.\n\n    It shows the mask.\n    It shows the shift.\n    It shows the table.\n    Compare it with yours.";
        assert_eq!(code(carried), Code::default());
        // Nor is a word that only begins like a tag.
        let tag = "Swap <prev> for the old tag.\nWhich line is evicted?\nWhat does the tag hold?\nHow many ways are there?";
        assert_eq!(code(tag), Code::default());
        // A formula or two is room a hint has.
        assert!(hint(
            "Think of it this way: 2^3 = 8 (eight patterns)\nLet each extra bit double that!\nUse the table in step 3 (the one with rows)\nReturn here when you have counted them (no rush)"
        ));
    }

    #[test]
    fn a_block_of_code_is_refused() {
        let solution = "Here it is:\n\n```rust\nfn decode(word: u32) -> Instr {\n    let opcode = word & 0x7f;\n    let rd = (word >> 7) & 0x1f;\n    match opcode {\n        0x33 => Instr::Add,\n        _ => todo!(),\n    }\n}\n```\n";
        assert_eq!(code(solution).fenced, 8);
        assert!(!hint(solution));
        // In a hint no block passes, however short: no rung is the code.
        assert!(!hint("```\nlet opcode = word & 0x7f;\n```"));
        // A fence that never closes holds everything after it.
        assert!(!hint("```\na();\nb();"));
        // Tildes, HTML and a fence inside a quote are fences too.
        assert!(!hint("~~~\na();\n~~~"));
        assert_eq!(code("<pre>\na();\nb();\nc();\n</pre>").fenced, 3);
        assert_eq!(code("<PRE>a();</PRE>").fenced, 1);
        let quoted = "> ```rust\n> fn access(&mut self, addr: u32) -> bool {\n>     let set = (addr >> 6) & 63;\n>     self.sets[set].touch(addr >> 12)\n> }\n> ```";
        assert_eq!(code(quoted).fenced, 4);
        // A whole function on one line is not one line.
        let one_line = "```rust\nfn access(&mut self, addr: u32) -> bool { let (set, tag) = ((addr >> 6) & 63, addr >> 12); self.sets[set as usize].touch(tag) }\n```";
        assert!(code(one_line).fenced >= 2);
        // In a lesson an explanation may show a little code, and not a lot.
        assert!(passes(solution, false));
        let long = format!("```\n{}```", "let a = b + c;\n".repeat(LESSON_LINES + 1));
        assert!(!passes(&long, false));
    }

    #[test]
    fn code_without_a_fence_is_counted() {
        let bare = "fn decode(word: u32) -> Instr {\n    let opcode = word & 0x7f;\n    let rd = (word >> 7) & 0x1f;\n    Instr::new(opcode, rd)\n}";
        assert_eq!(code(bare).loose, 5);
        assert!(!hint(bare));
        // Dressed as a numbered list, as bullets, or with odd spaces.
        let numbered = "1. let set = (addr >> 6) & 63;\n2. let tag = addr >> 12;\n3. let hit = self.sets[set].touch(tag);\n4. if !hit { self.misses += 1; }\n5. return hit;";
        assert_eq!(code(numbered).loose, 5);
        let bullets = "- fn access(&mut self, addr: u32) -> bool {\n-     let set = (addr >> 6) & 63;\n-     let tag = addr >> 12;\n-     self.sets[set].touch(tag)\n- }";
        assert_eq!(code(bullets).loose, 5);
        assert_eq!(code("\u{2003}\u{2003}let\u{a0}x\u{a0}=\u{a0}1;").loose, 1);
        // Python, SQL and a chain have no semicolons to give them away.
        let python = "def footer_len(f):\n  f.seek(-8, 2)\n  n = int.from_bytes(f.read(4), \"little\")\n  assert f.read(4) == b\"PAR1\"\n  return n";
        assert_eq!(code(python).loose, 5);
        let sql = "SELECT user_id, SUM(amount) AS total\nFROM payments\nWHERE status = 'paid'\nGROUP BY user_id\nHAVING SUM(amount) > 100\nORDER BY total DESC";
        assert_eq!(code(sql).loose, 6);
        let chain = "(df.groupBy(\"user\")\n.agg(F.sum(\"amount\").alias(\"total\"))\n.filter(F.col(\"total\") > 100)\n.orderBy(F.desc(\"total\")))";
        assert!(code(chain).loose >= 3);
    }

    #[test]
    fn code_in_backticks_is_counted() {
        // Statements as inline pieces.
        let inline = "Write `let opcode = word & 0x7f;` then `let rd = (word >> 7) & 0x1f;` then `let rs1 = (word >> 15) & 0x1f;` and you are done.";
        assert_eq!(code(inline).loose, 3);
        assert!(!hint(inline));
        // Expressions: the body of the function, told as a sentence.
        let told = "Take the set from `(addr >> 6) & 63` and the tag from `addr >> 12`, then return `self.sets[set].touch(tag)`. The opcode is `word & 0x7f` and rd is `(word >> 7) & 0x1f`.";
        assert_eq!(code(told).loose, 5);
        assert!(!hint(told));
        // Doubled backticks are backticks.
        let doubled = "Write ``let set = (addr >> 6) & 63;`` first, then ``let tag = addr >> 12;``, then ``self.sets[set].touch(tag)``.";
        assert_eq!(code(doubled).loose, 3);
        // One long piece is code, not a name.
        let long = format!("`{}`", "a.b().c()".repeat(10));
        assert_eq!(code(&long).loose, 2);
        // A piece that opens the line.
        assert_eq!(code("`x << 40` is the shift.").loose, 1);
        assert_eq!(code("`decode` is the name.").loose, 0);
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
        assert!(claims_fault(
            "This is unsound: the pointer may dangle.",
            false
        ));
        assert!(claims_fault("Your loop has a bug in its bound.", false));
        assert!(claims_fault("That won't compile.", false));
        assert!(!claims_fault(
            "What do you expect `x` to hold after the loop?",
            true
        ));
        // With the owner's code on the table, more words are a claim.
        let said = "That's not it: it overflows and panics in debug.";
        assert!(claims_fault(said, true));
        assert!(claims_fault(
            "Your loop doesn't handle the last element.",
            true
        ));
        // In a lesson about overflow, the word alone is not.
        assert!(!claims_fault(
            "An addition can overflow when the sum needs a ninth bit.",
            false
        ));
        assert!(holds_code("```\nlet x = 1;\n```"));
        assert!(holds_code("Is `x << 40` fine for a u32?"));
        assert!(!holds_code("I think the cache is too small."));
    }
}
