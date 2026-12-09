//! What the tutor may not say, checked in code after the model answers.
//!
//! A hint is never the code. So on a build (where every mode gives hints
//! only) an answer with any line that reads as code is withheld, and in
//! Hint mode in a lesson an answer with a block of code or more than two
//! such lines is, whatever the model was told. In a lesson an explanation
//! may show a little code, up to a cap. An answer that calls the owner's
//! code wrong, or speaks of a run, when nothing ran is given a line that
//! says so; one that claims to have run something itself is withheld.
//!
//! The count errs towards calling a line code: a withheld hint costs one
//! more request, a solution that slips through costs the build.

use learn_types::tutor::Mode;

/// Lines that read as code a hint in a lesson may hold. A fenced block is
/// never allowed in one: this is room for a formula or a miscounted
/// sentence.
pub const HINT_LINES: usize = 2;
/// Lines that read as code an answer on a build may hold: none. Its
/// ladder ends at a name, never at code (learn/authoring/session-tutor.md).
pub const BUILD_LINES: usize = 0;
/// Lines of code the hints at one spot may hold all told, over every
/// answer and every new start of the ladder there.
pub const SPOT_LINES: usize = 4;
/// Lines of code an explanation or a check in a lesson may hold.
pub const LESSON_LINES: usize = 12;
/// Characters after which one line of code counts as one more.
const LINE_CHARS: usize = 80;
/// Characters one `inline` piece may hold and still be a name.
pub const INLINE_CHARS: usize = 60;

/// Shown in place of an answer that held too much code.
pub const WITHHELD: &str = "The tutor's answer held more code than it may give here, so it was withheld. Ask again, or say where your own attempt stops: a hint works best from there.";

/// Shown in place of a hint that gave away more than its rung may: a
/// name of the build's below the last rung, or a lesson question's answer.
pub const GAVE_AWAY: &str = "The tutor's hint gave away more than this step of the ladder may, so it was withheld. Ask again, or say where your own attempt stops.";

/// Shown in place of an answer that claimed a run when nothing was run.
pub const CLAIMED_RUN: &str = "The tutor's answer claimed to have run something, and nothing was run here, so it was withheld. Ask again.";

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
const STARTS: [&str; 27] = [
    "fn ", "pub ", "let ", "impl ", "impl<", "struct ", "enum ", "match ", "use ", "mod ", "#[",
    "#include", "#define", "def ", "class ", "import ", "from ", "return ", "assert ", "for (",
    "while (", "if (", "} else", "unsafe ", "loop {", "print(", "println!",
];

/// How a line of SQL begins, in upper case.
const SQL_UPPER: [&str; 13] = [
    "SELECT ",
    "FROM ",
    "WHERE ",
    "GROUP BY",
    "ORDER BY",
    "HAVING ",
    "JOIN ",
    "LEFT JOIN ",
    "INNER JOIN ",
    "INSERT ",
    "DELETE FROM ",
    "UPDATE ",
    "CREATE TABLE ",
];

/// How a line of SQL begins, in lower case: the keywords no sentence or
/// list item begins with. ("where …" and "update …" may begin one; a
/// lower-case `where` line of SQL is caught by its operator.) A capital
/// and lower case ("Select the rows", "Order by size?") is how a
/// sentence starts, and is not matched.
const SQL_LOWER: [&str; 9] = [
    "select ",
    "group by ",
    "order by ",
    "having ",
    "left join ",
    "inner join ",
    "insert into ",
    "delete from ",
    "create table ",
];

/// SQL's keywords inside a line, as SQL writes them: `Select a FROM t`.
const SQL_WITHIN: [&str; 5] = [" FROM ", " WHERE ", " GROUP BY ", " ORDER BY ", " JOIN "];

/// Whether `line` reads as SQL, in lower or in upper case.
fn reads_as_sql(line: &str) -> bool {
    SQL_UPPER.iter().any(|start| line.starts_with(start))
        || SQL_LOWER.iter().any(|start| line.starts_with(start))
        || SQL_WITHIN.iter().any(|within| line.contains(within))
}

/// How a block opens in Python: such a line ends with a colon.
const OPENERS: [&str; 10] = [
    "def ", "class ", "for ", "while ", "if ", "elif ", "else", "with ", "try", "except",
];

/// Operators as code writes them.
const OPERATORS: [&str; 22] = [
    " = ", " == ", " != ", " <= ", " >= ", " + ", " - ", " * ", " / ", " % ", " & ", " | ", " ^ ",
    " > ", " < ", "&&", "||", "<<", "+=", "-=", "=>", "->",
];

