# Learn's courses

The lessons' text and figures are in `crates/learn-content`; here is what is
done outside the app. Nothing under `learn` is part of the workspace: each
lab and build is a crate by itself.

| To change | Go to |
|---|---|
| A lesson or its figures | `crates/learn-content/src/<course>`; read `crates/learn-content/README.md` first |
| Which courses there are, their hours | `crates/learn-content/src/map.rs` |
| Which lesson stands on which | `crates/learn-content/src/links.rs` |
| A lab's files | `labs/<name>` |
| A build's starter and its tests | `builds/<name>` |
| The solution that proves the tests can pass | `builds/.reference/<name>` |
| How a course is commissioned and written | `authoring/` |
| How Learn's screens look | `app/ui/src/learn`, and `app/ui/src/ds/AGENTS.md` |

- A build's tests and its reference change together: CI runs one against the
  other.
- A reference solution is never part of what the tutor's model is told.
- Facts in a lesson are checked before it ships (`authoring/brief-factcheck.md`).
