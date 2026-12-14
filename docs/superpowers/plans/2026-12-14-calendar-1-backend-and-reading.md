# Calendar, part 1: the backend, the Google connection, reading, Settings

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The server reads the owner's Google calendars every five minutes into a calendar backend of its own, and Settings → General shows the connection, each calendar's role and what is coming up.

**Architecture:** Three new crates on Move's pattern. `calendar-types` holds the shared types. `calendar-core` owns `calendar.sqlite3` and is pure storage and rules, with no network. `calendar-commands` holds the Google client, the sync and the command dispatcher shared by the server, the devserver and the desktop app. Each sync reads a fixed window of every read calendar in full and replaces what is stored for that window; there are no sync tokens.

**Tech Stack:** Rust 2024, rusqlite, jiff, reqwest (blocking, rustls), Leptos for the panel.

**Spec:** `docs/superpowers/specs/2026-12-14-calendar-design.md`. This plan is pull request 1 of its four. Money, Move, the feedback and writing to Google are not touched here; their plans follow, one per pull request.

## Global Constraints

- Stored per entry: title, times, location. Never the description or the guest list.
- The calendar backend knows nothing about money or the gym.
- Only the server syncs. The devserver and the desktop app in local mode answer the reading commands from their own (empty) file and refuse the rest with "This needs the server."
- Secrets (client id, client secret, refresh token) live in `crates/secrets`, never in SQLite and never in a command's answer.
- `reqwest = { version = "0.13.5", default-features = false, features = ["blocking", "json", "rustls"] }`, as the other clients.
- Every command is answered by the server, the devserver and the desktop app; the desktop app's permissions come from a `names.rs` that `app/src-tauri/build.rs` includes.
- Poll every five minutes.
- A failed or partial read changes nothing that is stored.
- UI copy: no sentences joined by " · ", one value per field, as the Events and Wishes rows.
- Build load on the dev server: one `cargo` build or test at a time.
- Google's endpoints and parameters below are to be checked against Google's current documentation before they are coded.

## Review Focus