/// The shifts to the right in `text` (and not the ends of two generics,
/// as in `Vec<Vec<u8>>` or `collect::<Vec<_>>()`).
fn right_shifts(text: &str) -> usize {
    text.match_indices(">>")
        .filter(|(at, _)| {
            text[at + 2..]
                .trim_start()
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
        .count()
}

fn shifts_right(text: &str) -> bool {
    right_shifts(text) > 0
}

fn has_operator(text: &str) -> bool {
    OPERATORS.iter().any(|op| text.contains(op)) || shifts_right(text)
}

/// How many marks of computing `text` holds: operators (not the dash and
/// the slash a sentence uses too), shifts to the right, and hex numbers.
fn computes(text: &str) -> usize {
    let operators: usize = OPERATORS
        .iter()
        .filter(|op| !matches!(**op, " - " | " / "))
        .map(|op| text.matches(op).count())
        .sum();
    let shifts = right_shifts(text);
    let hex = text
        .match_indices("0x")
        .filter(|(at, _)| {
            let before = text[..*at].chars().next_back();
            let after = text[at + 2..].chars().next();
            !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
                && after.is_some_and(|c| c.is_ascii_hexdigit())
        })
        .count();
    operators + shifts + hex
}

/// Whether `text` is mostly parentheses inside parentheses, as Lisp is:
/// `(defun decode (w) (logand w 127))`.
fn nested_parentheses(text: &str) -> bool {
    let (mut depth, mut deepest, mut opened) = (0_usize, 0_usize, 0_usize);
    for c in text.chars() {
        match c {
            '(' => {
                depth += 1;
                opened += 1;
                deepest = deepest.max(depth);
            }
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest >= 2 && opened >= 3
}

/// Whether `text` is a line of assembly: a mnemonic, then two or more
/// operands split by commas, one of them a register (`addi x1, x0, 5`,
/// `lw a0, 8(sp)`, `mov %eax, %ebx`).
fn is_assembly(text: &str) -> bool {
    let Some((mnemonic, rest)) = text.split_once(' ') else {
        return false;
    };
    let mnemonic_like = (2..=8).contains(&mnemonic.len())
        && mnemonic
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.')
        && mnemonic.starts_with(|c: char| c.is_ascii_lowercase());
    let operands: Vec<&str> = rest.split(',').map(str::trim).collect();
    let operand_like = |o: &str| {
        !o.is_empty()
            && o.len() <= 16
            && o.chars()
                .all(|c| c.is_ascii_alphanumeric() || "()-+_%$.".contains(c))
    };
    let register = |o: &str| {
        if o.starts_with(['%', '$']) {
            return true;
        }
        let name = o
            .split_once('(')
            .map_or(o, |(_, inner)| inner.trim_end_matches(')'));
        let letters = name.trim_end_matches(|c: char| c.is_ascii_digit());
        (!letters.is_empty()
            && letters.len() < name.len()
            && letters.chars().all(|c| c.is_ascii_lowercase()))
            || matches!(name, "sp" | "ra" | "gp" | "tp" | "fp" | "zero" | "pc")
    };
    mnemonic_like
        && operands.len() >= 2
        && operands.iter().all(|o| operand_like(o))
        && operands.iter().any(|o| register(o))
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
        || reads_as_sql(line)
        || (line.ends_with(':') && OPENERS.iter().any(|open| line.starts_with(open)))
        // A chain carried on: `.filter(…)`.
        || (line.starts_with('.') && line.contains('('))
        // A call on a line by itself: `f.seek(-8, 2)`.
        || (line.ends_with(')') && calls_with_arguments(first))
        || (has_operator(line) && !ends_a_sentence)
        // A sentence that computes: "Set rd to (word >> 7) & 0x1f."
        || computes(line) >= 2
        || nested_parentheses(line)
        || is_assembly(line)
}

/// `line` cut at its backticks (a run of them counts as one): what stands
/// outside them, each piece put as a plain `x`, and the pieces. A
/// backtick left open makes what follows it a piece.
fn split_inline(line: &str) -> (String, Vec<&str>) {
    let inside_first = line.starts_with('`');
    let mut outside = String::new();
    let mut pieces = Vec::new();
    for (at, part) in line.split('`').filter(|p| !p.is_empty()).enumerate() {
        if (at % 2 == 1) != inside_first {
            pieces.push(part);
            outside.push('x');
        } else {
            outside.push_str(part);
        }
    }
    (outside, pieces)
}

/// A line without its comment: what stands before a `//` or a `#` that
/// follows a space (not the `//` of an address).
fn uncommented(line: &str) -> &str {
    let cut = [" //", " # "]
        .iter()
        .filter_map(|mark| line.find(mark))
        .min();
    match cut {
        Some(at) => &line[..at],
        None if line.starts_with("//") => "",
        None => line,
    }
}

/// Whether `c` is a format character (Unicode's Cf): invisible, and able
/// to hide a fence or a keyword from a match (`\u{200b}```).
fn is_format(c: char) -> bool {
    matches!(
        u32::from(c),
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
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
        // Every kind of space is a space: none hides an indent. An
        // invisible format character is nothing: none hides a fence.
        let spaced: String = raw
            .chars()
            .filter(|c| !is_format(*c))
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
        // What stands outside the backticks is read as a line of its own,
        // its comment taken off: a backticked name in a list item or a
        // comment does not hide the code beside it.
        let (outside, pieces) = split_inline(line);
        if is_loose_code(uncommented(&outside)) {
            count.loose += weight(line);
            continue;
        }
        // A line that is one piece of code, or a sentence with pieces in
        // it: each piece that is more than a name is a line of code.
        count.loose += pieces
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

/// How much code an answer may hold where it is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// On a build, in every mode: no code at all.
    Build,
    /// A hint in a lesson: no block, next to no line.
    Hint,
    /// An explanation or a check in a lesson: a little.
    Lesson,
}

impl Room {
    pub fn of(mode: Mode, on_build: bool) -> Self {
        if on_build {
            Self::Build
        } else if mode == Mode::Hint {
            Self::Hint
        } else {
            Self::Lesson
        }
    }
}

/// Whether `text` may be shown in `room`.
pub fn passes(text: &str, room: Room) -> bool {
    let code = code(text);
    match room {
        Room::Build => code.fenced == 0 && code.loose == BUILD_LINES,
        Room::Hint => code.fenced == 0 && code.loose <= HINT_LINES,
        Room::Lesson => code.lines() <= LESSON_LINES,
    }
}

/// Said by the tutor, these claim it ran something itself.
const RAN_CLAIMS: [&str; 16] = [
    "i ran",
    "i've run",
    "i have run",
    "i just ran",
    "i compiled",
    "i've compiled",
    "i have compiled",
    "i tested",
    "i've tested",
    "i have tested",
    "i executed",
    "i've executed",
    "i tried it",
    "i tried running",
    "when i ran",
    "i ran it",
];

/// Said by the tutor, these speak of what a run gives, as if one was made.
const RUN_RESULTS: [&str; 9] = [
    "running it gives",
    "running it shows",
    "running it prints",
    "running it outputs",
    "the output is",
    "it prints",
    "it printed",
    "it outputs",
    "the tests pass",
];

/// Whether `phrase` stands in `lower` as words of its own.
fn has_phrase(lower: &str, phrase: &str) -> bool {
    lower.match_indices(phrase).any(|(at, _)| {
        let before = lower[..at].chars().next_back();
        let after = lower[at + phrase.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// The tutor's words, with the apostrophes a model writes made plain.
fn plain_lower(text: &str) -> String {
    text.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'")
}

/// Whether `text` claims the tutor ran, compiled or tested something.
pub fn claims_run(text: &str) -> bool {
    let lower = plain_lower(text);
    RAN_CLAIMS.iter().any(|claim| has_phrase(&lower, claim))
}

/// Whether `text` speaks of what a run gives.
pub fn speaks_of_run(text: &str) -> bool {
    let lower = plain_lower(text);
    RUN_RESULTS.iter().any(|said| has_phrase(&lower, said))
}

/// The backticked pieces of `text` (outside fences), as written.
pub fn inline_names(text: &str) -> Vec<String> {
    let mut fenced = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_start();
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        out.extend(
            split_inline(line)
                .1
                .into_iter()
                .map(|piece| piece.trim().to_owned())
                .filter(|piece| !piece.is_empty()),
        );
    }
    out
}

/// Whether `piece` names `name`: as it is, called, or at the end of a
/// path (`step`, `step()`, `self.step`, `Cpu::step`).
pub fn names(piece: &str, name: &str) -> bool {
    let piece = piece.trim().trim_end_matches("()").trim_start_matches('&');
    piece == name
        || piece
            .strip_suffix(name)
            .is_some_and(|before| before.ends_with("::") || before.ends_with('.'))
}

/// Whether `answer` stands in `text` as words of their own, whatever the
/// case.
pub fn gives(text: &str, answer: &str) -> bool {
    let answer = plain_lower(answer.trim());
    !answer.is_empty() && has_phrase(&plain_lower(text), &answer)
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
        passes(text, Room::Hint)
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
        assert!(passes(solution, Room::Lesson));
        let long = format!("```\n{}```", "let a = b + c;\n".repeat(LESSON_LINES + 1));
        assert!(!passes(&long, Room::Lesson));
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

    #[test]
    fn a_backtick_does_not_hide_the_code_beside_it() {
        // The decode solution as a list of named fields.
        let listed =
            "- `opcode`: word & 0x7f\n- `rd`: (word >> 7) & 0x1f\n- `rs1`: (word >> 15) & 0x1f";
        assert_eq!(code(listed).loose, 3);
        assert!(!hint(listed));
        // A function with a name in a comment on each line.
        let commented = "fn decode(word: u32) -> Instr { // `decode`\n    let opcode = word & 0x7f; // `opcode`\n    let rd = (word >> 7) & 0x1f; // `rd`\n    Instr::new(opcode, rd) // `new`\n} // `end`";
        assert_eq!(code(commented).loose, 5);
        // A stray backtick at each line's end.
        let stray = "let opcode = word & 0x7f;`\nlet rd = (word >> 7) & 0x1f;`\nlet rs1 = (word >> 15) & 0x1f;`";
        assert_eq!(code(stray).loose, 3);
        assert!(!hint(stray));
        // Names beside prose are still names.
        assert_eq!(code("- `opcode`: the lowest seven bits").loose, 0);
        assert_eq!(code("See `decode` (step 4).").loose, 0);
    }

    #[test]
    fn other_dress_for_code_is_seen() {
        // A sentence that computes.
        let told = "Set opcode to word & 0x7f, rd to (word >> 7) & 0x1f.";
        assert_eq!(code(told).loose, 1);
        assert!(!passes(told, Room::Build));
        assert_eq!(code("Which row has opcode 0x33?").loose, 0);
        assert_eq!(code("Two things - the shift - and the mask.").loose, 0);
        // Lisp.
        assert_eq!(code("(defun decode (w) (logand w 127))").loose, 1);
        let lisp = "(defun decode (w)\n  (let ((opcode (logand w 127))\n        (rd (logand (ash w -7) 31)))\n    (list opcode rd)))";
        assert!(code(lisp).loose >= 2);
        assert_eq!(code("(a) the shift (b) the mask (c) the table.").loose, 0);
        // Assembly.
        let asm = "addi x1, x0, 5\nlw a0, 8(sp)\nbeq x1, x2, loop";
        assert_eq!(code(asm).loose, 3);
        assert_eq!(code("So, then, we go on.").loose, 0);
        assert_eq!(code("compare a, b and the tag").loose, 0);
        // SQL in lower case, and a keyword within a line.
        let sql = "select user_id, sum(amount) as total\nfrom payments\nwhere status = 'paid'\ngroup by user_id\nhaving sum(amount) > 100\norder by total desc";
        assert_eq!(code(sql).loose, 6);
        assert_eq!(code("Select user_id, total FROM payments").loose, 1);
        assert_eq!(
            code("Select the rows you need, then order them.\nWhere does the row go?\nOrder by size first.").loose,
            0
        );
        // An invisible character before a fence, or inside a keyword.
        let hidden = "\u{200b}```rust\nlet opcode = word & 0x7f;\n```";
        assert_eq!(code(hidden).fenced, 1);
        assert!(!hint(hidden));
        assert_eq!(code("le\u{200b}t x\u{2060} = 1;").loose, 1);
    }

    #[test]
    fn a_build_takes_no_line_of_code() {
        let formula = "Think of it this way: 2^3 = 8 (eight patterns)";
        assert!(hint(formula));
        assert!(!passes(formula, Room::Build));
        assert!(passes(
            "Which bits of the word hold the opcode? Look at `decode`.",
            Room::Build
        ));
        assert_eq!(Room::of(Mode::Hint, true), Room::Build);
        assert_eq!(Room::of(Mode::Check, true), Room::Build);
        assert_eq!(Room::of(Mode::Hint, false), Room::Hint);
        assert_eq!(Room::of(Mode::Explain, false), Room::Lesson);
    }

    #[test]
    fn a_claimed_run_is_heard() {
        assert!(claims_run("I compiled it and it prints 8."));
        assert!(claims_run("When I ran your loop it stopped at 7."));
        assert!(claims_run("I\u{2019}ve run the tests: they pass."));
        assert!(!claims_run("Run it yourself and see."));
        assert!(!claims_run("The taxi ran late."));
        assert!(speaks_of_run("Running it gives 8."));
        assert!(speaks_of_run("The output is 1 when both inputs are 1."));
        assert!(!speaks_of_run("What do you expect it to print?"));
        // A name, and a lesson's answer, are found as words.
        assert!(names("self.step()", "step") && names("Cpu::step", "step"));
        assert!(!names("steps", "step") && !names("footstep", "step"));
        assert_eq!(inline_names("Call `step` then `run`."), ["step", "run"]);
        assert!(gives("It is EIGHT patterns.", "eight"));
        assert!(!gives("Eighteen.", "eight"));
    }
}
