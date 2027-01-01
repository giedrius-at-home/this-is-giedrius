//! Calendar's commands by name (all start with `calendar_`), with their
//! arguments as the UI sends them. The names are in `names.rs`, the one
//! list of them.
//!
//! [`run`] answers [`PLAIN`] from Calendar's file alone, and
//! [`ASKS_THE_WEB`] without it. [`Parts::run`] answers the [`SERVER_ONLY`]
//! ones too: they hold the Google secrets, the sign-in and the sync. A command answered never carries a token, the
//! client secret or a sign-in code.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use calendar_core::{Res, Service};
use calendar_types::{ClientDraft, Read, Role, Status};
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};
use serde_json::Value;
use this_is_giedrius_secrets::{self as secrets, Item, Secret};

pub mod google;
mod names;
pub mod oauth;
pub mod weather;

pub use names::{ASKS_THE_WEB, PLAIN, SERVER_ONLY};

use google::ListedCalendar;

/// How often the server syncs.
pub const SYNC_EVERY: Duration = Duration::from_secs(300);
/// How far ahead of today entries are read.
pub const AHEAD_DAYS: i64 = 366;
/// What a [`SERVER_ONLY`] command answers where there is no server.
pub const NEEDS_SERVER: &str = "This needs the server.";
/// The app's address until the owner saves another.
const DEFAULT_ADDRESS: &str = "https://giedriusathome.com";
/// The entries [`Status::coming_up`] lists.
const COMING_UP: usize = 10;
/// The last day [`Status::coming_up`] looks at.
const LAST_DAY: &str = "9999-12-31";

/// Held across a whole live sync and across a disconnect, so that a sync
/// that fetched before a disconnect cannot store Google's entries after it.
static SYNCING: Mutex<()> = Mutex::new(());

fn syncing() -> MutexGuard<'static, ()> {
    SYNCING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether `cmd` is one of Calendar's commands, in any list.
pub fn is_calendar(cmd: &str) -> bool {
    PLAIN.contains(&cmd) || ASKS_THE_WEB.contains(&cmd) || SERVER_ONLY.contains(&cmd)
}

fn ok<T: serde::Serialize>(result: Result<T, String>) -> Result<Value, String> {
    result.and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
}

/// The command argument `name`, as Tauri would pass it.
fn arg<T: serde::de::DeserializeOwned>(mut args: Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args.get_mut(name).map(Value::take).unwrap_or(Value::Null))
        .map_err(|e| e.to_string())
}

/// Where Calendar keeps its data: `CALENDAR_DB`, or `calendar.sqlite3` in
/// the application's data folder, beside Move's file.
pub fn db_path() -> Result<PathBuf, String> {
    match std::env::var_os("CALENDAR_DB") {
        Some(path) => Ok(path.into()),
        None => this_is_giedrius_storage::data_dir()
            .map(|dir| dir.join("calendar.sqlite3"))
            .map_err(|e| e.to_string()),
    }
}

/// The days read: from the first of today's month to [`AHEAD_DAYS`] after
/// today.
///
/// # Panics
/// Never for a day of this era: the window stays far inside jiff's range.
pub fn window(today: Date) -> (String, String) {
    let to = today
        .checked_add(AHEAD_DAYS.days())
        .expect("a day within jiff's range");
    (today.first_of_month().to_string(), to.to_string())
}

fn secret(item: Item) -> Res<Option<Secret>> {
    secrets::get(item).map_err(|e| e.to_string())
}

/// What the settings show, with whether the client and a refresh token are
/// saved as given.
fn status_of(service: &Service, today: &str, client_saved: bool, connected: bool) -> Res<Status> {
    let mut coming_up = service.entries_between(today, LAST_DAY)?;
    coming_up.truncate(COMING_UP);
    Ok(Status {
        client_saved,
        connected,
        address: service
            .setting("address")?
            .unwrap_or_else(|| DEFAULT_ADDRESS.to_owned()),
        last_sync: service.setting("last_sync")?.filter(|s| !s.is_empty()),
        error: service.setting("error")?.unwrap_or_default(),
        calendars: service.calendars()?,
        coming_up,
    })
}

fn status(service: &Service, today: &str) -> Res<Status> {
    let client_saved =
        secret(Item::GoogleClientId)?.is_some() && secret(Item::GoogleClientSecret)?.is_some();
    let connected = secret(Item::GoogleRefreshToken)?.is_some();
    status_of(service, today, client_saved, connected)
}

/// Run `cmd`, one of [`PLAIN`] or [`ASKS_THE_WEB`]; `None` when it is in
/// neither.
pub fn run(
    service: &Service,
    cmd: &str,
    args: Value,
    today: &str,
) -> Option<Result<Value, String>> {
    let text = |name: &str| arg::<String>(args.clone(), name);
    Some(match cmd {
        "calendar_status" => ok(status(service, today)),
        "calendar_entries" => {
            text("from").and_then(|from| ok(service.entries_between(&from, &text("to")?)))
        }
        "calendar_note" => ok(service.general_note()),
        "calendar_save_note" => {
            text("can").and_then(|can| ok(service.save_general_note(&can, &text("cannot")?, today)))
        }
        "calendar_weather" => {
            text("place").and_then(|place| ok(weather::now(&place, &text("zone")?)))
        }
        _ => return None,
    })
}

