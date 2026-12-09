# Brief for writing one lesson of Learn (phase 3: Data systems)

You are writing ONE lesson, with its interactive figures, for "Learn", a
brilliant.org-style learning app inside a Rust repository (Leptos UI;
lesson content is Rust in `crates/learn-content`). Your prompt names the
course, your file, the lesson id, the figure prefix and what the lesson
must cover. This file holds everything that is the same for every lesson.

## The learner

One person: a data engineer, fluent in Python, who knows machine learning
and data pipelines at the level of using them, has basic Linux, prefers
Rust to C++, and lives in the Netherlands. He is changing field towards
ML and data infrastructure (clusters, GPUs, storage, schedulers). He
asked for depth: "a builder, not a knowledge refresher". After a lesson
he must be able to calculate, predict and do, not only recognise. He has
a Mac laptop and an ARM Linux server (2 cores, Ubuntu-like), reached over
ssh.

He has finished the whole Foundation stage, four courses: "How bits
move" (binary, bytes and endianness, floats, a RISC-V processor, caches
with 64-byte lines), "Fluent Linux" (shell, files and inodes, processes,
system calls, virtual memory and the page cache, containers, networking,
/proc), "Systems programming in Rust" (ownership, layout, traits,
unsafe, FFI, threads, atomics, async) and "Performance engineering"
(measuring, profiling, cache-friendly layout, loop order and blocking,
SIMD, the roofline, memory bandwidth, false sharing, floating point,
Amdahl and Gustafson). Build on them and name the lesson you lean on;
do not re-teach them.

This stage is the one closest to his present job. He is a data engineer
whose pipelines run on Databricks: assume he uses PySpark, Parquet and
Delta tables from the outside, and SQL daily. Do not assume he has run
Kafka or Flink. The stage shows him the inside of these tools, so that
he can predict what a job, a file or a query will cost.
Code he writes in this stage is Rust (and SQL or Python where the lesson
is about them).

## Set up (do this first)

You are in your own git worktree of the repository. Run

    git merge-base --is-ancestor 640935a HEAD && echo ok

If it does not print `ok` and `git status --short` is empty, run
`git reset --hard 640935a`. If `crates/learn-content/src/formats/mod.rs`
still does not exist after that, stop and report.

## Read first, in this order

1. `crates/learn-content/README.md`: the rules. Follow every one.
2. `crates/learn-content/src/kit.rs`: the `Figure` trait, the controls,
   the `Svg` builder and the list of `lf-…` classes (the only styling a
   figure may use), and the helpers `grouped`, `counted`, `bytes`,
   `all_wanted`.
3. `crates/learn-content/src/bits/numbers.rs` (three finished lessons)
   and `crates/learn-content/src/bits/register.rs` (their figures, with
   tests).
4. One finished lesson of the last course as the model of depth, of
   simulation figures and of their tests:
   `crates/learn-content/src/performance/layout.rs` (the lesson, then
   two of its figures; you need not read all of it).
   Then one finished lesson of THIS stage, for its voice and for how it
   handles tools that are not on this machine:
   `crates/learn-content/src/formats/skipping.rs` (the lesson text and
   one figure).
5. The lesson builders at the foot of `crates/learn-types/src/lib.rs`.
6. The tests in `crates/learn-content/src/lib.rs`: they run over your
   lesson and every figure it uses.

## Your file

Your prompt names it (for example `crates/learn-content/src/formats/rows.rs`).
It is a stub. Replace its body, keeping the two public functions
`lessons() -> Vec<Lesson>` and `figure(spec) -> Option<Box<dyn Figure>>`,
which are already wired into the course's `mod.rs`. Edit NO other file:
several other agents are writing the neighbouring lessons at this moment,
each in its own file, and the files are merged afterwards. If you need a
helper that exists in `bits/register.rs` or `kit.rs`, import it; if you
need a new one, keep it private in your file.

- The lesson is `Lesson::new("<course id>", "<name>", "<title>", minutes)`
  with the course id and name from your prompt. One lesson, unless your
  prompt says two.
- Every figure id starts with the prefix from your prompt (for example
  `col-`). Figure ids are looked up across the whole app, so do not use
  any other prefix.
- A question's key is its name for good; choose short clear ones.

## The bar

- 18 to 24 steps, 3 or 4 figures, 8 to 10 questions, as the README says.
  Lean towards the upper end: this stage is where he said the plan looked
  too shallow.
- Each figure is a working model: a small simulation of the mechanism
  with state, that computes what it shows. For an operating-system or
  language topic that means modelling the thing (a file-descriptor table,
  a page table, a scheduler's queue, a borrow's lifetime) and letting him
  act on it, not drawing a static diagram. At least two goal questions
  are answered by bringing a figure to a state.
- At least three questions are calculations with real numbers. Compute
  every number in a test where you can.
- Real commands and real code, exactly as he would type or write them, in
  fenced code blocks. Every command, flag and output you show must be
  right: run it on this machine where it is safe to (see below) and say
  in your report which ones you could not run. For Linux topics note in a
  short sentence where macOS differs, only if it matters to him.
- Tie it to his work where the tie is real: a PySpark job, a Delta or
  Parquet table on object storage, a pandas or Polars frame, a DuckDB
  query on his laptop, a Kafka topic, a training set read by a
  DataLoader. Do not force it.
