# How to write your lesson (stage "Data systems")

You are writing one lesson, with its interactive figures, for the
"Learn" app in this Rust repository. You work in your own git worktree.
Your prompt names the course's assignments file, your section in it,
your file, lesson id, figure prefix, base commit, build folder and
commit message.

Read completely, in this order, and follow exactly (all beside this
file):

1. `prompt-server-rules.md`: rules for this server. They override the
   briefs where they differ.
2. `brief-lesson-data.md`: the brief for every lesson of this stage
   (read to its last line).
3. Your course's assignments file: the part before section 1, then
   YOUR section only.

Touch no file but yours; the course's `mod.rs` already routes your
lesson and figures.

The bar is high: a masters-level lesson of 22 to 25 steps with about 10
questions (the README caps them at 10) and 3 or 4 interactive figures
that are real simulations with goals, each with unit tests; every
figure is followed by a question; never more than two text steps in a
row. Read `crates/learn-content/src/formats/skipping.rs` and
`crates/learn-content/src/dataflow/faults.rs` as models of depth,
voice and figure code. The learner has said the lessons so far are at
the level he wants: keep to it.

Every number in the text is one you calculated or ran, asserted in a
test where a figure produces it. A figure's own rates and sizes are
presented in its caption as the model's choices. State as fact only
what you looked up in a primary source of ONE named version; list at
hand-back what is from memory.