/// Google Calendar as the sync sees it.
pub trait Google {
    /// The owner's calendar list, every page of it.
    fn calendars(&self) -> Result<Vec<ListedCalendar>, String>;
    /// A calendar's entries over the days `from` to `to` (inclusive):
    /// every page, or the error.
    fn events(&self, calendar_id: &str, from: &str, to: &str) -> Result<Vec<Read>, String>;
}

/// One sync: the calendar list, then the entries of each calendar that is
/// read, over [`window`]. A calendar that fails keeps what it had and the
/// others still sync; the first error is answered and left in the status.
/// When the calendar list fails nothing is touched. `now` (RFC 3339) is
/// kept as the last sync when all went well.
pub fn sync(service: &Service, google: &dyn Google, today: Date, now: &str) -> Res<()> {
    let result = sync_all(service, google, today);
    match &result {
        Ok(()) => {
            service.set_setting("last_sync", now)?;
            service.set_setting("error", "")?;
        }
        Err(why) => service.set_setting("error", why)?,
    }
    result
}

fn sync_all(service: &Service, google: &dyn Google, today: Date) -> Res<()> {
    // A failed list must never reach `set_calendars`: an empty one drops
    // every calendar.
    let listed = google.calendars()?;
    let seen: Vec<_> = listed
        .into_iter()
        .map(|c| (c.id, c.name, c.primary, c.owned))
        .collect();
    service.set_calendars(&seen)?;
    let (from, to) = window(today);
    let mut first_error = None;
    for calendar in service.calendars()? {
        if calendar.role == Role::NotRead {
            continue;
        }
        let stored = google
            .events(&calendar.id, &from, &to)
            .and_then(|read| service.store_window(&calendar.id, &from, &to, &read));
        if let Err(why) = stored {
            first_error.get_or_insert(why);
        }
    }
    first_error.map_or(Ok(()), Err)
}

/// The client as the owner typed it, trimmed: three fields, and an https
/// address.
fn checked(draft: ClientDraft) -> Res<ClientDraft> {
    let draft = ClientDraft {
        client_id: draft.client_id.trim().to_owned(),
        client_secret: draft.client_secret.trim().to_owned(),
        address: draft.address.trim().to_owned(),
    };
    if draft.client_id.is_empty() || draft.client_secret.is_empty() || draft.address.is_empty() {
        return Err("Fill in the client id, the client secret and the address.".to_owned());
    }
    if !draft.address.starts_with("https://") {
        return Err("The address must start with https://.".to_owned());
    }
    Ok(draft)
}

/// The saved client id and secret.
fn client() -> Res<(Secret, Secret)> {
    match (
        secret(Item::GoogleClientId)?,
        secret(Item::GoogleClientSecret)?,
    ) {
        (Some(id), Some(client_secret)) => Ok((id, client_secret)),
        _ => Err("Save the Google client first.".to_owned()),
    }
}

/// The time now, RFC 3339 in UTC.
fn now() -> String {
    Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Whether a tick asks Google, given the error the last sync left: not
/// while the owner must sign in again (each try would send the refused
/// refresh token anew). A new sign-in, or a "Sync now" that goes well,
/// clears it.
fn tick_wanted(stored_error: &str) -> bool {
    stored_error != google::SIGN_IN_AGAIN
}

/// Whether a failed tick is worth a line in the log: only when it fails
/// otherwise than the last time.
fn worth_telling(before: &str, now: &str) -> bool {
    before != now
}

/// Ends the grant behind a refresh token at Google ([`revoke_live`] on the
/// server). Its error never carries the token.
pub type Revoke<'a> = dyn Fn(&str) -> Result<(), String> + Sync + 'a;

/// Asks Google itself to end the grant behind `refresh_token`.
pub fn revoke_live(refresh_token: &str) -> Result<(), String> {
    oauth::revoke(&google::client()?, refresh_token)
}

/// What the server's commands need besides Calendar's file: the sign-in
/// states it issued, and how a disconnect ends the grant at Google.
#[derive(Clone, Copy)]
pub struct Parts<'a> {
    pub calendar: &'a Service,
    pub states: &'a oauth::States,
    pub revoke: &'a Revoke<'a>,
}

impl std::fmt::Debug for Parts<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Parts")
            .field("calendar", self.calendar)
            .field("states", self.states)
            .finish_non_exhaustive()
    }
}

