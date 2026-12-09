# Brief for writing one lab of Learn (phase 2: the rest of Foundation)

You are writing ONE lab for "Learn", a brilliant.org-style learning app
inside a Rust repository. A lab is a lesson done at a terminal, on the
learner's own machines: he predicts, runs, and explains what he sees.

First read `brief-lesson.md`, which lies beside this file: the learner,
the set-up check, the text rules, the safety limits on this machine, the
verification and the hand-over all apply to you unchanged. This file
says only where a lab differs from a lesson.

## Read first

After the list in `brief-lesson.md`:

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

As in `brief-lesson.md`, with your commit holding your `.rs` file and
your material directory.
