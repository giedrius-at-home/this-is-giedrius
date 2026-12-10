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

- facts about a file format, a protocol or a data system (Parquet,
  Arrow, Thrift, Snappy, Zstandard, Spark, Kafka, Flink, Delta,
  Iceberg, DuckDB, pandas, object stores): field names and ids, byte
  layouts, encodings, defaults and the version they hold for, what is
  guaranteed against what one implementation happens to do. Check each
  against the specification or the official documentation, which you
  may read with your web tools (read pages only; download no files),
  and cite the page you relied on;
- every byte the lesson shows (hex dumps, varints, level encodings):
  decode it by hand or with a tiny program and say whether it is what
  the text claims;
- every number: recompute the arithmetic in each question, answer,
  tolerance and explanation;
- code snippets: would each compile and do what the text says
  (Rust 1.99.1, edition 2024; this machine is AArch64 Linux, glibc)?
- prices, limits and performance figures: is the source named, is the
  number what the source says, is it dated or marked "about";
- anything the lesson's author listed as unverified (your prompt
  repeats that list).

Do not report style, pedagogy or layout.

## What you may run

This machine also runs the owner's live application and other
sessions' processes. You may compile and run tiny Rust or C programs
in your own scratch directory (make one with `mktemp -d` under
`/tmp/claude-1002/`, remove it at the end), read `/proc` and `/sys`,
and run `--help`/`--version`. There is no pyarrow, pandas, DuckDB,
Spark, Java or Kafka on this machine and nothing may be installed:
`python3` has its standard library only. Keep it small: no downloads (cargo and
rustup must not touch the network; use `rustc` directly or
`cargo --offline`). Never name a toolchain that is not installed
(`+stable`, `+nightly`): rustup would download it. The only toolchain
is 1.99.1; export `RUSTUP_AUTO_INSTALL=0` before any cargo or rustc
command, no installing, no `sudo`, under 200 MB of memory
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