impl Parts<'_> {
    /// Run `cmd`, one of [`PLAIN`] or [`SERVER_ONLY`]; `None` when it is
    /// neither. `today` is `YYYY-MM-DD`.
    pub fn run(&self, cmd: &str, args: Value, today: &str) -> Option<Result<Value, String>> {
        let service = self.calendar;
        Some(match cmd {
            // serde's error can quote what it read: the secret stays out.
            "calendar_save_client" => arg(args, "draft")
                .map_err(|_| "The client could not be read.".to_owned())
                .and_then(|d| self.save_client(d))
                .and_then(|()| ok(status(service, today))),
            "calendar_connect" => ok(self.connect()),
            "calendar_set_role" => arg::<String>(args.clone(), "id")
                .and_then(|id| service.set_role(&id, arg(args, "role")?))
                .and_then(|()| ok(status(service, today))),
            "calendar_sync_now" => self.sync_live().and_then(|()| ok(status(service, today))),
            "calendar_disconnect" => self.disconnect().and_then(|()| ok(status(service, today))),
            _ => run(service, cmd, args, today)?,
        })
    }

    /// A client with another id cannot use the old refresh token: Google is
    /// then disconnected, as by [`Self::disconnect`].
    fn save_client(&self, draft: ClientDraft) -> Res<()> {
        let draft = checked(draft)?;
        let saved = |item, value: String| {
            secrets::set(item, &Secret::new(value)).map_err(|e| e.to_string())
        };
        let before = secret(Item::GoogleClientId)?;
        let changed = before.is_some_and(|id| id.expose() != draft.client_id);
        if changed {
            self.disconnect()?;
        }
        saved(Item::GoogleClientId, draft.client_id)?;
        saved(Item::GoogleClientSecret, draft.client_secret)?;
        self.calendar.set_setting("address", &draft.address)
    }

    fn address(&self) -> Res<String> {
        Ok(self
            .calendar
            .setting("address")?
            .unwrap_or_else(|| DEFAULT_ADDRESS.to_owned()))
    }

    /// The address the owner opens to sign in to Google.
    fn connect(&self) -> Res<String> {
        let (id, _) = client()?;
        Ok(oauth::sign_in_url(
            id.expose(),
            &self.address()?,
            &self.states.issue(),
        ))
    }

    /// Google is asked to end the grant (a failure is logged, and the
    /// disconnect goes on), Google's own entries are marked removed, the
    /// refresh token deleted and the last sync and error cleared; the
    /// client stays. Waits for a sync that is running.
    fn disconnect(&self) -> Res<()> {
        let _syncing = syncing();
        if let Some(refresh_token) = secret(Item::GoogleRefreshToken)?
            && let Err(why) = (self.revoke)(refresh_token.expose())
        {
            eprintln!("calendar: Google's access could not be revoked ({why})");
        }
        secrets::delete(Item::GoogleRefreshToken).map_err(|e| e.to_string())?;
        // One transaction: a reconcile in between would read the removed
        // entries as deleted in Google.
        self.calendar.forget_google()?;
        self.calendar.set_setting("error", "")
    }

    /// Google, signed in with the saved refresh token.
    fn live(&self) -> Res<google::Live> {
        let Some(refresh_token) = secret(Item::GoogleRefreshToken)? else {
            return Err("Connect Google first.".to_owned());
        };
        let (id, client_secret) = client()?;
        let http = google::client()?;
        let access = oauth::refresh(
            &http,
            id.expose(),
            client_secret.expose(),
            refresh_token.expose(),
        )
        .map_err(google::token_message)?;
        Ok(google::Live::new(http, Secret::new(access)))
    }

    /// One sync with Google itself, under the sync lock; the refresh token
    /// is read once the lock is held, so nothing is stored after a
    /// disconnect. A failed sign-in is left in the status too.
    fn sync_live(&self) -> Res<()> {
        let _syncing = syncing();
        let today = jiff::Zoned::now().date();
        match self.live() {
            Ok(google) => sync(self.calendar, &google, today, &now()),
            Err(why) => {
                self.calendar.set_setting("error", &why)?;
                Err(why)
            }
        }
    }

    /// One sync when Google is connected, every [`SYNC_EVERY`]; what fails
    /// is left in the status. While the owner must sign in again Google is
    /// not asked at all, and a failure is logged only when it differs from
    /// the last one. Answers whether a sync ran and went well; the sync
    /// lock is released by then.
    pub fn tick(&self) -> bool {
        match secret(Item::GoogleRefreshToken) {
            Ok(Some(_)) => {}
            Ok(None) => return false,
            Err(why) => {
                eprintln!("calendar: {why}");
                return false;
            }
        }
        let before = match self.calendar.setting("error") {
            Ok(error) => error.unwrap_or_default(),
            Err(why) => {
                eprintln!("calendar: {why}");
                return false;
            }
        };
        if !tick_wanted(&before) {
            return false;
        }
        match self.sync_live() {
            Ok(()) => true,
            Err(why) => {
                if worth_telling(&before, &why) {
                    eprintln!("calendar: sync failed ({why})");
                }
                false
            }
        }
    }

    /// Google sent the owner back with `query`: the state is checked, the
    /// code traded for tokens and the refresh token saved. The first sync
    /// is answered for the caller to [`FirstSync::spawn`] once the browser
    /// has its answer; a failed one is left in the status, and the sign-in
    /// stands.
    pub fn callback(&self, query: &str) -> Res<FirstSync> {
        let query = query.trim_start_matches('?');
        let mut state = None;
        let mut code = None;
        let mut error = None;
        let parsed = reqwest::Url::parse(&format!("https://callback.invalid/?{query}"))
            .map_err(|_| "Google's answer could not be read.".to_owned())?;
        for (key, value) in parsed.query_pairs() {
            match key.as_ref() {
                "state" => state = Some(value.into_owned()),
                "code" => code = Some(Secret::new(value.into_owned())),
                "error" => error = Some(value.into_owned()),
                _ => {}
            }
        }
        if !state.is_some_and(|s| self.states.take(&s)) {
            return Err(
                "This sign-in was not asked for here, or it is too old: connect again.".to_owned(),
            );
        }
        if let Some(error) = error {
            return Err(format!("Google did not sign in ({error})."));
        }
        let Some(code) = code else {
            return Err("Google sent no sign-in code.".to_owned());
        };
        let (id, client_secret) = client()?;
        let http = google::client()?;
        let (access, refresh_token) = oauth::exchange_code(
            &http,
            id.expose(),
            client_secret.expose(),
            &self.address()?,
            code.expose(),
        )
        .map_err(google::token_message)?;
        let Some(refresh_token) = refresh_token else {
            return Err("Google gave no refresh token: connect again.".to_owned());
        };
        let google = google::Live::new(http, Secret::new(access));
        self.signed_in(Box::new(google), refresh_token)
    }

    /// The refresh token saved and the error cleared, under the sync lock;
    /// the first sync is answered, to run after.
    fn signed_in(&self, google: Box<dyn Google + Send>, refresh_token: String) -> Res<FirstSync> {
        let refresh_token = Secret::new(refresh_token);
        let _syncing = syncing();
        secrets::set(Item::GoogleRefreshToken, &refresh_token).map_err(|e| e.to_string())?;
        // A new sign-in: "Sign in again" no longer holds the ticks back.
        self.calendar.set_setting("error", "")?;
        Ok(FirstSync {
            google,
            refresh_token,
        })
    }
}

