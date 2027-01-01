# The server

The app's commands, the built UI and the background work (bank sync, the
20:00 email, AI suggestions, forecasts) as one program on an always-on Linux
machine, so the phone can open the app in a browser and syncs run with the
laptop closed. Design: `docs/superpowers/specs/2026-11-24-cloud-hosting-design.md`.

It listens only on the Tailscale address, never on the public internet,
and every request needs the server token (a header from the Mac app, or the
cookie the login page sets on the phone).

## Oracle VM, once

1. **Instance** (Compute → Instances → Create): image Canonical Ubuntu 24.04
   (aarch64), shape `VM.Standard.A1.Flex` with 2 OCPU and 12 GB, boot
   volume 50 GB. Networking: the default new VCN with a public subnet and a
   public IPv4 address (Tailscale needs outbound internet). Paste your SSH
   public key (`~/.ssh/id_ed25519.pub`). "Out of host capacity" means try
   again later or another availability domain.
2. **SSH once over the public address**, `ssh ubuntu@<public ip>`, and:
   ```bash
   sudo apt-get update && sudo apt-get -y upgrade && sudo apt-get -y install unattended-upgrades
   curl -fsSL https://tailscale.com/install.sh | sh
   sudo tailscale up --ssh --hostname finance
   ```
   Approve the machine in the Tailscale admin page that link opens.
3. **Close the public door.** Networking → the VCN → its security list:
   delete the ingress rule for port 22. From now on `ssh ubuntu@finance`
   goes over Tailscale. (Tailscale itself needs no inbound rule.)
4. **Install the service**: copy `app/server/deploy/` to the VM and run
   `sudo ./setup.sh`. It prints the server's address and makes a token in
   `/var/lib/this-is-giedrius/secrets/server-token`.
5. **Push the build** from the Mac (Docker via `colima start`, and `trunk`):
   `app/server/deploy/push.sh ubuntu@finance`. Run it again after each change.

Until the move (step 5 of the design), the server runs against a **copy** of
the ledger and no bank secrets: syncs report `missing_config`.

## Layout on the VM

| Path | What |
|---|---|
| `/opt/this-is-giedrius/this-is-giedrius-server`, `/opt/this-is-giedrius/ui/` | The program and the built UI |
| `/var/lib/this-is-giedrius/this-is-giedrius/finance.sqlite3` | The ledger; `backups/` next to it |
| `/var/lib/this-is-giedrius/this-is-giedrius/move.sqlite3`, `move-photos/` | Move's data and pictures (made on first start) |
| `/var/lib/this-is-giedrius/this-is-giedrius/learn.sqlite3` | Learn's progress: lessons reached, answers, review dates, builds (made on first start) |
| `/var/lib/this-is-giedrius/this-is-giedrius/calendar.sqlite3` | Calendar's calendars, roles and entries, synced from Google every five minutes (made on first start; `CALENDAR_DB` moves it) |
| `/var/lib/this-is-giedrius/this-is-giedrius/food-tables/` | The RIVM's food tables for Move, when the owner has fetched them (below) |
| `/var/lib/this-is-giedrius/secrets/` | `server-token`, later the bank and mail secrets, and Google's `google-client-id`, `google-client-secret` and `google-refresh-token` (0600; the last is written by the sign-in) |
| `/etc/this-is-giedrius-server.env` | `FINANCE_LISTEN=<tailnet ip>:8443` |

`calendar.sqlite3` moves together with the ledger file: Money's events name its entries by row id, so a new or older calendar file beside the ledger breaks their links.

Logs: `journalctl -u this-is-giedrius-server`.

Forecasts use TimesFM when its two files (`config.json`, `model.safetensors`,
1.3 GB) are in `/var/lib/this-is-giedrius/this-is-giedrius/models/timesfm-3.0/`, owned by
`this-is-giedrius`; restart after copying them. Without them, simple forecasts.

## Running it locally

```bash
FINANCE_LISTEN=127.0.0.1:18443 FINANCE_UI_DIST=app/ui/dist \
FINANCE_SECRETS_DIR=/path/to/scratch/secrets FINANCE_DB=/path/to/copy.sqlite3 \
cargo run -p this-is-giedrius-server
```

`FINANCE_SECRETS_DIR` needs a `server-token` (`openssl rand -hex 32`). Never
point a local run at the real secrets folder: it would sync the real banks
against the copy.

## The Mac app as a window onto the server

Put the server's address in `~/Library/Application Support/this-is-giedrius/server-url`
(one line, e.g. `http://100.83.10.51:8443`) and the server token in
`…/this-is-giedrius/secrets/server-token` (0600), then restart the app. Every command
except updates now goes to the server, and the app stops its own bank sync,
email, suggestions and forecasts. Plain `http://` is accepted only for a
Tailscale address; anything else must be `https://`. Delete `server-url`
and restart to return to the local ledger (the two do not merge).

Not yet in server mode: screens do not reload by themselves after a sync
on the server (use the refresh button), and alerts are not shown.

## The phone