1. Google answers a page, then the network fails on the next page: nothing stored is marked removed, and the status shows the error.
2. The sign-in was revoked at Google (`invalid_grant`): entries stay, the status reads "Sign in again", the loop keeps running without spamming the log.
3. An all-day entry "22 Dec to 10 Jan" (Google's end date 11 Jan, exclusive) is stored with last day 10 Jan; a timed entry 23:00 to 01:00 has first day and last day one apart.
4. The callback arrives with a wrong or old `state`, or with `error=access_denied`: no token is stored and the page says so.
5. A calendar's role is set to Not read, or the calendar disappears from the account: its entries are marked removed, and come back unremoved with the same ids when the role is set back.

---

## File Structure

| Path | Responsibility |
|---|---|
| `crates/calendar-types/src/lib.rs` | `Entry`, `Origin`, `Role`, `CalendarInfo`, `Status`, `ClientDraft` |
| `crates/calendar-core/src/lib.rs` | `Service`: open and migrate `calendar.sqlite3`, settings, calendars and roles |
| `crates/calendar-core/src/schema.sql` | The tables |
| `crates/calendar-core/src/entries.rs` | Storing a read window, and the reading queries |
| `crates/calendar-core/src/tests.rs` | Tests of the above |
| `crates/calendar-commands/src/names.rs` | Command names, included by `build.rs` |
| `crates/calendar-commands/src/google.rs` | Google's answers parsed into `calendar-types`; the HTTP calls |
| `crates/calendar-commands/src/oauth.rs` | The sign-in address, the `state` values, code and refresh exchange |
| `crates/calendar-commands/src/lib.rs` | `Parts`, `run`, `sync` |
| `crates/calendar-commands/src/fixtures/*.json` | Recorded Google answers (made up, same shape) |
| `crates/secrets/src/lib.rs` | Three new items |
| `app/server/src/main.rs`, `app/server/src/lib.rs` | Open the service, `/google/callback`, the loop, the dispatch |
| `app/devserver/src/main.rs` | Dispatch of the reading commands |
| `app/src-tauri/src/calendar.rs`, `main.rs`, `build.rs` | Local mode and the capability |
| `app/ui/src/pages/manage/calendar.rs`, `settings.rs` | The panel |
| `README.md`, `app/server/README.md` | The crates, the file, the Google Cloud steps |

---

### Task 1: The types and the store

**Files:**
- Create: `crates/calendar-types/{Cargo.toml,src/lib.rs}`, `crates/calendar-core/{Cargo.toml,src/lib.rs,src/schema.sql,src/entries.rs,src/tests.rs}`
- Modify: `Cargo.toml` (members and `[workspace.dependencies]`: `calendar-types`, `calendar-core`)

**Interfaces — Produces** (all in `calendar-types`, `Serialize + Deserialize + Clone + Debug + PartialEq`):

```rust
pub enum Origin { Google, App }                 // snake_case
pub enum Role { Events, Details, NotRead }      // snake_case
pub struct Entry {
    pub id: String,                  // the backend's own, stable across syncs
    pub calendar_id: String,         // Google's calendar id; "" for Origin::App with no calendar
    pub google_id: Option<String>,
    pub title: String,               // "(No title)" when Google sends none
    pub location: String,            // "" when none
    pub all_day: bool,
    pub first_day: String,           // YYYY-MM-DD
    pub last_day: String,            // YYYY-MM-DD, inclusive
    pub starts_at: Option<String>,   // RFC 3339 with offset; None when all_day
    pub ends_at: Option<String>,
    pub repeating: bool,
    pub origin: Origin,
    pub plain: bool,
    pub removed: bool,
}
pub struct CalendarInfo { pub id: String, pub name: String, pub primary: bool, pub owned: bool, pub role: Role }
/// What one read of one calendar returned, before it has ids of its own.
pub struct Read { pub google_id: String, pub title: String, pub location: String, pub all_day: bool,
                  pub first_day: String, pub last_day: String, pub starts_at: Option<String>,
                  pub ends_at: Option<String>, pub repeating: bool }
```

`calendar-core`:

```rust
pub type Res<T> = Result<T, String>;
impl Service {
    pub fn open(path: &Path) -> Res<Self>;                       // PRAGMA user_version, as move-core
    pub fn calendars(&self) -> Res<Vec<CalendarInfo>>;
    /// Keeps the role of a known calendar; a new one gets `default_role`.
    /// A calendar not in `seen` is dropped and its entries marked removed.
    pub fn set_calendars(&self, seen: &[(String, String, bool, bool)]) -> Res<()>; // id, name, primary, owned
    pub fn set_role(&self, calendar_id: &str, role: Role) -> Res<()>;             // NotRead marks its entries removed
    /// Replace what is stored for `calendar_id` between `from` and `to` (days, inclusive):
    /// known google ids are updated in place and unremoved, new ones get an id,
    /// stored ones overlapping the window and absent from `read` are marked removed.
    pub fn store_window(&self, calendar_id: &str, from: &str, to: &str, read: &[Read]) -> Res<()>;
    pub fn entries_between(&self, from: &str, to: &str) -> Res<Vec<Entry>>;       // not removed, overlapping, by first_day then starts_at
    pub fn entries_on(&self, day: &str) -> Res<Vec<Entry>>;
    /// As `entries_between`, with the removed ones too: how Money's reconcile
    /// (part 2) sees a deletion. This stands in for the design's "what changed
    /// since a given point": the reconcile compares the whole window each time.
    pub fn entries_with_removed(&self, from: &str, to: &str) -> Res<Vec<Entry>>;
    pub fn setting(&self, key: &str) -> Res<Option<String>>;
    pub fn set_setting(&self, key: &str, value: &str) -> Res<()>;
}
pub fn default_role(primary: bool, owned: bool) -> Role;   // primary → Details; owned and not primary → Events; else NotRead
```

Ids are made the way `move-core` makes its ids. `store_window` runs in one transaction. `plain` is never changed by `store_window`.

- [ ] **Step 1: Write the failing tests** in `crates/calendar-core/src/tests.rs`, each on `Service::open` of a temp file:

```rust
#[test] fn default_roles() {
    assert_eq!(default_role(true, true), Role::Details);
    assert_eq!(default_role(false, true), Role::Events);
    assert_eq!(default_role(false, false), Role::NotRead);
}
#[test] fn a_window_is_stored_and_read_back() {
    // store "In Lithuania" all-day 2026-12-22..2027-01-10 and "Dinner" timed on 2026-12-13
    // entries_between("2026-12-01","2026-12-31") → [Dinner, In Lithuania]; entries_on("2027-01-10") → [In Lithuania]
    // entries_on("2027-01-11") → []
}
#[test] fn the_same_google_id_keeps_its_id_and_takes_the_new_title_and_days() { /* store twice, id equal, title and first_day changed */ }
#[test] fn an_entry_missing_from_the_next_read_is_removed() { /* second read without it → not in entries_between; in entries_with_removed with removed == true */ }
#[test] fn an_entry_outside_the_window_is_left_alone() { /* stored 2026-11-05; window from 2026-12-01 with empty read → still returned for November */ }
#[test] fn a_removed_entry_that_returns_keeps_its_id_and_plain() { /* remove, set plain by SQL, read again → same id, plain true, removed false */ }
#[test] fn not_read_removes_and_reading_again_restores_the_ids() { /* set_role NotRead → empty; set_role Events + store_window → same ids */ }
#[test] fn a_vanished_calendar_takes_its_entries() { /* set_calendars without it → entries removed, calendars() lacks it */ }
#[test] fn a_known_calendar_keeps_its_role() { /* set_role Details, set_calendars again → Details */ }
```

- [ ] **Step 2: Run** `cargo test -p calendar-core`. Expected: does not compile (no `Service`).
- [ ] **Step 3: Implement** the types, `schema.sql` (tables `calendars`, `entries` with a unique index on `(calendar_id, google_id)`, `settings`) and the functions above.
- [ ] **Step 4: Run** `cargo test -p calendar-core`. Expected: 9 passed.
- [ ] **Step 5: Commit** `Calendar: the backend's types and store`.

---

### Task 2: Google's answers, parsed

**Files:**
- Create: `crates/calendar-commands/{Cargo.toml,src/lib.rs,src/google.rs,src/fixtures/calendar_list.json,src/fixtures/events_page.json}`
- Modify: `Cargo.toml` (member and `calendar-commands` dependency)

**Interfaces — Produces** (`calendar_commands::google`):

```rust
pub struct ListedCalendar { pub id: String, pub name: String, pub primary: bool, pub owned: bool }
pub struct Page { pub read: Vec<Read>, pub next: Option<String> }
pub fn parse_calendars(json: &str) -> Result<Vec<ListedCalendar>, String>;
pub fn parse_events(json: &str) -> Result<Page, String>;
```

Rules: `owned` is `accessRole == "owner"`. An event with `status == "cancelled"` is left out. All-day: `start.date`/`end.date`, last day is `end.date` minus one day. Timed: `first_day`/`last_day` are the date parts of `start.dateTime`/`end.dateTime` as written (their own offset); when a timed entry ends at exactly 00:00 on a later day, its last day is the day before. `repeating` is `recurringEventId` present. `description` and `attendees` are not read into anything. The fixtures are made-up data in Google's shape: one of each case below, and a `description` and `attendees` on one of them.

- [ ] **Step 1: Write the failing tests** in `google.rs`:

```rust
#[test] fn calendars() { /* 3 listed: primary owner; non-primary owner; reader → (primary, owned) = (true,true),(false,true),(false,false) */ }
#[test] fn an_all_day_entry_ends_the_day_before_googles_end() { /* 2026-12-22 / 2027-01-11 → last_day "2027-01-10", all_day, starts_at None */ }
#[test] fn a_timed_entry_keeps_its_offset() { /* "2026-12-13T20:00:00+01:00".."23:00" → first=last="2026-12-13", starts_at as written */ }
#[test] fn over_midnight_is_two_days_and_to_midnight_is_one() { /* 23:00→01:00 = 13th..14th; 20:00→00:00 = 13th..13th */ }
#[test] fn cancelled_is_left_out_and_an_occurrence_repeats() {}
#[test] fn no_title_and_no_location() { /* title "(No title)", location "" */ }
#[test] fn the_next_page() { /* nextPageToken "abc" → next Some("abc"); absent → None */ }
#[test] fn not_json_is_an_error() {}
```

- [ ] **Step 2: Run** `cargo test -p calendar-commands google`. Expected: does not compile.
- [ ] **Step 3: Implement** with serde structs private to `google.rs`.
- [ ] **Step 4: Run** it again. Expected: 8 passed.
- [ ] **Step 5: Commit** `Calendar: Google's answers read into entries`.

---

### Task 3: The sign-in

**Files:**
- Create: `crates/calendar-commands/src/oauth.rs`
- Modify: `crates/secrets/src/lib.rs` (items `GoogleClientId` → `google-client-id`, `GoogleClientSecret` → `google-client-secret`, `GoogleRefreshToken` → `google-refresh-token`)

**Interfaces — Produces:**

```rust
pub const SCOPES: &str = "https://www.googleapis.com/auth/calendar.events https://www.googleapis.com/auth/calendar.calendarlist.readonly";
pub const CALLBACK: &str = "/google/callback";
pub const STATE_LIVES: Duration = Duration::from_secs(600);
pub struct States(Mutex<Vec<(String, Instant)>>);
impl States { pub fn new() -> Self; pub fn issue(&self) -> String; pub fn take(&self, state: &str) -> bool; } // once only, not after STATE_LIVES
pub fn sign_in_url(client_id: &str, address: &str, state: &str) -> String;
pub fn redirect(address: &str) -> String;                  // address without trailing slash + CALLBACK
pub enum TokenError { SignInAgain, Other(String) }         // invalid_grant → SignInAgain
pub fn parse_token(status: u16, json: &str) -> Result<(String, Option<String>), TokenError>; // access, refresh
pub fn exchange_code(http: &Client, id: &str, secret: &str, address: &str, code: &str) -> Result<(String, Option<String>), TokenError>;
pub fn refresh(http: &Client, id: &str, secret: &str, refresh_token: &str) -> Result<String, TokenError>;
```

`sign_in_url` is `https://accounts.google.com/o/oauth2/v2/auth` with `response_type=code`, `access_type=offline`, `prompt=consent`, `scope=SCOPES`, `redirect_uri`, `client_id`, `state`, every value percent-encoded. Tokens are exchanged at `https://oauth2.googleapis.com/token`. The write scope is asked for now so that the owner signs in once for all four parts; nothing in this part writes. The state is 32 random bytes in hex, from the same source the server's Web Push key uses.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn the_sign_in_address() { /* contains access_type=offline, prompt=consent, redirect_uri=https%3A%2F%2Fexample.test%2Fgoogle%2Fcallback, state=xyz */ }
#[test] fn a_trailing_slash_on_the_address_is_dropped() { assert_eq!(redirect("https://example.test/"), "https://example.test/google/callback"); }
#[test] fn a_state_is_taken_once() { /* issue → take true → take false; take("other") false */ }
#[test] fn tokens() { /* 200 {"access_token":"a","refresh_token":"r"} → ("a",Some("r")); 200 without refresh → None */ }
#[test] fn invalid_grant_means_sign_in_again() { /* 400 {"error":"invalid_grant"} → SignInAgain; 500 "oops" → Other */ }
```
and in `crates/secrets`: the three items round-trip through `set_in`/`get_in` like the existing item test.

- [ ] **Step 2: Run** `cargo test -p calendar-commands oauth` and `cargo test -p this-is-giedrius-secrets`. Expected: do not compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** both. Expected: pass.
- [ ] **Step 5: Commit** `Calendar: the Google sign-in`.

---

### Task 4: The sync and the commands

**Files:**
- Create: `crates/calendar-commands/src/names.rs`
- Modify: `crates/calendar-commands/src/lib.rs`, `crates/calendar-commands/src/google.rs`, `crates/calendar-types/src/lib.rs`

**Interfaces — Produces:**

```rust
// names.rs: plain constants, no inner doc comments
pub const PLAIN: [&str; 2] = ["calendar_status", "calendar_entries"];
pub const SERVER_ONLY: [&str; 5] = ["calendar_save_client", "calendar_connect", "calendar_set_role", "calendar_sync_now", "calendar_disconnect"];

// calendar-types
pub struct Status {
    pub client_saved: bool, pub connected: bool, pub address: String,
    pub last_sync: Option<String>,           // RFC 3339
    pub error: String,                       // "" when the last sync went well; "Sign in again" on SignInAgain
    pub calendars: Vec<CalendarInfo>,
    pub coming_up: Vec<Entry>,               // the next 10 from today, not removed
}
pub struct ClientDraft { pub client_id: String, pub client_secret: String, pub address: String }

// calendar-commands
pub const SYNC_EVERY: Duration = Duration::from_secs(300);
pub const AHEAD_DAYS: i64 = 366;
pub const NEEDS_SERVER: &str = "This needs the server.";
pub fn is_calendar(cmd: &str) -> bool;
pub fn db_path() -> Result<PathBuf, String>;                  // CALENDAR_DB, else calendar.sqlite3 beside Move's file
pub fn window(today: jiff::civil::Date) -> (String, String);  // first of today's month .. today + AHEAD_DAYS
pub fn run(service: &Service, cmd: &str, args: Value, today: &str) -> Option<Result<Value, String>>; // PLAIN only
pub trait Google { fn calendars(&self) -> Result<Vec<ListedCalendar>, String>;
                   fn events(&self, calendar_id: &str, from: &str, to: &str) -> Result<Vec<Read>, String>; } // every page, or the error
pub fn sync(service: &Service, google: &dyn Google, today: jiff::civil::Date, now: &str) -> Result<(), String>;
pub struct Parts<'a> { pub calendar: &'a Service, pub states: &'a oauth::States }
impl Parts<'_> {
    pub fn run(&self, cmd: &str, args: Value, today: &str) -> Option<Result<Value, String>>; // all seven
    pub fn tick(&self);                                              // one sync when connected; errors go to the status
    pub fn callback(&self, query: &str) -> Result<(), String>;       // state checked, code exchanged, refresh token saved, first sync
}
```

`sync`: `calendars()` → `set_calendars`; for each calendar whose role is not `NotRead`, `events()` → `store_window`. A calendar whose `events()` fails is skipped untouched and the first error is returned after the others ran; if `calendars()` fails nothing is touched. `sync` writes the settings `last_sync` (on success) and `error`. The live `Google` fetches `GET https://www.googleapis.com/calendar/v3/users/me/calendarList` and `GET …/calendars/{id}/events` with `singleEvents=true`, `showDeleted=false`, `timeMin`, `timeMax`, `maxResults=250`, following `pageToken`; 30 s timeout. `calendar_connect` answers the sign-in address for the UI to open. `calendar_save_client` trims its three fields, refuses an empty one and an address that is not `https://`. `calendar_disconnect` deletes the refresh token and marks every Google entry removed; the client id and secret stay. `calendar_entries` takes `from` and `to`. `Status.address` defaults to `https://giedriusathome.com`.

