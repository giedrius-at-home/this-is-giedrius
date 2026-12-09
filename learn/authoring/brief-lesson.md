# Brief for writing one lesson of Learn (phase 2: the rest of Foundation)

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

He has finished the course "How bits move" (course id `bits`): binary,
bytes and endianness, two's complement, floats, gates, adders, memory
cells, a RISC-V processor, pipelines and branch prediction, caches
(64-byte lines, miss rates, average access time), SIMD, Amdahl's law,
memory bandwidth, false sharing and NUMA at a first level. Build on it;
do not re-teach it.

## Set up (do this first)

You are in your own git worktree of the repository. Run

    git merge-base --is-ancestor e4c4eda HEAD && echo ok

If it does not print `ok` and `git status --short` is empty, run
`git reset --hard e4c4eda`. If `crates/learn-content/src/linux/mod.rs`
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
4. One longer finished lesson as a model of depth and of a simulation
   figure: the `lessons()` function and the `CacheSim` figure in
   `crates/learn-content/src/bits/cache.rs`.
5. The lesson builders at the foot of `crates/learn-types/src/lib.rs`.
6. The tests in `crates/learn-content/src/lib.rs`: they run over your
   lesson and every figure it uses.

## Your file

Your prompt names it (for example `crates/learn-content/src/linux/shell.rs`).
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
  `sh-`). Figure ids are looked up across the whole app, so do not use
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
- Tie it to his work where the tie is real: a PyTorch DataLoader's worker
  processes, a training job killed by the OOM killer, a Parquet file, a
  job on a cluster, a model server in a container. Do not force it.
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

## This machine is in use

This server also runs the owner's live application. So:

- No `sudo`, no installing packages, no downloads, no changing system
  settings, no `systemctl` on system units.
- Do not signal, trace or stop any process you did not start. Do not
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
