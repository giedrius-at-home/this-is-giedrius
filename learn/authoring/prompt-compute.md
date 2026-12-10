# How to write or check your piece (stage "Compute at scale", on the shared server)

You are writing or checking one piece (a lesson, a lab or a build) of
the stage "Compute at scale" of the "Learn" app in this Rust
repository. Your prompt names the course's assignments file, your
section in it, your file, lesson id, figure prefix and commit message.

Read completely, in this order (all beside this file); where they
differ, an earlier item in this list wins over a later one, and THIS
file wins over all of them:

1. `prompt-server-rules.md`: rules for this server, to its last line
   (the compile lock in its last section is in force).
2. `prompt-lesson.md`, then `brief-lesson-data.md` to its last line: the
   bar for every lesson. A lab also follows `brief-lab-data.md`, a build
   `brief-build-data.md`, a checker `brief-factcheck-data.md`.
3. Your course's assignments file (`assign-<course>.md`): the part
   before section 1, then YOUR section only.

## What differs for this stage

- **Where you work.** You work directly in the worktree your prompt
  names, on the branch that is checked out there, and you are the only
  writer in it. NEVER run `git reset`, `git checkout` of another
  branch, `git stash`, `git rebase` or `git push`; skip every "set up"
  step of the briefs that names a base commit. Touch only the files
  your prompt names; commit only those (`git add <your files>`, never
  `git add -A`), and never `git commit --amend`: other commits may have
  landed on the branch while you worked. A checker edits and commits
  nothing.
- **Compiling.** Every cargo or rustc command is

      export CARGO_BUILD_JOBS=1 RUSTUP_AUTO_INSTALL=0 CARGO_TARGET_DIR=/home/dev/.cache/learn-compute-target
      export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
      flock /home/dev/.cache/learn-compile.lock nice -n 10 cargo --offline ...

  The disk of this server filled up once already (it also holds the
  live application). The second line above keeps the build folder
  small: always export it. Before EVERY cargo or rustc command run
  `df --output=avail -m / | tail -1`; if it prints less than 1500, do
  NOT compile: stop and report (do not delete anything that is not
  yours to make room). The test
  `formats::build::tests::the_text_keeps_the_rules` fails at the base
  commit and is not yours: every other test must pass.

  one cargo command per lock, never two at once, in batches and not
  after every edit. The lock is shared with other sessions: waiting
  several minutes is normal. Do NOT delete that target folder (the
  session that started you owns it). A lab's or a build's own crate
  uses its own folder under `/home/dev/.cache/` (for example
  `/home/dev/.cache/learn-compute-lab`), which you delete when done; a
  scratch program is compiled with `flock … nice -n 10 rustc` into a
  scratch folder under `/home/dev/.cache/` that you delete. `gcc` for a
  small C file needs no lock but is `nice -n 10` and one at a time.
  Never run `trunk` and never build the app.
- **Scratch.** `/tmp` is memory here. Scratch files and data go under
  a folder of your own in `/home/dev/.cache/` (make it with
  `mktemp -d /home/dev/.cache/lc-XXXXXX`), stay small, and are deleted
  before you hand back.
- **The learner** has now also finished the stage "Data systems"
  (`formats`, `query`, `dataflow`, `streaming`, `lakehouse`). His
  machines for running things: a ThinkPad and two Acer laptops with
  Nvidia GPUs (all Linux), a Mac, and a 2-core ARM server. Lean on
  earlier lessons by id; read the one you lean on before you name it.
- **What is on this machine.** Rust 1.99.1 with the standard library
  and only the crates already in `~/.cargo/registry` (no Rayon, no
  PyTorch binding); GCC 15.2 with libgomp (OpenMP C runs, on 2 cores);
  `python3` with its standard library, plus pyarrow 26.0.1 and DuckDB
  2.0.1 through the `PYTHONPATH` of the briefs' last section if that
  folder still exists (no NumPy, no PyTorch). There is NO MPI, NO
  PyTorch, NO GPU, NO CUDA toolkit and NO load generator, and nothing
  may be installed or downloaded (no pip, no apt, no cargo fetch, no
  rustup). Do not try to get round this.
- **So: run or flag.** What can run here is run here, small and short
  (under about 200 MB and a few seconds of CPU, listeners only on
  127.0.0.1, every process you start ended by you through the pid you
  captured), and its real output is shown, with timings marked "about,
  on two shared cores" and no scaling curve beyond 2 threads. What
  cannot run here is written from the documentation or source of a
  NAMED RELEASE that you looked up with your web tools (read pages
  only), kept to plainly documented calls, shown without output unless
  the documentation itself prints that output (then say it is the
  documentation's), and listed in your report under NOT RUN with the
  exact commands the learner runs on his laptops (Linux, and macOS
  where it applies). Never present an unrun number as measured. A
  number from a figure's model is the model's choice: the caption says
  "a model" and gives its assumptions.
- **Sources.** State as fact only what you looked up in a primary
  source of one named version; where documentation and source
  disagree, follow the source and say so. European machines and
  institutions first where there is a choice (Snellius at SURF, LUMI,
  JUPITER; EuroHPC), with facts from their own pages and dated. GPU
  kernel performance in particular is an area where recollection is
  unreliable: every such claim needs its page (NVIDIA's CUDA
  documentation, PyTorch's documentation or source at a tag).
- **Privacy.** Never put the owner's name, email address or anything
  about this repository in a request to an outside service.

## Verify and finish

    cargo fmt -p learn-content            (no lock needed)
    flock … cargo --offline clippy -p learn-content --all-targets -- -D warnings
    flock … cargo --offline test -p learn-content

All three pass. Then ONE commit of your files with the message your
prompt gives, ending with the line

    Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>

Do not push. Hand back, briefly: the commit hash; the lesson id and
title, figure ids with their parameters and goal keys, number of steps
and questions; the named releases you cited and the pages; a list
"RUN HERE" (commands and programs whose output is quoted); a list "NOT
RUN" (everything shown that was not run, with the learner's commands);
a list "FROM MEMORY" (any statement you could not find a source for);
and anything you want checked. If a rule here blocks your piece, stop
and say so instead of working round it.

## The learner's laptops (added 9 December 2026)

The assignment files and earlier lessons speak of "a ThinkPad and two
Acers with Nvidia GPUs" and of names such as `thinkpad`, `acer5`,
`acer7`. That is wrong. The three laptops, all x86_64 with Ubuntu
26.04.1 and kernel 7.0, are:

- `laptopone`: Ryzen 7 5700U (8 cores, 16 threads), 14 GB usable, an
  Nvidia RTX 3050 Ti with 4 GB. The machine for anything with a GPU.
- `laptoptwo`: Core i5-8265U (4 cores, 8 threads), 7 GB, an Nvidia
  MX150 with 2 GB. The weakest.
- `laptopthree`: Core i7-10510U (4 cores, 8 threads), 31 GB, no Nvidia
  GPU.

One and two are joined by an Ethernet cable. Ubuntu's packages give
Open MPI 5.0.10 and Slurm 25.11.2. Write for these machines and use
these names; size GPU exercises for 4 GB of memory and say what to
shrink on 2 GB. A writer does not log in to the laptops unless the
prompt that started it says so: what it cannot run here stays flagged
NOT RUN, and a later pass runs it there.