- [ ] **Step 1: Write the failing tests** in `lib.rs`, with a `Fake` implementing `Google` from in-memory lists and switchable failures:

```rust
#[test] fn the_window() { assert_eq!(window(date(2026,12,14)), ("2026-12-01".into(), "2027-12-15".into())); }
#[test] fn a_sync_stores_what_the_read_calendars_hold() { /* Activities owned, Core primary, Holidays reader → entries from the first two only; roles Events, Details, NotRead */ }
#[test] fn a_failed_calendar_list_changes_nothing() { /* entries and calendars as before; status.error non-empty; last_sync unchanged */ }
#[test] fn a_failed_calendar_keeps_its_entries_and_the_others_still_sync() {}
#[test] fn sign_in_again_is_told() { /* error from a TokenError::SignInAgain → status.error == "Sign in again" */ }
#[test] fn status_lists_ten_coming_up_from_today() { /* 12 future + 1 past stored → 10, earliest first, past absent */ }
#[test] fn the_plain_dispatcher_refuses_the_rest() { assert!(run(&s, "calendar_sync_now", json!({}), "2026-12-14").is_none()); }
#[test] fn a_client_needs_three_fields_and_https() {}
#[test] fn disconnect_removes_google_entries_only() { /* an Origin::App entry inserted by SQL stays */ }
#[test] fn a_callback_with_a_wrong_state_or_an_error_stores_nothing() { /* "state=nope&code=x" and "error=access_denied&state=<issued>" → Err, no refresh token */ }
```

