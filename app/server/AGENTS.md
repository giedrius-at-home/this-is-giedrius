# The server

The commands, the built screens and the background work, for the phone and
the browser. Setting a machine up: `README.md` here.

| To change | Edit |
|---|---|
| Money's commands | `src/commands.rs` (shared with the development server) |
| Commands only the server can answer (banks, email, push) | `src/main.rs` |
| Move, Learn, Calendar commands | `crates/*-commands`; the files here pass them on |
| What Claude can read | `src/mcp/tools.rs` |
| What Claude can change | `src/mcp/writes.rs` |
| Signing in, who may call | `src/auth.rs`, `src/access.rs` |
| How it is installed and goes live | `deploy/`, `.github/workflows/deploy.yml` |

- It goes live by itself after a push to `main` passes CI. Do not deploy by
  hand unless the owner asks.
- A tool that changes something says so in its description, and changes only
  what it was asked to.
- The server never listens on a public address and never logs a secret.
