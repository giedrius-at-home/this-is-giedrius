# Brief for writing one build of Learn (phase 3: Data systems)

You are writing ONE build for "Learn", a learning app inside a Rust
repository. A build is the course's project: the learner writes a real
piece of systems software from a specification, the tests you write tell
him when each milestone is done, he measures it, and he publishes it as
portfolio. You write the specification, the starter crate with its
tests, a reference solution that proves the tests can pass, and the
page's content.

First read `brief-lesson-data.md`, which lies beside this file: the learner,
the set-up check, the text rules, the safety limits on this machine and
the hand-over all apply to you. This file says what a build is.

## Set up differs in one point

Your base commit is `9ed946e`, not the one `brief-lesson-data.md` names:
run `git merge-base --is-ancestor 9ed946e HEAD && echo ok`, and if it does
not print `ok` and `git status --short` is empty, run
`git reset --hard 9ed946e`. The course's lessons are written at that
commit; read the ones your build leans on, so that the build uses their
words and their example.

## Read first

1. `crates/learn-content/README.md`, the section "A build".
2. `crates/learn-content/src/bits/build.rs`: a finished build's page
   (brief, milestones with the command that proves each, measures).
3. `learn/builds/riscv-emu/`: its starter crate (and glance at
   `learn/builds/matmul/` for a build with measurements). Read `README.md`,
   `src/lib.rs` (the whole interface, documented, every body a `todo!`)
   and two of the files under `tests/`.
4. `learn/builds/.reference/riscv-emu/`: its reference solution (same
   tests, bodies written).
5. `Build`, `Milestone` and `Measure` in `crates/learn-types/src/lib.rs`.
6. `.github/workflows/ci.yml`, the step "Learn's builds": CI runs the
   reference's tests. Do NOT edit that file; say in your report which
   command CI should run for yours.

## What you write

1. `learn/builds/<name>/`: the starter. A crate outside the workspace
   (its own `Cargo.toml` with an empty `[workspace]` table if the
   riscv-emu one has it, its own `Cargo.lock`), edition 2024.
   - `src/lib.rs` (and modules if needed) holds the complete interface:
     every type and function signature, each documented to the point
     where it can be written from the documentation and the tests alone,
     every body `todo!()`. It must compile, and `cargo clippy` must be
     quiet on it apart from what `todo!` causes.
   - `tests/m1_….rs` to `tests/mN_….rs`: one file per milestone, 5 to 8
     milestones, in the order they are built. Each test's name says what
     it demands; a failing assertion says what was expected. The tests
     are the specification: thorough enough that code which passes them
     is right, including the edge cases a first attempt gets wrong.
   - `README.md`: what he is building, the milestones, the conventions,
     how to run each milestone, how to take the measurements, and what
     the write-up must contain.
   - Benchmarks or examples he needs for the measurements.
   - Dependencies: none where it is reasonable. If one is truly needed
     (say so and why in your report), it must already be in
     `~/.cargo/registry` on this machine: you cannot download.
2. `learn/builds/.reference/<name>/`: the same crate with every body
   written. All tests pass: `cargo test --locked --manifest-path
   learn/builds/.reference/<name>/Cargo.toml`. Clippy with `-D warnings`
   is clean. It is honest, readable code he may study after finishing,
   not a trick to satisfy the tests. The `tests/` directories of the
   starter and the reference are identical (check with `diff -r`).
3. `crates/learn-content/src/<course>/build.rs`: set `READY` to `true`
   and write `project()`: id, title, about, the brief (why it is worth
   building, how to start, the rules, what to measure; model it on the
   bits one and keep its four rules), `path`, the milestones (each with
   what it is, what he must understand to pass it, and the exact
   command), and 2 to 4 measures.

Besides these you edit nothing. In particular do not edit the course's
`mod.rs`, `Cargo.toml` of the workspace or the CI file.

## The bar

- It is real: the finished thing does what the real thing does, small.
  A stranger reading his repository sees systems work, not an exercise.
- It is his to write: about 600 to 1 500 lines for him. The starter
  gives the interface and the tests, never the idea of the solution.
- Each milestone is a session or two of work and teaches one thing from
  the course's lessons. Say which lesson in the milestone's text.
- The measurements make him predict before he measures, and compare
  with the real thing where a fair comparison exists.
- Tests are deterministic and quick (the whole reference suite in well
  under a minute of CPU on two shared cores), and do not depend on
  timing. A test that needs something the machine may not offer (a
  privilege, a kernel feature, a number of cores) detects that, prints
  one clear line saying what was skipped and why, and passes; the
  README says how to run it where it can run. Concurrency tests run
  enough iterations to catch a race most of the time but stay within
  the time limit; say in the README how to run them harder (loom, miri
  or ThreadSanitizer, if those apply and he can install them).
- No `unsafe` unless the subject needs it; where it does, every block
  has a comment saying why it is sound, and the lib documents the rule.

## Verify

    cargo fmt --manifest-path learn/builds/<name>/Cargo.toml
    cargo fmt --manifest-path learn/builds/.reference/<name>/Cargo.toml
    cargo build --manifest-path learn/builds/<name>/Cargo.toml --all-targets
    cargo clippy --manifest-path learn/builds/.reference/<name>/Cargo.toml --all-targets -- -D warnings
    cargo test --locked --manifest-path learn/builds/.reference/<name>/Cargo.toml
    diff -r learn/builds/<name>/tests learn/builds/.reference/<name>/tests
    cargo fmt -p learn-content
    cargo clippy -p learn-content --all-targets -- -D warnings
    cargo test -p learn-content

The starter's tests must compile and FAIL at a `todo!` (run one to see).
Remove every `target` directory under `learn/builds` before committing,
and check `git status` shows no build output.

## Finish

Commit the starter, the reference and `build.rs` with the message your
prompt gives, ending with the line

    Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>

Do not push. Report, briefly: branch and commit hash, the milestones
with their commands, the measures, the reference's line count and test
count and how long the suite takes, any dependency, the command CI
should run, what you could not verify on this machine, and anything you
would like checked.

## One more rule about the toolchain

The only Rust toolchain on this machine is 1.99.1. Never name another
(`+stable`, `+nightly`, a `rust-toolchain` file of your own): rustup
would download it, and downloads are not allowed. Export
`RUSTUP_AUTO_INSTALL=0` before any cargo or rustc command.

