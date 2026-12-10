# Brief for writing one lab of Learn (phase 3: Data systems)

You are writing ONE lab for "Learn", a brilliant.org-style learning app
inside a Rust repository. A lab is a lesson done at a terminal, on the
learner's own machines: he predicts, runs, and explains what he sees.

First read `brief-lesson-data.md`, which lies beside this file: the learner,
the set-up check, the text rules, the safety limits on this machine, the
verification and the hand-over all apply to you unchanged. This file
says only where a lab differs from a lesson.

## Set up differs in one point

Your base commit is `9ed946e`, not the one `brief-lesson-data.md` names:
run `git merge-base --is-ancestor 9ed946e HEAD && echo ok`, and if it does
not print `ok` and `git status --short` is empty, run
`git reset --hard 9ed946e`. The course's lessons are written at that
commit; read the ones your assignment leans on.

## Read first

After the list in `brief-lesson-data.md`:

1. `crates/learn-content/src/bits/lab.rs`: a finished lab. Yours has the
   same shape and the same voice.
2. `learn/labs/bits/`: its material (a small crate outside the
   workspace, with a README).

## What a lab is

- `Lesson::new("<course>", "<name>", "<title>", minutes).lab()`, with a
  `.summary(...)`. 60 to 90 minutes.
- Steps are `.text(...)`, `.task(...)` (something to do at the terminal,
  shown with a "Done" tick) and questions. 14 to 22 steps: about 8 to 12
  tasks and 6 to 9 questions. No figures are needed; your `figure`
  function returns `None`.
- A task is exact: the commands in fenced `bash` blocks, one command per
  block, what he should see, and what to do when it differs. Each task
  starts with a bold phrase naming it.
- **Predict first.** Where a result can be predicted, a question asks
  for the prediction before the task that runs it, and its explanation
  says what he will then see and why.
- **Questions ask for reasons, not for his numbers.** His Mac and his
  server give different figures; a question's answer must be the same on
  every machine (a count that follows from the mechanism, an exit
  status, which of two runs is faster and why, the name of the file that
  holds a value). A calculation question gives its own numbers.
- Every command, flag and output must be right. Run every command you
  can on this machine (within the safety limits) and paste what matters
  from the real output, with anything that identifies this machine
  (hostname, addresses, user names, process ids of other people's
  processes) replaced by neutral examples. In your report, list every
  command you could NOT run here and why.
- Where a step cannot work on macOS, say so in the step and tell him to
  do it on the server. He reaches the server over ssh; he is an ordinary
  user there and may or may not have `sudo`. If a step needs root, say
  so plainly, give the reason, and give a way to see the same thing
  without it where one exists.
- Nothing in a lab may endanger the machine it runs on: no fork bombs,
  no filling the disk or the memory, no changing system settings, no
  killing processes he did not start. Experiments that provoke a limit
  do so inside a limit he sets first (`ulimit`, `systemd-run --user
  --scope -p MemoryMax=…`), and clean up after themselves.
- The lab ends with a text step: `**What you can do now**`, a short
  list, and one line on what comes next.

## Tools the learner has and this machine has not

He is a data engineer: on his Mac he can make a Python virtual
environment and `pip install pyarrow duckdb` (a task tells him to, once,
at the start of the part that needs it). This machine has neither, and
nothing may be installed. So split the lab in two kinds of step and keep
them apart:

- steps with the lab's own programs, `xxd`, `python3` with its standard
  library, `gzip`, `zstd` and `sqlite3`: run every one here and show
  real output;
- steps with pyarrow or DuckDB: write them from the official
  documentation of a stated version (read the pages with your web
  tools; download nothing), show no output you did not see, ask
  questions whose answers follow from the mechanism and not from the
  output, and list every such command in your report under "not run".
  Keep these to the calls the documentation shows plainly.

## Material

If the lab needs files (small programs, a script, a unit file), put them
under `learn/labs/<course>/<lab>/` with a `README.md` that says what each
is. Programs are Rust with no dependencies (a crate outside the
workspace, with its own `Cargo.lock`, as `learn/labs/bits` is) or plain
shell or C where that is the subject. Keep them short enough to read in
a minute each: he is told to read each one before running it. Build and
run them here to check them, and remove any `target` directory before
you commit.

Besides that directory you edit only your one `.rs` file.

## Finish

As in `brief-lesson-data.md`, with your commit holding your `.rs` file and
your material directory.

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

