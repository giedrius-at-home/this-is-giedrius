# Authoring briefs for Learn

How the lessons, labs and builds of Learn are written and checked. These
files were the working briefs of phase 3 (Data systems); they are here so
that a session on another machine can follow the same method.

- `prompt-lesson.md`, `prompt-finish-draft.md`: what a writer of one lesson reads first.
- `brief-lesson-data.md`, `brief-lab-data.md`, `brief-build-data.md`: the bar for a lesson, a lab and a build.
- `brief-factcheck-data.md`: how a finished piece is checked by someone who did not write it.
- `assign-*.md`: the outline of one course, section by section. A new course gets one before any lesson is written.
- `prompt-server-rules.md`: rules for the small shared development server. Its compile lock, its two cores and its paths apply ONLY there. Everywhere else, keep what is about honesty and scope: quote only output you ran, say what was not run, touch only your files, one Rust toolchain (the repository's).

Where a brief gives a path under a scratchpad or `/home/dev/.cache`, read "this folder" or a scratch folder of your own.

The method, per piece: a writer writes it (one file, one commit); the merged
file is compared with the writer's report; a checker who did not write it
checks every statement against the named release's source or documentation
and recomputes every number; the corrections are applied and tested
(`cargo fmt`, `cargo clippy -p learn-content --all-targets -- -D warnings`,
`cargo test -p learn-content`). Labs and builds are checked by doing them as
a learner without opening the reference.