Open the server's `https://` address in Chrome, sign in with the token once,
then menu → "Install app" (the UI ships a web app manifest and icons).

Notifications: in the installed app, Settings → Notifications → Phone notifications
→ "Turn on for this device" (on iPhone, Share → Add to Home Screen first;
iOS 16.4 or later). Budget and goal alerts then arrive as they happen, and on
a day that went over, the overspend summary at the email hour. The server
signs pushes with a VAPID key it makes on first start and keeps in the
secret store as `web-push-vapid-key`; deleting that file makes every phone
subscribe again. It sends only to Apple, Google, Mozilla and Microsoft push
services, outbound over HTTPS.

Gisel's daily brief: save the Mistral key in Settings → Keys (it is
stored as `mistral-api-key` in the secret store), then turn the brief on in
Settings → Notifications → Daily voice brief; "Make today's brief now" tries it
at once. The audio is kept in the ledger for two weeks and served to the
signed-in app at `/brief/audio/<date>.mp3`. The server calls
`api.mistral.ai` outbound over HTTPS.

## Claude: asking questions about all of it

`POST /mcp` is an MCP server (the protocol AI assistants use to read other
systems): 93 tools over Money, Move, Learn and Calendar, to read and to
change. The commands it may ask are two fixed lists: `READS` in
`src/mcp/tools.rs` and `WRITES` in `src/mcp/writes.rs`. Through the writes
Claude saves what the screens save: budget plans, spending groups, planned
payments, bills, wishes and events, categories and review decisions, a
month's closure, account roles, amounts to keep; a linked bank's new
transactions (a sync); food, gym sessions, measurements, scans and
Move's plan; answers, progress and builds in Learn. Each write tool's
arguments are those of its command, with a JSON Schema made from the same
Rust types (`schemars`, the `schema` feature of the types crates), and the
tools that change something are marked so for the client (`readOnlyHint`,
`destructiveHint` on deletes). Nothing can be sent through it (a sync
that brings new transactions wakes the assistant, as the app's own does), and secrets, sign-ins, where messages go, the settings
screen, imports and progress pictures are out of reach. What
Claude reads to answer is sent to Anthropic. Each call is logged by the
tool's name, never with what was asked or answered.

**Claude Code** (on a computer with Tailscale, or on this server): Settings →
Connections → Claude → "Make a token", and run the command it shows, once:

```bash
claude mcp add --transport http --scope user giedrius http://<tailnet ip>:8443/mcp --header "Authorization: Bearer <mcp-token>"
```

The token (`mcp-token` in the secret store) opens `/mcp` and nothing else,
and the server token is refused there. "Stop access" deletes it.

**claude.ai and the phone** reach the server from Anthropic's side, so they
need a public address and a sign-in, which Cloudflare Access gives (Managed
OAuth). Use an Access application of its own, not the app's: a connector
signed in to the app's would hold a login to everything, writes included.

1. Tunnel: add the public hostname `mcp.giedriusathome.com` →
   `http://<tailnet ip>:8443`.
2. Zero Trust → Access controls → Applications: a new self-hosted
   application for `mcp.giedriusathome.com`, with the same policy as the app
   (only the owner's email). Under Advanced settings turn on Managed OAuth
   and allow the redirect address `https://claude.ai/api/mcp/auth_callback`.
3. Put its AUD tag in `/etc/this-is-giedrius-access.env` as
   `FINANCE_ACCESS_MCP_AUD=<AUD tag>` and restart the server.
4. claude.ai → Settings → Connectors → Add custom connector:
   `https://mcp.giedriusathome.com/mcp`, and sign in.

A login to that application opens `/mcp` only, whichever path is asked for.
This second way has not been tried against Cloudflare yet.

## Move

Move is part of the same server and build; nothing else is installed.

**One address, one login (the owner's choice):** `giedriusathome.com`
is the front door. Add it to the tunnel as a public hostname
(→ `http://<tailnet ip>:8443`) and to the Access application that
protects money. It opens the home screen, and Money and Move both open
inside it (`giedriusathome.com/#money`, `/#move`), so the one Access login
covers everything. Notifications link to those addresses. Phone
notifications belong to an address: turn them on again in the app
installed from `giedriusathome.com`, and remove the old installed app.

`giedriusathome.com` is the only address in the tunnel and in the Access
application; `money.giedriusathome.com` was removed on 2026-12-05. The app
would still open Money or Move directly on a hostname that starts with
`money.` or `move.`, but each extra hostname asks for its own Access
sign-in, and all must be in the same Access application: the server knows
one AUD only.

Calendar's Google sign-in returns to `giedriusathome.com/google/callback`,
so it works only through that Access address (README, Calendar). `/privacy`
there is the privacy page given to Google.

### The phone's health app

The watch's data arrives at `POST /move/health-hook` (16 MB at most) from
the HC Webhook app on the phone. That route is the one way in without the
login: it accepts only `Authorization: Bearer <health-hook-token>`, a token
of its own (`health-hook-token` in the secret store, made in Move → Plan &
watch, shown once) that opens nothing else; the server token is refused
there. A wrong token waits a second and is logged without the token.

The phone must be able to reach it:

- **Tailscale on the phone**: use `http://<tailnet ip>:8443/move/health-hook`.
  Nothing to change in Cloudflare.
- **Through `giedriusathome.com`**: Cloudflare Access stops the app before
  the server sees it. Add a second Access application for the path
  `giedriusathome.com/move/health-hook` with one policy, action Bypass,
  include Everyone. Only that path is let through, and the server still
  asks for the token.

### The Dutch food tables

Move takes what a food holds from the Dutch food composition table
(NEVO-online) and what a piece, a slice or a glass weighs from
Portie-online, both from the RIVM. They are not part of the program:
the RIVM's conditions are agreed by whoever downloads the files, so the
owner fetches them, once and again when the RIVM brings out a new
version. Read the conditions the scripts name first.

```bash
app/server/deploy/fetch-nevo.sh --i-agree food-tables
```

```bash
app/server/deploy/fetch-portie.sh food-tables
```

```bash
sudo install -d -o this-is-giedrius -g this-is-giedrius -m 0700 /var/lib/this-is-giedrius/this-is-giedrius/food-tables
```

```bash
sudo install -o this-is-giedrius -g this-is-giedrius -m 0600 food-tables/* /var/lib/this-is-giedrius/this-is-giedrius/food-tables/
```

The folder then holds one `NEVO*.csv`, a `portie-maten-NN.csv` per food
group and `portie-version.txt`. The server reads it at start and within
two minutes of a file changing (`journalctl` says "food tables read"),
keeps the figures as they are, and names both sources at the foot of the
food page. Keep the files out of git. Without the folder Move works as
before, with packs from Open Food Facts only.

## Backups

The server holds the ledger; the Mac keeps copies. `app/server/deploy/pull-backup.sh ubuntu@<tailnet host>`
fetches a consistent copy into `~/Library/Application Support/this-is-giedrius/server-backups/`
(integrity-checked, last 14 kept). To go back to the Mac: quit the app, put a
copy at `this-is-giedrius/finance.sqlite3`, move `secrets/on-server/*` back into
`secrets/`, delete `server-url`, and stop the server so only one side syncs.

## A server set up before the rename

A server set up while this was the finance repository has the old names
(the `finance` user, `/opt/finance`, `/var/lib/finance`,
`finance-server.service`, `finance-deploy`). It keeps working: the deploy
falls back to the old deploy command (`go-live.sh`). To move it to the names
above, run once as root, after this version is deployed:

```sh
sudo /home/dev/this-is-giedrius/app/server/deploy/rename-from-finance.sh
```

It stops the server for a few seconds, renames the user and group, moves
`/var/lib` (the ledger and secrets go along untouched), `/opt` and the env
files, installs the new unit and deploy command, and starts it again. It
can be run again after a failure. The environment variables keep their
`FINANCE_` names, the ledger stays `finance.sqlite3`, and the login cookie
stays `finance_session`.

The data folder inside (`Finance`, and `~/Library/Application
Support/Finance` on the Mac) renames itself to `this-is-giedrius` the first
time the new build starts, and leaves a link at the old name so an older
build still finds the same data.

## Development and CI on the server

The `dev` user (no sudo) holds the checkout (`~/this-is-giedrius`), the Rust
toolchain, Trunk and `cargo-deny`, and runs the repository's GitHub Actions
runner (`~/actions-runner`, labels `self-hosted, Linux, ARM64`), so CI uses
no Actions minutes. `dev` cannot read `/var/lib/this-is-giedrius`. Its one root
command is `/usr/local/sbin/this-is-giedrius-deploy`, which installs the build staged
in `~/deploy` (`stage.sh` puts it there), restarts the service and puts the
previous build back if the new one does not stay up.

Every push to `main` that passes CI is deployed by the Deploy workflow
(`.github/workflows/deploy.yml`: built in the runner's workspace, never for
pull requests), side by side with the macOS release. `app/server/deploy/deploy-here.sh` does the same by hand from
`~/this-is-giedrius`. After changing `this-is-giedrius-deploy`, reinstall it as root:
`sudo install -o root -g root -m 0755 app/server/deploy/this-is-giedrius-deploy /usr/local/sbin/`. Deployed code still runs with the ledger, so the
separation guards against accidents, not against what gets merged.

## The phone: Cloudflare Access instead of the token

Behind the tunnel (`cloudflared`, public hostname → `http://<tailnet ip>:8443`,
an Access application allowing only the owner's email) the server trusts
the Access login and shows no token page. `/etc/this-is-giedrius-access.env`:

```
FINANCE_ACCESS_TEAM=<name>.cloudflareaccess.com
FINANCE_ACCESS_AUD=<the application's AUD tag>
FINANCE_ACCESS_EMAIL=<the owner's email>
```

Each request's `Cf-Access-Jwt-Assertion` must verify against the team's
keys, be for that AUD, in date, and name that email; otherwise 403. Without
the file, tunnel requests are refused. The token stays for the Mac app and
for browsers on the tailnet. Refusals are logged with their reason.
