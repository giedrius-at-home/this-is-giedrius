# Finish a lesson from a draft (stage "Data systems")

A writer was stopped before finishing a lesson. Its draft is a single
file in another worktree; your prompt gives its path. You finish it in
YOUR worktree, on the base commit your prompt names.

Read completely, in this order, and follow exactly (all beside this
file):

1. `prompt-server-rules.md`: rules for this server, to its last line
   (the compile lock at the end is mandatory).
2. `brief-lesson-data.md`: the brief for every lesson of this stage.
3. Your course's assignments file: the part before section 1, then
   YOUR section only.

Then:

1. Reset your worktree to the base if the rules say so, and copy the
   draft file over your lesson's stub (`cp <draft path> <your file>`).
   Copy nothing else from that worktree. Commit it at once as work in
   progress.
2. Read the whole draft against the brief and your section. It was
   written before several things were learned; bring it up to them:
   the list of fact-check findings in `prompt-server-rules.md`, and the
   bar: 22 to 25 steps, about 10 questions (never more than 10), 3 or 4
   interactive figures that are real simulations with goals and unit
   tests, every figure followed by a question, never more than two text
   steps in a row, an ending "What you can do now" and a "Next: …" line
   that names the lesson that really follows in the course's `mod.rs`.
3. Make it compile and pass: `cargo fmt`, `cargo clippy -p
   learn-content --all-targets -- -D warnings`, `cargo test -p
   learn-content` (each through the lock). Finish what is unfinished;
   cut what cannot be finished well. Every number in the text must be
   computed or run by you and asserted in a test where a figure
   produces it; re-verify the draft's numbers, do not trust them.
4. The draft's author could not hand over what was looked up and what
   was from memory. So treat every stated fact as unverified: check the
   defaults, names, quotes and formulas against a primary source of ONE
   named version yourself (DuckDB 2.0.1 and pyarrow 26 can be RUN here
   through the PYTHONPATH the briefs give; Spark 4.3.0 and PostgreSQL
   19 from documentation and source), and list at hand-back what you
   verified, what you ran, and what remains from memory.
5. Squash to one commit with the message your prompt gives, delete
   your build folder, and report as the brief says.

Touch no file but your lesson's.
