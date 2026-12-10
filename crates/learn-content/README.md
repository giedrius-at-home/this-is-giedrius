# Writing for Learn

How a lesson, its figures and a build are written. Read this, then
`src/kit.rs` (the figure trait and the drawing classes),
`src/bits/numbers.rs` (three finished lessons) and `src/bits/register.rs`
(their figures, with tests). The lesson builders are at the foot of
`crates/learn-types/src/lib.rs`.

## Who it is for

One reader: fluent in Python, works as a data engineer, knows machine
learning and pipelines, has basic Linux. He is changing field towards ML
and data infrastructure. He wants to *build*, not to be refreshed: a
lesson must leave him able to calculate and predict, not only recognise.

## A lesson

A lesson is 10 to 15 minutes of short steps, in the manner of
brilliant.org: a few lines of text, a figure to play with, a question,
and again.

- `Lesson::new(course, name, title, minutes)`, then `.summary(...)`: one
  sentence saying what he can do afterwards.
- **16 to 24 steps.** It opens with text. Never more than two text steps
  in a row; a figure is always followed by something to do with it.
- **3 or 4 figures**, each a working model of the mechanism: it computes
  what it shows from its state, it is never a set of canned frames.
- **7 to 10 questions**, of mixed kinds:
  - at least two `goal` questions, answered by bringing a figure to a
    state ("make the register hold −3");
  - at least three calculations (`number`, or `about` with a tolerance)
    with real figures: a miss rate, a size in bytes, a clock period;
  - `choice` with wrong options a thoughtful person would pick, `multi`,
    `word` (a hex value, an instruction), `order` (steps in sequence).
- Every question has an **explanation that teaches**: why the answer is
  the answer, and why the tempting wrong one is wrong. Give the harder
  ones a `.hint(...)`.
- Predict, then reveal: ask what will happen before the figure shows it.
- Tie it to his work where the tie is real: NumPy and PyTorch behaviour,
  a Parquet file, a GPU's memory, a training loop. Do not force it.
- It ends with a text step, `**What you can do now**` and a short list,
  and one line on what comes next.
- A question's key (`"make37"`) is its name for good: review history
  hangs on `course.lesson.key`. Never rename one.

### Text

- Plain words, short paragraphs, "you". No hype, no jokes that need
  explaining, no em dashes.
- Say a thing once. Define a term where it first appears, in **bold**.
- Markup: paragraphs, `**bold**`, `*emphasis*`, `` `code` ``, fenced code
  blocks, `- ` and `1. ` lists, `> ` notes. No headings, tables or links.
- Maths in Unicode: 2ⁿ, 2⁻³, ×, −, ≈, ≤, →. Numbers with thin grouping
  in prose are written with a plain space: 16 777 216.
- British spelling, as in the rest of the app (colour, organise).

### Being right

Every fact and number must be right; this is the whole value of the
course. Compute numbers in a test instead of by hand where you can. Where
a figure varies by machine (a latency, a cache size), say "about" and
give a typical one. Leave out what you are not sure of, and say in your
hand-over what you would like checked.

## A figure

A figure is a plain struct with `new(spec: &FigureSpec)` and
`impl Figure` (see `kit.rs`). It is pure Rust: no browser, no clock, no
randomness (use a small fixed generator if a sequence must look random),
no dependency beyond `learn-types`.

- **Id**: kebab-case, starting with its lesson's prefix (`float-bits`,
  `cache-sim`). Ids are looked up across every course, so a prefix
  belongs to one lesson in the whole app; the lesson's brief names it.
  Parameters in the spec set how it starts, so one figure serves several
  steps.
- **Size**: at most 400 units wide, and about 340 high. On a phone 400
  units are about 340 px, so nothing smaller than `lf-tiny`, and little
  of that. Use the width: a drawing that keeps to the middle 250 units
  is small on a phone for no reason.
- **Looks**: only the `lf-…` classes listed at the top of `kit.rs`. No
  colours, no inline styles, no new CSS. Colour never carries meaning
  alone: the state is also in the drawing's text or the readout.
- **Controls** (`slider`, `toggle`, `button`, `pick`): at most four. Their
  ids and kinds stay the same for the figure's life; a test checks it. A
  `pick` of up to four options is drawn as a segmented control, a longer
  one as chips.
- **Parts to press**: `svg.hit(id, label, |s| …)`, with a label a screen
  reader can say, and a `rect` or `circle` directly inside (hover and
  focus are drawn on those).
- **`readout()`**: one full sentence with the numbers in it, saying what
  the figure shows now. It is shown under the drawing and read in its
  place.
- **`reached(goal)`**: `key=value` pairs joined by `&` (`all_wanted`). A
  goal must not hold at the start, and must be reachable: write a test
  that does the actions and asserts it.
- **`ticking()`**: `Some(ms)` only while it plays by itself, and it stops
  by itself.

Test each figure: its logic, its goals, and that the drawing contains
what it should. The crate's own tests (`src/lib.rs`) check every lesson
and figure for the rules above.

## A build

A course's project, written from a spec and checked by tests and by his
own measurements. `Build` in `learn-types`: a brief, milestones (each
with the command that proves it), and measures he records. Its starter
crate lives under `learn/builds/<name>/` (outside the workspace) and is
copied out to his own repository, where the finished build is his
portfolio. A reference solution that proves the tests can pass lives
under `learn/builds/.reference/<name>/`.

## Before handing over

```bash
cargo fmt -p learn-content
```

```bash
cargo clippy -p learn-content --all-targets -- -D warnings
```

```bash
cargo test -p learn-content
```

Then look at what you drew. The tests cannot see that two labels
overlap or that a glyph is missing from the font (a combining mark such
as the bar of Q̄ is: write Q′). This writes every figure of every lesson
to one page, as it starts and after some presses; serve it beside a
built app and open it in a browser:

```bash
cargo run -p learn-content --example gallery -- app/ui/dist/gallery.html /main-<hash>.css
```