/// The sync a sign-in starts, with the access token Google gave it. It is
/// run after the browser is answered, so that a slow Google cannot make
/// the sign-in look failed.
pub struct FirstSync {
    google: Box<dyn Google + Send>,
    /// The refresh token this sign-in saved: the sync runs only while it is
    /// still the one saved, so not after a disconnect or a newer sign-in.
    refresh_token: Secret,
}

impl std::fmt::Debug for FirstSync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FirstSync(<redacted>)")
    }
}

impl FirstSync {
    /// Run it on a thread of its own; the thread answers whether the sync
    /// ran and went well, once the sync lock is released.
    pub fn spawn(self, parts: Parts<'static>) -> std::thread::JoinHandle<bool> {
        std::thread::spawn(move || self.run_on(&parts, jiff::Zoned::now().date(), &now()))
    }

    /// Under the sync lock, as a tick; what fails is left in the status and
    /// logged. Answers whether the sync ran and went well.
    fn run_on(self, parts: &Parts<'_>, today: Date, now: &str) -> bool {
        let _syncing = syncing();
        match secret(Item::GoogleRefreshToken) {
            Ok(Some(saved)) if saved.expose() == self.refresh_token.expose() => {}
            Ok(_) => return false,
            Err(why) => {
                eprintln!("calendar: {why}");
                return false;
            }
        }
        match sync(parts.calendar, self.google.as_ref(), today, now) {
            Ok(()) => true,
            Err(why) => {
                eprintln!("calendar: the first sync failed ({why})");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use calendar_core::Service;
    use calendar_types::{ClientDraft, Read, Role, Status};
    use jiff::civil::{Date, date};
    use serde_json::json;
    use this_is_giedrius_secrets::{self as secrets, Item, Secret};

    use super::google::{self, ListedCalendar};
    use super::*;

    /// A folder of its own under the system's temporary folder, removed
    /// when dropped.
    struct Temp(PathBuf);

    impl Temp {
        fn new(what: &str) -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "calendar-commands-{}-{what}-{n}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn service(temp: &Temp) -> Service {
        Service::open(&temp.path().join("calendar.sqlite3")).unwrap()
    }

    fn listed(id: &str, primary: bool, owned: bool) -> ListedCalendar {
        ListedCalendar {
            id: id.into(),
            name: id.into(),
            primary,
            owned,
        }
    }

    fn timed(id: &str, day: &str) -> Read {
        Read {
            google_id: id.into(),
            title: id.into(),
            location: String::new(),
            all_day: false,
            first_day: day.into(),
            last_day: day.into(),
            starts_at: Some(format!("{day}T10:00:00+01:00")),
            ends_at: Some(format!("{day}T11:00:00+01:00")),
            repeating: false,
        }
    }

    /// Google from in-memory lists, with failures to switch on.
    #[derive(Default)]
    struct Fake {
        calendars: Vec<ListedCalendar>,
        events: HashMap<String, Vec<Read>>,
        list_fails: Option<String>,
        fails: HashMap<String, String>,
    }

    impl Google for Fake {
        fn calendars(&self) -> Result<Vec<ListedCalendar>, String> {
            match &self.list_fails {
                Some(why) => Err(why.clone()),
                None => Ok(self.calendars.clone()),
            }
        }

        fn events(&self, calendar_id: &str, from: &str, to: &str) -> Result<Vec<Read>, String> {
            assert_eq!((from, to), ("2026-12-01", "2027-12-15"));
            if let Some(why) = self.fails.get(calendar_id) {
                return Err(why.clone());
            }
            Ok(self.events.get(calendar_id).cloned().unwrap_or_default())
        }
    }

    /// Activities (owned), Core (primary) and Holidays (someone else's),
    /// each with entries.
    fn three() -> Fake {
        let mut fake = Fake {
            calendars: vec![
                listed("activities", false, true),
                listed("core", true, true),
                listed("holidays", false, false),
            ],
            ..Fake::default()
        };
        fake.events.insert(
            "activities".into(),
            vec![timed("a1", "2026-12-15"), timed("a2", "2026-12-16")],
        );
        fake.events
            .insert("core".into(), vec![timed("c1", "2026-12-15")]);
        fake.events
            .insert("holidays".into(), vec![timed("h1", "2026-12-25")]);
        fake
    }

    const TODAY: Date = date(2026, 12, 14);
    const NOW: &str = "2026-12-14T09:00:00Z";
    const LATER: &str = "2026-12-14T09:05:00Z";

    fn ids(s: &Service) -> Vec<String> {
        let mut ids: Vec<String> = s
            .entries_between("2026-01-01", "2028-01-01")
            .unwrap()
            .into_iter()
            .filter_map(|e| e.google_id)
            .collect();
        ids.sort();
        ids
    }

    fn roles(s: &Service) -> Vec<(String, Role)> {
        let mut roles: Vec<_> = s
            .calendars()
            .unwrap()
            .into_iter()
            .map(|c| (c.id, c.role))
            .collect();
        roles.sort_by(|a, b| a.0.cmp(&b.0));
        roles
    }

    fn status(s: &Service) -> Status {
        status_of(s, "2026-12-14", false, false).unwrap()
    }

    #[test]
    fn the_window() {
        assert_eq!(
            window(date(2026, 12, 14)),
            ("2026-12-01".into(), "2027-12-15".into())
        );
    }

    #[test]
    fn a_sync_stores_what_the_read_calendars_hold() {
        let temp = Temp::new("sync");
        let s = service(&temp);
        s.set_setting("error", "an old failure").unwrap();
        sync(&s, &three(), TODAY, NOW).unwrap();
        assert_eq!(ids(&s), ["a1", "a2", "c1"]);
        assert_eq!(
            roles(&s),
            [
                ("activities".into(), Role::Events),
                ("core".into(), Role::Details),
                ("holidays".into(), Role::NotRead)
            ]
        );
        let status = status(&s);
        assert_eq!(status.error, "");
        assert_eq!(status.last_sync.as_deref(), Some(NOW));
        assert_eq!(status.calendars.len(), 3);
    }

    #[test]
    fn a_failed_calendar_list_changes_nothing() {
        let temp = Temp::new("list");
        let s = service(&temp);
        sync(&s, &three(), TODAY, NOW).unwrap();
        let (entries, calendars) = (ids(&s), roles(&s));
        let failing = Fake {
            list_fails: Some("HTTP 500".into()),
            ..Fake::default()
        };
        assert_eq!(sync(&s, &failing, TODAY, LATER), Err("HTTP 500".into()));
        assert_eq!((ids(&s), roles(&s)), (entries, calendars));
        let status = status(&s);
        assert_eq!(status.error, "HTTP 500");
        assert_eq!(status.last_sync.as_deref(), Some(NOW));
    }

    #[test]
    fn a_failed_calendar_keeps_its_entries_and_the_others_still_sync() {
        let temp = Temp::new("one-fails");
        let s = service(&temp);
        sync(&s, &three(), TODAY, NOW).unwrap();
        let mut next = three();
        next.events.insert(
            "activities".into(),
            vec![timed("a1", "2026-12-15"), timed("a3", "2026-12-17")],
        );
        next.events.insert("core".into(), Vec::new());
        next.fails.insert("core".into(), "HTTP 503".into());
        assert_eq!(sync(&s, &next, TODAY, LATER), Err("HTTP 503".into()));
        assert_eq!(ids(&s), ["a1", "a3", "c1"]);
        let status = status(&s);
        assert_eq!(status.error, "HTTP 503");
        assert_eq!(status.last_sync.as_deref(), Some(NOW));
    }

    /// Google that, while it is asked for `calendar`'s entries, sees the
    /// owner set that calendar to "Not read".
    struct NotReadMeanwhile<'a> {
        inner: Fake,
        service: &'a Service,
        calendar: &'static str,
    }

    impl Google for NotReadMeanwhile<'_> {
        fn calendars(&self) -> Result<Vec<ListedCalendar>, String> {
            self.inner.calendars()
        }

        fn events(&self, calendar_id: &str, from: &str, to: &str) -> Result<Vec<Read>, String> {
            if calendar_id == self.calendar {
                self.service.set_role(calendar_id, Role::NotRead)?;
            }
            self.inner.events(calendar_id, from, to)
        }
    }

    #[test]
    fn not_read_during_a_sync_stays_removed() {
        let temp = Temp::new("not-read-meanwhile");
        let s = service(&temp);
        sync(&s, &three(), TODAY, NOW).unwrap();
        assert_eq!(ids(&s), ["a1", "a2", "c1"]);
        let meanwhile = NotReadMeanwhile {
            inner: three(),
            service: &s,
            calendar: "activities",
        };
        sync(&s, &meanwhile, TODAY, LATER).unwrap();
        assert_eq!(ids(&s), ["c1"]);
        // The next sync skips it, so it stays so.
        sync(&s, &three(), TODAY, LATER).unwrap();
        assert_eq!(ids(&s), ["c1"]);
        let fresh_temp = Temp::new("not-read-first");
        let fresh = service(&fresh_temp);
        let meanwhile = NotReadMeanwhile {
            inner: three(),
            service: &fresh,
            calendar: "activities",
        };
        sync(&fresh, &meanwhile, TODAY, NOW).unwrap();
        assert_eq!(ids(&fresh), ["c1"]);
    }

    #[test]
    fn sign_in_again_is_told() {
        let temp = Temp::new("again");
        let s = service(&temp);
        let refused = google::token_message(oauth::TokenError::SignInAgain);
        let failing = Fake {
            list_fails: Some(refused),
            ..Fake::default()
        };
        assert!(sync(&s, &failing, TODAY, NOW).is_err());
        assert_eq!(status(&s).error, "Sign in again");
        assert_eq!(
            google::answer(401, "{}".into()),
            Err("Sign in again".into())
        );
    }

    #[test]
    fn status_lists_ten_coming_up_from_today() {
        let temp = Temp::new("coming");
        let s = service(&temp);
        s.set_calendars(&[("core".into(), "Core".into(), true, true)])
            .unwrap();
        let mut read: Vec<Read> = (0..12)
            .rev()
            .map(|i| timed(&format!("f{i:02}"), &format!("2026-12-{:02}", 15 + i)))
            .collect();
        read.push(timed("past", "2026-12-10"));
        s.store_window("core", "2026-12-01", "2027-12-15", &read)
            .unwrap();
        let coming: Vec<String> = status(&s)
            .coming_up
            .into_iter()
            .filter_map(|e| e.google_id)
            .collect();
        let expected: Vec<String> = (0..10).map(|i| format!("f{i:02}")).collect();
        assert_eq!(coming, expected);
    }

    #[test]
    fn the_plain_dispatcher_refuses_the_rest() {
        let temp = Temp::new("plain");
        let s = service(&temp);
        for cmd in SERVER_ONLY {
            assert!(run(&s, cmd, json!({}), "2026-12-14").is_none(), "{cmd}");
            assert!(is_calendar(cmd));
        }
        assert!(run(&s, "move_today", json!({}), "2026-12-14").is_none());
        assert!(!is_calendar("move_today"));
        assert!(PLAIN.iter().all(|cmd| is_calendar(cmd)));
        sync(&s, &three(), TODAY, NOW).unwrap();
        let entries = run(
            &s,
            "calendar_entries",
            json!({"from": "2026-12-15", "to": "2026-12-15"}),
            "2026-12-14",
        )
        .unwrap()
        .unwrap();
        assert_eq!(entries.as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_client_needs_three_fields_and_https() {
        let draft = |id: &str, secret: &str, address: &str| ClientDraft {
            client_id: id.into(),
            client_secret: secret.into(),
            address: address.into(),
        };
        assert!(checked(draft("", "s", "https://a.test")).is_err());
        assert!(checked(draft("i", "  ", "https://a.test")).is_err());
        assert!(checked(draft("i", "s", "")).is_err());
        assert!(checked(draft("i", "s", "http://a.test")).is_err());
        assert_eq!(
            checked(draft(" i ", " s\n", " https://a.test ")),
            Ok(draft("i", "s", "https://a.test"))
        );
        assert!(
            !format!("{:?}", draft("i", "the-secret", "https://a.test")).contains("the-secret")
        );
    }

    #[test]
    fn the_events_address_asks_for_single_events_in_the_window() {
        let url = google::events_url(
            "me#holiday@group.test",
            "2026-12-01",
            "2027-12-15",
            Some("p 2"),
        )
        .unwrap()
        .to_string();
        assert!(
            url.starts_with(
                "https://www.googleapis.com/calendar/v3/calendars/me%23holiday@group.test/events?"
            ),
            "{url}"
        );
        for part in [
            "singleEvents=true",
            "showDeleted=false",
            "maxResults=250",
            "timeMin=2026-11-30T10%3A00%3A00Z",
            "timeMax=2027-12-16T12%3A00%3A00Z",
            "pageToken=p+2",
        ] {
            assert!(url.contains(part), "{part} missing from {url}");
        }
        let first = google::events_url("c", "2026-12-01", "2027-12-15", None)
            .unwrap()
            .to_string();
        assert!(!first.contains("pageToken"));
        assert_eq!(
            google::calendars_url(None).to_string(),
            "https://www.googleapis.com/calendar/v3/users/me/calendarList?maxResults=250"
        );
    }

    #[test]
    fn every_page_is_read_or_none() {
        let pages = |fail_second: bool| {
            move |token: Option<&str>| match token {
                None => Ok((vec![1], Some("two".to_owned()))),
                Some("two") if fail_second => Err("HTTP 500".to_owned()),
                Some("two") => Ok((vec![2], None)),
                Some(other) => panic!("{other}"),
            }
        };
        assert_eq!(google::every_page(pages(false)), Ok(vec![1, 2]));
        assert_eq!(google::every_page(pages(true)), Err("HTTP 500".into()));
        let endless = |_: Option<&str>| Ok((vec![0], Some("again".to_owned())));
        assert!(google::every_page(endless).is_err());
    }

    #[test]
    fn google_answers() {
        assert_eq!(google::answer(200, "ok".into()), Ok("ok".into()));
        assert_eq!(
            google::answer(500, "{}".into()),
            Err("Google Calendar answered HTTP 500".into())
        );
        assert_eq!(
            google::token_message(oauth::TokenError::Other("HTTP 400".into())),
            "Google sign-in failed: HTTP 400"
        );
    }

    /// Env vars are the process's: the secret cases run in a child process
    /// of this test binary, with `FINANCE_SECRETS_DIR` set to a temporary
    /// folder, one after the other.
    const CHILD: &str = "CALENDAR_COMMANDS_SECRET_CASES";

    #[test]
    fn the_secret_cases() {
        if std::env::var_os(CHILD).is_some() {
            secret_cases();
            return;
        }
        let temp = Temp::new("secrets");
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "tests::the_secret_cases",
                "--exact",
                "--test-threads=1",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("FINANCE_SECRETS_DIR", temp.path().join("secrets"))
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
    }

    fn secret_cases() {
        let folder = PathBuf::from(std::env::var_os("FINANCE_SECRETS_DIR").unwrap());
        assert!(
            folder.starts_with(std::env::temp_dir()),
            "not a temporary folder"
        );
        let temp = Temp::new("secret-cases");
        let s = service(&temp);
        let states = oauth::States::new();
        let revoked = std::sync::Mutex::new(Vec::<String>::new());
        let revoke_fails = std::sync::atomic::AtomicBool::new(false);
        let revoke = |token: &str| {
            revoked.lock().unwrap().push(token.to_owned());
            if revoke_fails.load(Ordering::Relaxed) {
                Err("HTTP 400".to_owned())
            } else {
                Ok(())
            }
        };
        let parts = Parts {
            calendar: &s,
            states: &states,
            revoke: &revoke,
        };
        let revoked_now = || std::mem::take(&mut *revoked.lock().unwrap());
        let call = |cmd: &str, args: serde_json::Value| parts.run(cmd, args, "2026-12-14").unwrap();
        let read_status = || -> Status {
            serde_json::from_value(call("calendar_status", json!({})).unwrap()).unwrap()
        };

        // Nothing saved yet.
        let first = read_status();
        assert!(!first.client_saved && !first.connected);
        assert_eq!(first.address, "https://giedriusathome.com");
        assert!(call("calendar_connect", json!({})).is_err());
        assert!(call("calendar_sync_now", json!({})).is_err());

        // A client: three fields and https, trimmed.
        let draft = |id: &str, address: &str| json!({"draft": {"client_id": id, "client_secret": " the-secret ", "address": address}});
        assert!(call("calendar_save_client", draft("", "https://home.test")).is_err());
        assert!(call("calendar_save_client", draft("id-1", "http://home.test")).is_err());
        assert!(!read_status().client_saved);
        let saved = call(
            "calendar_save_client",
            draft(" id-1 ", " https://home.test "),
        )
        .unwrap();
        assert!(!saved.to_string().contains("the-secret"));
        let status = read_status();
        assert!(status.client_saved && !status.connected);
        assert_eq!(status.address, "https://home.test");
        assert_eq!(
            secrets::get(Item::GoogleClientId)
                .unwrap()
                .unwrap()
                .expose(),
            "id-1"
        );
        assert_eq!(
            secrets::get(Item::GoogleClientSecret)
                .unwrap()
                .unwrap()
                .expose(),
            "the-secret"
        );

        // Connecting answers the sign-in address.
        let url = call("calendar_connect", json!({})).unwrap();
        let url = url.as_str().unwrap();
        assert!(
            url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"),
            "{url}"
        );
        assert!(url.contains("client_id=id-1") && url.contains("state="));
        assert!(!url.contains("the-secret"));

        // A callback with a wrong state or an error stores nothing.
        assert!(parts.callback("state=nope&code=x").is_err());
        assert!(secrets::get(Item::GoogleRefreshToken).unwrap().is_none());
        let issued = states.issue();
        assert!(
            parts
                .callback(&format!("error=access_denied&state={issued}"))
                .is_err()
        );
        assert!(secrets::get(Item::GoogleRefreshToken).unwrap().is_none());
        assert!(!states.take(&issued), "the state is used up");

        // A sign-in stores the refresh token and clears the error at once;
        // the first sync runs after, on its own.
        s.set_setting("error", "Sign in again").unwrap();
        let first = parts
            .signed_in(Box::new(three()), "refresh-0".into())
            .unwrap();
        assert_eq!(
            secrets::get(Item::GoogleRefreshToken)
                .unwrap()
                .unwrap()
                .expose(),
            "refresh-0"
        );
        assert!(read_status().connected);
        assert_eq!(read_status().error, "");
        assert!(ids(&s).is_empty(), "nothing is read before the first sync");
        assert!(!format!("{first:?}").contains("refresh-0"));
        assert!(
            first.run_on(&parts, TODAY, NOW),
            "a first sync that went well says so"
        );
        assert_eq!(ids(&s), ["a1", "a2", "c1"]);
        assert_eq!(read_status().last_sync.as_deref(), Some(NOW));

        // A first sync that starts after a disconnect stores nothing.
        let first = parts
            .signed_in(Box::new(three()), "refresh-0".into())
            .unwrap();
        call("calendar_disconnect", json!({})).unwrap();
        assert_eq!(revoked_now(), ["refresh-0"]);
        assert!(
            !first.run_on(&parts, TODAY, LATER),
            "a skipped first sync says so"
        );
        assert!(ids(&s).is_empty());
        assert_eq!(read_status().last_sync, None);

        // The server runs it on a thread of its own.
        let other = Temp::new("spawned");
        let spawned = Parts {
            calendar: Box::leak(Box::new(service(&other))),
            states: Box::leak(Box::new(oauth::States::new())),
            revoke: Box::leak(Box::new(|_: &str| Ok(()))),
        };
        let first = spawned
            .signed_in(Box::new(Fake::default()), "refresh-s".into())
            .unwrap();
        assert!(first.spawn(spawned).join().unwrap());
        assert!(spawned.calendar.setting("last_sync").unwrap().is_some());

        // A first sync that fails says so.
        let failing = Fake {
            list_fails: Some("HTTP 500".into()),
            ..Fake::default()
        };
        let first = spawned
            .signed_in(Box::new(failing), "refresh-s".into())
            .unwrap();
        assert!(!first.spawn(spawned).join().unwrap());
        secrets::delete(Item::GoogleRefreshToken).unwrap();

        // A tick with Google not connected syncs nothing, and says so.
        assert!(!spawned.tick());

        // Roles.
        sync(&s, &three(), TODAY, NOW).unwrap();
        assert!(call("calendar_set_role", json!({"id": "nope", "role": "events"})).is_err());
        call(
            "calendar_set_role",
            json!({"id": "holidays", "role": "events"}),
        )
        .unwrap();
        sync(&s, &three(), TODAY, LATER).unwrap();
        assert_eq!(ids(&s), ["a1", "a2", "c1", "h1"]);

        // The same client id saved again keeps the sign-in and the entries.
        secrets::set(Item::GoogleRefreshToken, &Secret::new("refresh-1".into())).unwrap();
        call("calendar_save_client", draft("id-1", "https://home.test")).unwrap();
        assert!(read_status().connected);
        assert_eq!(ids(&s), ["a1", "a2", "c1", "h1"]);

        // Another client id: the old refresh token is no use to it, so the
        // sign-in and Google's entries go, as on disconnect.
        assert!(revoked_now().is_empty(), "the same client revokes nothing");
        let changed = call("calendar_save_client", draft("id-2", "https://home.test")).unwrap();
        assert!(!changed.to_string().contains("refresh-1"));
        assert_eq!(revoked_now(), ["refresh-1"]);
        assert!(secrets::get(Item::GoogleRefreshToken).unwrap().is_none());
        assert!(ids(&s).is_empty());
        let status = read_status();
        assert!(status.client_saved && !status.connected);
        assert_eq!((status.last_sync, status.error.as_str()), (None, ""));
        assert_eq!(
            secrets::get(Item::GoogleClientId)
                .unwrap()
                .unwrap()
                .expose(),
            "id-2"
        );

        // Disconnecting removes Google's entries, the refresh token, the
        // last sync and the error; the client stays.
        sync(&s, &three(), TODAY, NOW).unwrap();
        s.set_setting("error", "HTTP 500").unwrap();
        secrets::set(Item::GoogleRefreshToken, &Secret::new("refresh-1".into())).unwrap();
        assert!(read_status().connected);
        let after = call("calendar_disconnect", json!({})).unwrap();
        assert!(!after.to_string().contains("refresh-1"));
        assert_eq!(
            revoked_now(),
            ["refresh-1"],
            "Google's grant is revoked once"
        );
        assert!(ids(&s).is_empty());
        assert!(secrets::get(Item::GoogleRefreshToken).unwrap().is_none());
        let status = read_status();
        assert!(status.client_saved && !status.connected);
        assert!(status.coming_up.is_empty());
        assert_eq!((status.last_sync, status.error.as_str()), (None, ""));

        // Nothing to revoke when not connected.
        call("calendar_disconnect", json!({})).unwrap();
        assert!(revoked_now().is_empty());

        // A failed revoke still disconnects, and its error carries no token.
        sync(&s, &three(), TODAY, NOW).unwrap();
        secrets::set(Item::GoogleRefreshToken, &Secret::new("refresh-2".into())).unwrap();
        revoke_fails.store(true, Ordering::Relaxed);
        let after = call("calendar_disconnect", json!({})).unwrap();
        assert!(!after.to_string().contains("refresh-2"));
        assert_eq!(revoked_now(), ["refresh-2"]);
        assert!(ids(&s).is_empty());
        assert!(secrets::get(Item::GoogleRefreshToken).unwrap().is_none());
        let status = read_status();
        assert!(!status.connected);
        assert_eq!((status.last_sync, status.error.as_str()), (None, ""));
    }

    #[test]
    fn a_tick_waits_for_a_new_sign_in_and_tells_a_failure_once() {
        assert!(tick_wanted(""));
        assert!(tick_wanted("HTTP 500"));
        assert!(!tick_wanted("Sign in again"));
        assert!(worth_telling("", "HTTP 500"));
        assert!(worth_telling("HTTP 500", "HTTP 503"));
        assert!(!worth_telling("HTTP 500", "HTTP 500"));
    }
}
