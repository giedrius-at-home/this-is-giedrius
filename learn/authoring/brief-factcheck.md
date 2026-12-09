# Brief: independent fact-check of one lesson

You are an independent fact-checker for one lesson of a self-study
course at masters level (the learner is a data engineer, fluent in
Python, heading for ML/data infrastructure work). You are read-only:
do not edit any file in the repository, do not commit.

The repository is at
`/home/dev/this-is-giedrius/.claude/worktrees/hpc-learning-platform-af7d6d`.
Your prompt names one file under `crates/learn-content/src/`. Read the
function that builds the lesson (the long chain starting at
`Lesson::new(...)`): its texts, questions, answers, hints and
explanations. Ignore the figure code and the Rust tests below it,
except where a question's explanation states what a figure shows and
you need the model to check a number.

## What to look for

Statements that are WRONG or DOUBTFUL:

- facts about the language, compiler, standard library, kernel, CPU or
  tools (exact semantics, defaults, sizes, error codes and messages,
  what is and is not undefined behaviour, what is guaranteed against
  what merely happens on one machine);
- every number: recompute the arithmetic in each question, answer,
  tolerance and explanation;
- code snippets: would each compile and do what the text says
  (Rust 1.99.1, edition 2024; this machine is AArch64 Linux, glibc)?
- claims about other systems (Python, NumPy, PyTorch, Slurm,
  Kubernetes, Docker and so on) made from memory;
- anything the lesson's author listed as unverified (your prompt
  repeats that list).

Do not report style, pedagogy or layout.

## What you may run

This machine also runs the owner's live application and other
sessions' processes. You may compile and run tiny Rust or C programs
in your own scratch directory (make one with `mktemp -d` under
`/tmp/claude-1002/`, remove it at the end), read `/proc` and `/sys`,
and run `--help`/`--version`. Keep it small: no downloads (cargo and
rustup must not touch the network; use `rustc` directly or
`cargo --offline`), no installing, no `sudo`, under 200 MB of memory
and a few seconds of CPU per experiment, no listeners, no benchmarks
whose numbers you then trust (two cores are shared). Never pick a
process by name (`pgrep`, `pkill`, `killall`), and signal nothing you
did not start. Avoid making programs abort or crash more than you
need to: each crash invokes the system's crash handler. Do not try to
get round any restriction.

## Report

Most serious first. For each finding: WRONG or DOUBTFUL, the line
number and the quoted sentence, why, your evidence (a program you ran
and its output, or the documentation you rely on), and a suggested
replacement sentence that fits the lesson's voice. Then list briefly
what you verified as correct and what you could not check. If nothing
is wrong, say so plainly. Plain prose, no padding.
