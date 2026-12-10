# Rules for working on this server (read first; they override the briefs where they differ)

This machine has 2 cores and 12 GB, runs a production service, and was
rebooted on 9 December because six Rust builds at once overloaded it.

- Your base commit is the one your prompt names, not the one a brief
  names. Run `git merge-base --is-ancestor <base> HEAD && echo ok`; if
  that does not print `ok` and `git status --short` is empty, run
  `git reset --hard <base>`.
- EVERY cargo command: prefix `nice -n 10` and export
  `CARGO_BUILD_JOBS=1 RUSTUP_AUTO_INSTALL=0` and the `CARGO_TARGET_DIR`
  your prompt names (your own build folder on disk). This holds for the
  workspace AND for any small crate you write under `learn/labs/` or
  `learn/builds/` (pass the same variables; never leave a `target`
  folder inside the repository or your worktree). The only toolchain is
  1.99.1: never name another.
- Build and test in batches, not after every edit. Never run two cargo
  commands at once. No benchmark longer than a minute; keep data sets
  small (a lab's scale 1 at most).
- /tmp is MEMORY on this machine (a tmpfs): keep scratch files small
  (tens of MB at most), delete generated data as soon as you have the
  numbers, and never put a build folder there.
- pyarrow 26.0.1 and DuckDB 2.0.1 are available as the briefs' last
  section says. Nothing else may be installed or downloaded. No sudo,
  no touching /opt, no signalling processes you did not start.
- Commit a work-in-progress as soon as your files compile, and again
  after each batch: the server may be restarted under you.
- Finish: one commit with the message your prompt gives, ending with
  the trailer line the brief gives. Do not push. Delete your
  `CARGO_TARGET_DIR` folder before handing back. Hand back the report
  the brief asks for, with what was not run and what is from memory.

What fact-checks of this course's lessons found, so do not repeat it:
a Spark plan must be in the form a CURRENT Spark prints
(`AdaptiveSparkPlan isFinalPlan=false`; `Exchange hashpartitioning(k#33,
200), ENSURE_REQUIREMENTS, [plan_id=59]`; no `*(n)` and no
`ColumnarToRow` before the run); Spark SQL exchanges with at most 200
partitions use the bypass shuffle writer (no map-side sort), sorting
starts at 201; where documentation and source disagree, follow the
source (tag v4.3.0) and say so; a number from a model is the model's
choice, not a measurement; state as fact only what you looked up.

## One compile at a time on this machine (added 9 December, overrides the above where they differ)

Up to four writers now work at once, so compiles take turns. EVERY
cargo or rustc command you run (build, check, clippy, test, run, also
for a lab's or build's own crate and for scratch copies) must be
wrapped in the shared lock:

    flock /home/dev/.cache/learn-compile.lock nice -n 10 cargo ...

with `CARGO_BUILD_JOBS=1 RUSTUP_AUTO_INSTALL=0` and your own
`CARGO_TARGET_DIR` exported as before. `flock` waits until no other
writer is compiling; waiting several minutes is normal, do not
work around it and do not run a command without it. Keep each locked
command short: one cargo command per lock, never a long shell loop
inside one lock (a loop that reruns tests takes the lock once per
run). `cargo fmt` needs no lock. Any earlier instruction to wait ten
minutes before compiling is replaced by this lock.

## The disk is small too

The disk is 48 GB and shared with the owner's live application; it
filled once. For every cargo command also export `CARGO_INCREMENTAL=0`,
`CARGO_PROFILE_DEV_DEBUG=0` and `CARGO_PROFILE_TEST_DEBUG=0`. Before a
compile run `df -h /`: with less than 1.5 GB free, do not compile; stop
and report. Delete your build folder as soon as your piece is committed.
Never delete a folder that is not yours.
