# Working on This is Giedrius

What the app is: `README.md`. This file says where to work and how. Each big
folder has its own `AGENTS.md` with the details; read it before changing
anything there. These files are for any agent: keep them in `AGENTS.md`,
with nothing in them or beside them for one tool only.

## Where to change what

| To change | Go to | Guide |
|---|---|---|
| How anything looks, in every app | `app/ui/src/ds`, `app/ui/styles` | `app/ui/src/ds/AGENTS.md` |
| A screen: what it shows, its words | `app/ui/src` | `app/ui/AGENTS.md` |
| A figure, a rule, what is saved | `crates` | `crates/AGENTS.md` |
| The server, Claude's tools (MCP), deploys | `app/server` | `app/server/AGENTS.md` |
| The Mac app | `app/src-tauri` | `app/src-tauri/AGENTS.md` |
| A course, a lab, a build | `crates/learn-content`, `learn` | `learn/AGENTS.md` |

## Rules for everything

- The repository is public: no real figures, names of accounts, keys or
  tokens in code, tests, docs or commits. Tests use invented data.
- Try things on a copy of the data, never on the real files: the development
  server writes too (`app/ui/AGENTS.md` has the command).
- Work on a branch. What reaches `main` and passes CI goes live by itself:
  the server is deployed and the Mac app is released.
- A change that makes a line in `README.md` or an `AGENTS.md` untrue changes
  that line too.

## Before a commit

```bash
cargo fmt --all --check
cargo clippy --locked -p <crate> --all-targets -- -D warnings
cargo test --locked -p <crate>
# For app/ui, instead:
cargo clippy --locked -p this-is-giedrius-ui --target wasm32-unknown-unknown -- -D warnings
cargo test --locked -p this-is-giedrius-ui --bins
```

The full list CI runs is in `.github/workflows/ci.yml`.