- The lesson's `.summary(...)`, its title and a figure's labels are shown
  as plain text: no backticks or `**` in them (a test refuses them in
  titles and summaries). Step text, prompts, options, hints,
  explanations and figure captions are markup and may use both.
- Where a place or institution makes an example concrete, prefer a Dutch
  or European one you are sure of over an American one. Do not invent
  facts about any.
- The lesson ends with a text step: `**What you can do now**`, a short
  list, and one line on what comes next (your prompt says what that is).

## What the first course's review found (do not repeat these)

- No combining characters (a bar over a letter, accents built from two
  code points): the fonts draw them beside the letter. Write Q′, not Q
  with a combining macron.
- A shape alone never says what a thing is: label boxes with words.
- Use the width of the drawing. A figure is at most 400 units wide and is
  shown about 340 px wide on a phone; one that keeps to the middle 250
  units is small for no reason. Nothing under `lf-tiny`, and little of
  that.
- Plurals: "1 miss", "3 misses" (`kit::counted`). Thousands apart in
  numbers that are read (`kit::grouped`), but never inside code, a
  command or an address.
- The readout is one full sentence with the numbers in it.
- No em dashes; British spelling; "you"; say a thing once.
- In a drawing, text never crosses a line or the edge of a box, and a
  name never sits on the border between two cells: the last review
  found six of these in a browser. Leave room, or shorten the words.
  When a run of cells shares one name, draw the run as one box.

## What is and is not on this machine

There is no pyarrow, pandas, NumPy, DuckDB, Spark, Java or Kafka here,
and nothing may be installed. There is `python3` (standard library
only), `rustc` and `cargo` 1.99, `sqlite3`, `xxd`, `gzip` and `zstd`.
So:

- A fact about a format or a system comes from its specification or its
  official documentation, not from memory. You may read those pages with
  your web tools (read pages only; download no files). Give defaults
  with the version they hold for (a Spark or Kafka default changes
  between versions).
- Output you show from a tool you could not run here (a pyarrow call, a
  DuckDB or Spark plan) must be what the documentation shows, kept
  short, and listed in your report under "not run". Prefer to show what
  you CAN compute: bytes, sizes and layouts from a small Rust or Python
  program you ran, or from the figure's own model.
- Never invent a benchmark number. A number is computed from a stated
  model, or quoted with its source, or marked "about" with the reason.

## This machine is in use

This server also runs the owner's live application. So:

- No `sudo`, no installing packages, no downloads, no changing system
  settings, no `systemctl` on system units.
- Do not signal, trace or stop any process you did not start. Never
  pick a process by name (`pgrep`, `pkill`, `killall`): other sessions
  run processes with the same names here. Signal only a pid you
  captured at launch (`$!`, a child handle), and check it is not empty. Do not
  touch `/opt` or anything outside your worktree and your own scratch
  files.
- Experiments you run to check a fact must be small and short: under
  about 200 MB of memory, a few seconds of CPU, no listeners on anything
  but 127.0.0.1, and cleaned up afterwards.
- Two cores are shared with a dozen other agents: do not run benchmarks
  and trust their timings; where a number depends on the machine, the
  lesson says "about" and explains the reason, as the README asks.

## Verify

    cargo fmt -p learn-content
    cargo clippy -p learn-content --all-targets -- -D warnings
    cargo test -p learn-content

All three must pass. Write unit tests in your file for each figure: its
logic, every goal reachable by actions (do the actions, assert
`reached`), and that the drawing contains what it should.

## Finish

Commit your one file in your worktree with the message your prompt gives,
ending with the line

    Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>

Do not push. Report, briefly: your branch name and commit hash
(`git rev-parse --abbrev-ref HEAD`, `git rev-parse HEAD`), the lesson id
and title, the figure ids with their parameters and goal keys, the number
of steps and questions, which commands or facts you could not verify, and
anything you would like checked.

## One more rule about the toolchain

The only Rust toolchain on this machine is 1.99.1. Never name another
(`+stable`, `+nightly`, a `rust-toolchain` file of your own): rustup
would download it, and downloads are not allowed. Export
`RUSTUP_AUTO_INSTALL=0` before any cargo or rustc command.

## Update, 9 December: pyarrow and DuckDB are now here

The owner allowed a private install of exactly two libraries: pyarrow
26.0.1 and DuckDB 2.0.1 (its Python module; there is no `duckdb`
command-line program). Use them with

    export PYTHONPATH=/tmp/claude-1002/-home-dev-this-is-giedrius--claude-worktrees-hpc-learning-platform-af7d6d/61aa3767-d48a-4c4b-ba16-5bf16336133c/scratchpad/pylibs

and plain `python3`. This overrides every sentence in the briefs and
assignments that says there is no pyarrow or DuckDB on this machine:
a pyarrow or DuckDB call, and output from one, must now be RUN here
and shown as it really is. Everything else stands: there is still no
NumPy, pandas, Polars, Spark, Java, Kafka or Docker (so `to_numpy()`
and `to_pandas()` cannot run), nothing else may be installed or
downloaded (no pip, and DuckDB must not fetch extensions), and the
limits on memory, CPU and processes are unchanged.

