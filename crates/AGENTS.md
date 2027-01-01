# The logic and the data

Each app has the same parts: `*-types` (plain data, shared with the screens),
`*-core` (the rules and the app's own SQLite file) and `*-commands` (the
commands by name). Money's are `types`, `core` and `storage`, and its
commands are in `app/server/src/commands.rs`. The table in `README.md` says
what every crate is.

## Where to change what

| To change | Edit |
|---|---|
| What Money works out | `core/src/<topic>.rs`; the entry points are in `core/src/service.rs` |
| What Money writes | `core/src/writes` |
| Money's tables | `storage/src`: a new `.sql` file at the **end** of `MIGRATIONS` in `lib.rs` |
| Move, Learn or Calendar's tables | the next version in that `*-core/src/lib.rs` |
| The shape of an answer | the `types` crate; give a new field `#[serde(default)]` so saved data still reads |
| Emails, pushes | `notify`; what they say is decided in `core` |
| A question to a model | `mistral` (the client), `ai` (suggestions), `core/src/ai` (the prompts) |

## A new command

- **Money**: a method in `core/src/service.rs`, a line in
  `app/server/src/commands.rs`, then the Mac app (`app/src-tauri/AGENTS.md`).
- **Move, Learn, Calendar**: the name in `*-commands/src/names.rs` and its
  arm in `*-commands/src/lib.rs`. The server and the Mac app read that list.
- For Claude to use it too: `app/server/src/mcp`.

## Rules

- Money is a `Decimal`, never a float, and is sent as text. Days are
  `YYYY-MM-DD` text.
- A migration that has shipped is never edited: add the next one.
- Secrets go through the `secrets` crate and never into a database, a log or
  an error's text.
- The rules have tests beside them (`*_tests.rs`, `tests.rs`), on an
  in-memory database: `core/src/writes/fixture.rs` has one ready.
