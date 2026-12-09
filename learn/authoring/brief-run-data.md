# Brief: run a lesson's Python and SQL against the real libraries

You are checking one or two lessons of a self-study course (masters
level; the learner is a data engineer) against real software. The
lessons were written on a machine that had no Parquet or Arrow library,
so every pyarrow and DuckDB call in them was taken from documentation
and never run. Now pyarrow 26.0.1 and DuckDB 2.0.1 are available, and
your job is to run what can be run and report every place where the
lesson and the real behaviour differ.

You are read-only on the repository
(`/home/dev/this-is-giedrius/.claude/worktrees/hpc-learning-platform-af7d6d`):
do not edit any file in it, do not commit.

## How to run

    export PYTHONPATH=/tmp/claude-1002/-home-dev-this-is-giedrius--claude-worktrees-hpc-learning-platform-af7d6d/61aa3767-d48a-4c4b-ba16-5bf16336133c/scratchpad/pylibs
    python3 -c "import pyarrow, duckdb; print(pyarrow.__version__, duckdb.__version__)"

Work in a scratch directory of your own (`mktemp -d` under
`/tmp/claude-1002/`), keep your scripts and data there, and remove it
at the end. DuckDB is used through its Python module
(`duckdb.sql("...")`); there is no `duckdb` command-line program, so
where the lesson shows a dot-command of the shell, say that you could
not run it.

NOT installed, and nothing may be installed or downloaded: NumPy,
pandas, Polars, Spark, Java. So `to_numpy()`, `to_pandas()`,
`pd.read_parquet`, anything PySpark: list these as "still not run".
Do not try pip, do not fetch anything from the network. If a DuckDB
feature wants to download an extension, stop and report that instead.

## This machine is in use

It also runs the owner's live application. Keep every experiment
small: data of at most a few hundred thousand rows unless the lesson's
claim needs more, under 300 MB of memory, a few seconds of CPU, no
listeners, no `sudo`, no installing. Never pick a process by name and
signal nothing you did not start. Never name a Rust toolchain
(`+stable`); you should not need Rust at all.

## What to check

Read the function that builds the lesson (the chain starting at
`Lesson::new(...)`): texts, questions, explanations, hints, captions.
For every pyarrow or DuckDB call, option, default, attribute name,
column name, shown output and stated behaviour:

- run it, on small data you generate to match the lesson's example
  (the table `trips` and its columns as the lesson describes them);
- does the call work exactly as written (argument names, types)?
- is the stated default what the library does (write a file with
  defaults and read its metadata back)?
- does output the lesson shows match what you get, in shape and in
  the names of fields and columns? Sizes will differ with your data;
  say only whether the lesson's claims about direction and rough
  magnitude hold;
- where the lesson says "X raises" or "X is refused", does it, and
  with which message?
- where the lesson states what a writer puts in a file (encodings,
  statistics, page index, Bloom filters, dictionary fallback, row
  group sizes), write the file and look, with
  `pq.read_metadata`/`pq.ParquetFile` and DuckDB's `parquet_metadata`,
  `parquet_schema`, `parquet_file_metadata`, `parquet_kv_metadata`.

## Report

Most serious first. For each difference: the line number, the quoted
sentence or snippet, what really happens (paste the minimal script and
its output), and a replacement in the lesson's voice (plain British
English, "you", no em dashes). Then a short list of what you ran and
confirmed, and a list of what is still not run and why. If nothing
differs, say so plainly. No padding.