Tests that touch secrets set `FINANCE_SECRETS_DIR` to a temp folder, as the server's tests do.

- [ ] **Step 2: Run** `cargo test -p calendar-commands`. Expected: does not compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p calendar-commands`. Expected: all pass.
- [ ] **Step 5: Commit** `Calendar: the sync and its commands`.

---

### Task 5: The server, the devserver and the desktop app

**Files:**
- Modify: `app/server/src/main.rs` (field `calendar: Option<calendar_core::Service>` and `states` on `App`, opened as `moves` is; in `handle`, after the login check, `GET /google/callback` → `Parts::callback`, then `303` to `/#settings` or a plain page with the error; in `run`, `cmd.starts_with("calendar_")` → `Parts::run`; in `schedule`, a thread: `sleep(FIRST)`, then `tick()` every `SYNC_EVERY`), `app/server/src/lib.rs` (`pub mod calendar_commands` re-exporting the crate, as `move_commands.rs`), `app/server/Cargo.toml`
- Modify: `app/devserver/src/main.rs` (a `CALENDAR` lazy service; `PLAIN` answered, `SERVER_ONLY` → `NEEDS_SERVER`)
- Create: `app/src-tauri/src/calendar.rs` (`Local`, `takes`, `answer`, on `moves.rs`'s shape, without the thread)
- Modify: `app/src-tauri/src/main.rs` (the invoke handler's local arm), `app/src-tauri/build.rs` (include `names.rs`, `capability("calendar", "Calendar", …)`, `rerun-if-changed`), `app/src-tauri/Cargo.toml`

**Interfaces — Consumes:** everything Task 4 produces.

The callback is reached only by a signed-in browser: it sits after the Access and token checks, not beside the health hook.

- [ ] **Step 1: Write the failing test** beside the server's existing request tests: a request to `/google/callback?state=nope&code=x` without the token gets the login redirect or `401`, never the callback; with the token it gets a `400` page containing "Sign in to Google again from Settings".
- [ ] **Step 2: Run** `cargo test -p this-is-giedrius-server callback`. Expected: FAIL.
- [ ] **Step 3: Implement** the wiring above.
- [ ] **Step 4: Run** `cargo test -p this-is-giedrius-server`, then `cargo build -p this-is-giedrius-devserver`, then `cargo check -p this-is-giedrius` (the desktop app's package name as in `app/src-tauri/Cargo.toml`). Expected: pass; `app/src-tauri/capabilities/calendar.json` is written with seven `allow-calendar-*` lines.
- [ ] **Step 5: Commit** `Calendar: served by the server, the devserver and the app`.

---

### Task 6: The Settings panel

**Files:**
- Create: `app/ui/src/pages/manage/calendar.rs`
- Modify: `app/ui/src/pages/manage/settings.rs` (a `PanelDef` `manage.general.calendar`, title "Google Calendar", page `GENERAL`, `Initial::Folded`, after `manage.general.ai`), `app/ui/src/pages/manage.rs` (the module), `app/ui/Cargo.toml` (`calendar-types`)

**Interfaces — Consumes:** `calendar_status`, `calendar_save_client`, `calendar_connect`, `calendar_set_role`, `calendar_sync_now`, `calendar_disconnect`; `Status`, `ClientDraft`, `Role`, `CalendarInfo`, `Entry`.

What it shows, with the existing `Card`, `Field`, `Select` and chip components:

- Not set up: fields `Client ID`, `Client secret`, `This app's address`, button `Save`.
- Set up, not connected: button `Connect Google Calendar` (opens the address from `calendar_connect`; in the desktop app through the opener the app already uses for links).
- Connected: chip `Connected`, or `Sign in again` in the warning tone with the Connect button; fields `Last sync` and, when not empty, `Problem`; buttons `Sync now` and `Disconnect`.
- One row per calendar: its name and a select `Events`, `Details`, `Not read`, saved on change.
- `Coming up`: up to ten rows, each a title with fields `From`, `To` (days for all-day, day and time for timed) and, when there is one, `Where`.

- [ ] **Step 1: Implement** the panel. `Role`'s labels live in `calendar-types` as `Role::label()` with a test `assert_eq!(Role::NotRead.label(), "Not read")`.
- [ ] **Step 2: Run** `cargo test -p calendar-types` and `(cd app/ui && trunk build)`. Expected: pass, no warnings.
- [ ] **Step 3: Ask the owner to look** at Settings → General → Google Calendar in his Mac Chrome through the tailnet proxy to the scratch dev server (there is no browser on the dev server); on the devserver the panel shows the not-connected state and "This needs the server." on Save.
- [ ] **Step 4: Commit** `Calendar: the Google Calendar panel in Settings`.

---

### Task 7: The README and the Google Cloud steps

**Files:**
- Modify: `README.md` (the Layout table: the three crates; a "Calendar" section), `app/server/README.md` (the Layout on the VM: `calendar.sqlite3`; the secrets)

The owner's one-time steps, to be written out and checked against Google's console as it is today:

1. Google Cloud console: a new project; enable the Google Calendar API.
2. OAuth consent screen: External, the owner's address as the only user, publishing status **In production** (in Testing the sign-in ends after seven days; an unverified app shows a warning page once, which the owner passes).
3. Credentials: an OAuth client of type Web application with the redirect address `https://giedriusathome.com/google/callback`.
4. Settings → General → Google Calendar: paste the client ID and secret, Save, Connect.

- [ ] **Step 1: Write** both sections.
- [ ] **Step 2: Run** `cargo test --workspace` once, then `cargo clippy --workspace --all-targets`. Expected: pass, no new warnings.
- [ ] **Step 3: Commit** `Calendar: how it is set up`.

---

## After this pull request

Deployed and connected, the owner sees his calendars and the next ten entries in Settings, and `calendar.sqlite3` follows Google within five minutes. Nothing in Money or Move changes yet. The plan for pull request 2 (entries become events) is written once this one is merged, against the store as it then is.
