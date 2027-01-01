//! The app's data service: one place that opens the store, caches the
//! snapshot between refreshes and runs every read and write the screens ask
//! for. The Tauri commands and the development server are thin wrappers.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use calendar_types::{CalendarInfo, Entry};
use jiff::Zoned;
use jiff::civil::Date;
use rust_decimal::Decimal;
use this_is_giedrius_storage::Store;
use this_is_giedrius_types::DataStatus;
use this_is_giedrius_types::gateway::{EventPick, Wish, WishDraft, WishPurchase, WishSettings};
use this_is_giedrius_types::report::closure::{
    AccountRoleDraft, ClosureAction, ClosureView, UnclassifiedAccounts,
};
use this_is_giedrius_types::report::events::{CalendarImport, EventsView};
use this_is_giedrius_types::report::review::{
    self as rv, TransactionSearchQuery, TransactionSearchResult,
};
use this_is_giedrius_types::report::wishes::WishesView;
use this_is_giedrius_types::report::{Dashboard, ReviewReport};

use crate::alerts::{Notification, Notifier, Outcome};
use crate::calendar_events::{self, CalendarState, EntryChange, EventChange, Plan};
use crate::daily::SeriesForecaster;
use crate::forecast_model::{ForecastModel, ModelRunner, RunStatus};
use crate::writes::Writer;
use crate::{Ctx, Snapshot, dashboard, review};

/// Keep this many automatic backups.
const BACKUPS: usize = 10;

/// Copy the database to `backups/finance-<UTC time>.sqlite3` next to it and
/// prune old copies. `VACUUM INTO` gives a consistent copy of a live WAL file.
fn backup(path: &std::path::Path) -> Result<(), String> {
    let Some(dir) = path.parent().map(|p| p.join("backups")) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!(
        "finance-{}.sqlite3",
        jiff::Timestamp::now().strftime("%Y%m%dT%H%M%SZ")
    );
    let target = dir.join(name);
    if target.exists() {
        // Another store of this session backed up this same second.
        return Ok(());
    }
    let conn = rusqlite::Connection::open(path).map_err(|e| e.to_string())?;
    conn.execute("VACUUM INTO ?1", [target.to_string_lossy().as_ref()])
        .map_err(|e| e.to_string())?;
    let mut copies: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("finance-2") && n.ends_with(".sqlite3"))
        })
        .collect();
    copies.sort();
    while copies.len() > BACKUPS {
        let oldest = copies.remove(0);
        let _ = std::fs::remove_file(oldest);
    }
    Ok(())
}

/// The read-write store and whether this session's backup has been taken.
#[derive(Debug)]
struct Rw {
    store: Store,
    backed_up: bool,
}

/// No delivery channel is registered (development server, tests).
struct Unavailable;

impl Notifier for Unavailable {
    fn send(&self, _: &Notification) -> Outcome {
        Outcome::Unavailable
    }
}

/// Errors cross to the UI as short, data-free strings.
pub const NO_DATA: &str = "no-data";

#[derive(Debug)]
struct Open {
    store: Store,
    snapshot: Option<Snapshot>,
}

/// Where alerts go: the app's desktop notifications, once it registered them.
#[derive(Default)]
struct AlertSink(Mutex<Option<Arc<dyn Notifier + Send + Sync>>>);

impl std::fmt::Debug for AlertSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AlertSink")
    }
}

/// One calendar reconcile at a time in this process: a sync tick and an
/// owner's save that reconcile at once must not both make an event or an
/// entry.
static RECONCILING: Mutex<()> = Mutex::new(());

/// What a calendar reconcile changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Events made from entries.
    pub created: usize,
    /// Events that took their entry's name and dates, or got it back.
    pub followed: usize,
    pub deleted: usize,
    /// Events marked removed from the calendar.
    pub flagged: usize,
    /// Changes to the calendar's entries.
    pub entries: usize,
}

impl Reconciled {
    pub fn is_nothing(&self) -> bool {
        *self == Self::default()
    }
}

/// What the planner reads of the calendar, owned.
struct CalendarData {
    entries: Vec<Entry>,
    calendars: Vec<CalendarInfo>,
    synced: bool,
    unread: Vec<String>,
}

impl CalendarData {
    fn read(calendar: &calendar_core::Service) -> Result<Self, String> {
        Ok(Self {
            entries: calendar.all_entries()?,
            calendars: calendar.calendars()?,
            synced: calendar
                .setting("last_sync")?
                .is_some_and(|s| !s.is_empty()),
            unread: calendar.unread_calendars()?,
        })
    }

    fn state(&self) -> CalendarState<'_> {
        CalendarState {
            entries: &self.entries,
            calendars: &self.calendars,
            synced: self.synced,
            unread: &self.unread,
        }
    }
}

/// Make the calendar's side of `plan`; answers the entry each `CreateApp`
/// made, by wish id, and the first change that failed. A failed change
/// does not stop the rest, so the removals still run.
fn apply_entries(
    calendar: &calendar_core::Service,
    plan: &Plan,
) -> (HashMap<String, String>, Option<String>) {
    let mut made = HashMap::new();
    let mut failed = None;
    for change in &plan.entries {
        let done = match change {
            EntryChange::CreateApp {
                wish_id,
                title,
                first_day,
                last_day,
                plain,
            } => calendar
                .create_app_entry(title, first_day, last_day, *plain)
                .map(|entry| {
                    made.insert(wish_id.clone(), entry.id);
                }),
            EntryChange::UpdateApp {
                entry_id,
                title,
                first_day,
                last_day,
            } => calendar.update_app_entry(entry_id, title, first_day, last_day),
            EntryChange::SetPlain { entry_id, plain } => calendar.set_plain(entry_id, *plain),
            EntryChange::RemoveApp { entry_id } => calendar.remove_app_entry(entry_id),
        };
        if let Err(why) = done {
            eprintln!("calendar: an entry change failed, the rest go on");
            failed.get_or_insert(why);
        }
    }
    (made, failed)
}

#[derive(Debug)]
pub struct Service {
    path: PathBuf,
    state: Mutex<Option<Open>>,
    /// The read-write store, opened on the first write.
    writer: Mutex<Option<Rw>>,
    alerts: AlertSink,
    /// The daily forecast's model (TimesFM), when the app has one.
    model: Mutex<Option<Arc<ModelRunner>>>,
    /// The calendar Money's events follow, when the app has one.
    calendar: Mutex<Option<Arc<calendar_core::Service>>>,
    /// Tests: the day the reconcile after an owner's write runs on.
    #[cfg(test)]
    pinned_today: Mutex<Option<Date>>,
}

impl Service {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            state: Mutex::new(None),
            writer: Mutex::new(None),
            alerts: AlertSink::default(),
            model: Mutex::new(None),
            calendar: Mutex::new(None),
            #[cfg(test)]
            pinned_today: Mutex::new(None),
        }
    }

    /// Follow `calendar` from now on (`None`: events have no entries).
    pub fn set_calendar(&self, calendar: Option<Arc<calendar_core::Service>>) {
        if let Ok(mut slot) = self.calendar.lock() {
            *slot = calendar;
        }
    }

    fn calendar(&self) -> Option<Arc<calendar_core::Service>> {
        self.calendar.lock().ok().and_then(|c| c.clone())
    }

    /// What the owner says they can and cannot do for now, as a model is
    /// told it: the note of My day, handed to Move and Learn too. Empty
    /// without a note, a calendar or when it cannot be read.
    pub fn can_do(&self) -> String {
        self.calendar()
            .and_then(|c| {
                c.general_note()
                    .inspect_err(|why| eprintln!("calendar: the note was not read ({why})"))
                    .ok()
            })
            .map(|note| note.told())
            .unwrap_or_default()
    }

    /// Tests: reconcile after an owner's write as of `today`.
    #[cfg(test)]
    pub(crate) fn pin_today(&self, today: Date) {
        if let Ok(mut slot) = self.pinned_today.lock() {
            *slot = Some(today);
        }
    }

    /// Today in the data's time zone.
    fn today(&self) -> Result<Date, String> {
        self.read_snapshot(|snap| Zoned::now().with_time_zone(snap.zone.clone()).date())
    }

    /// Make the events and the calendar's entries match, for today in the
    /// data's zone. Nothing happens with no calendar attached.
    ///
    /// Who calls it, and when: the Service itself after an owner's write to
    /// an event; the server after a calendar sync that returned Ok (and
    /// after the calendar writes that change what is read); at start-up.
    /// Never after a sync that failed or was skipped, and not after a bare
    /// role change: a removed entry counts as deleted in Google only once a
    /// sync read it. `synced` (the `last_sync` setting) and the calendar's
    /// unread marker guard that too, but they are the second line, not the
    /// first.
    pub fn reconcile_calendar(&self) -> Result<Reconciled, String> {
        if self.calendar().is_none() {
            return Ok(Reconciled::default());
        }
        self.reconcile_calendar_on(self.today()?)
    }

    /// [`Service::reconcile_calendar`] on `today`. The calendar's changes
    /// are made first, then the ledger's in one write that plans again on
    /// the wishes as they then stand, so a save made in between is kept. An
    /// entry made for a wish that is then gone is swept by the next run.
    pub fn reconcile_calendar_on(&self, today: Date) -> Result<Reconciled, String> {
        let Some(calendar) = self.calendar() else {
            return Ok(Reconciled::default());
        };
        let _one = RECONCILING.lock().unwrap_or_else(|e| e.into_inner());
        let data = CalendarData::read(&calendar)?;
        let wishes = self.read_store(crate::wishes::store::load_wishes)?;
        let first = calendar_events::plan(&wishes, &data.state(), today);
        if first.is_empty() {
            return Ok(Reconciled::default());
        }
        let (made, failed) = apply_entries(&calendar, &first);
        let entries = first.entries.len();
        if first.events.is_empty() && made.is_empty() {
            // Only the calendar changed: the ledger is not opened for
            // writing. An owner's write since reconciles on its own.
            return match failed {
                Some(why) => Err(why),
                None => Ok(Reconciled {
                    entries,
                    ..Reconciled::default()
                }),
            };
        }
        // The ledger's part runs whatever failed: it records only the
        // entries really made. The first failure is answered after it.
        let done = self.write_if_changed(|w, _| {
            let before = crate::wishes::store::load_wishes(&w.tx)?;
            let again = calendar_events::plan(&before, &data.state(), today);
            // An entry goes to the wish only while it still wants one.
            let made: HashMap<String, String> = again
                .entries
                .iter()
                .filter_map(|c| match c {
                    EntryChange::CreateApp { wish_id, .. } => {
                        made.get(wish_id).map(|id| (wish_id.clone(), id.clone()))
                    }
                    _ => None,
                })
                .collect();
            let events = Plan {
                entries: Vec::new(),
                events: again.events,
            };
            let count = |f: fn(&EventChange) -> bool| events.events.iter().filter(|c| f(c)).count();
            let done = Reconciled {
                created: count(|c| matches!(c, EventChange::Create { .. })),
                followed: count(|c| {
                    matches!(c, EventChange::Follow { .. } | EventChange::Relink { .. })
                }),
                deleted: count(|c| matches!(c, EventChange::Delete { .. })),
                flagged: count(|c| matches!(c, EventChange::MarkRemoved { .. })),
                entries,
            };
            let mut ids = Vec::new();
            for _ in 0..done.created {
                // uuid4().hex, as `save_wish` names a wish.
                let id: String =
                    w.tx.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
                ids.push(format!("wish-{id}"));
            }
            let mut ids = ids.into_iter();
            let after = calendar_events::applied(
                &before,
                &events,
                &made,
                &mut || ids.next().unwrap_or_default(),
                &w.stamp(),
            );
            crate::writes::calendar::apply(w, &before, &after)?;
            Ok(done)
        })?;
        match failed {
            Some(why) => Err(why),
            None => Ok(done),
        }
    }

    /// An owner's write that touches an event, then the reconcile, so its
    /// entry follows. The reconcile runs on the write's own day (in the
    /// data's zone), so no snapshot is loaded again to learn it. A failed
    /// reconcile is logged; the write stands.
    fn event_write<T>(
        &self,
        f: impl FnOnce(&Writer<'_>, &Snapshot) -> crate::Result<T>,
    ) -> Result<T, String> {
        let (value, today) = self.write(|w, snap| Ok((f(w, snap)?, w.now.date())))?;
        #[cfg(test)]
        let today = self
            .pinned_today
            .lock()
            .ok()
            .and_then(|d| *d)
            .unwrap_or(today);
        if let Err(why) = self.reconcile_calendar_on(today) {
            eprintln!("calendar: events not matched ({why})");
        }
        Ok(value)
    }

    /// Every entry read and what it became, for today in the data's zone;
    /// empty with no calendar attached.
    pub fn event_imports(&self) -> Result<Vec<CalendarImport>, String> {
        if self.calendar().is_none() {
            return Ok(Vec::new());
        }
        self.event_imports_on(self.today()?)
    }

    /// [`Service::event_imports`] on `today`.
    pub fn event_imports_on(&self, today: Date) -> Result<Vec<CalendarImport>, String> {
        let Some(calendar) = self.calendar() else {
            return Ok(Vec::new());
        };
        let data = CalendarData::read(&calendar)?;
        let wishes = self.read_store(crate::wishes::store::load_wishes)?;
        Ok(calendar_events::imports(&wishes, &data.state(), today))
    }

    /// Deliver alerts through `notifier` from now on (the app registers its
    /// desktop notifications at start).
    pub fn set_alert_notifier(&self, notifier: Arc<dyn Notifier + Send + Sync>) {
        if let Ok(mut sink) = self.alerts.0.lock() {
            *sink = Some(notifier);
        }
    }

    /// Evaluate the alerts now through the registered notifier; without one,
    /// a due alert is recorded as `unavailable` (or `disabled` when the owner
    /// turned notifications off), as Python recorded it.
    pub fn evaluate_alerts_now(&self) -> Result<Vec<crate::alerts::Decision>, String> {
        let notifier = self.alerts.0.lock().ok().and_then(|s| s.clone());
        match notifier {
            Some(n) => self.evaluate_alerts(jiff::Timestamp::now(), n.as_ref()),
            None => self.evaluate_alerts(jiff::Timestamp::now(), &Unavailable),
        }
    }

    /// Use `model` for daily forecasts from now on (`None`: the weekday
    /// baseline only). Forecasts it computed before are dropped.
    pub fn set_forecast_model(&self, model: Option<ForecastModel>) {
        if let Ok(mut slot) = self.model.lock() {
            *slot = model.map(|m| Arc::new(ModelRunner::new(m)));
        }
    }

    /// The forecast model's background runs, when there is a model.
    pub fn forecast_model_status(&self) -> Option<RunStatus> {
        self.runner().map(|r| r.status())
    }

    fn runner(&self) -> Option<Arc<ModelRunner>> {
        self.model.lock().ok().and_then(|m| m.clone())
    }

    /// Run `f` with the daily forecast's model answering from forecasts it
    /// already computed; a miss starts computing them in the background
    /// (the model's `on_done` says when they are ready).
    fn read_forecast<T>(
        &self,
        f: impl FnOnce(&Store, &Snapshot, &Zoned, Option<&dyn SeriesForecaster>) -> crate::Result<T>,
    ) -> Result<T, String> {
        let runner = self.runner();
        let now = Zoned::now();
        self.read(|store, snap| {
            let Some(runner) = &runner else {
                return f(store, snap, &now, None);
            };
            let cached = runner.cached();
            let value = f(store, snap, &now, Some(&cached))?;
            if cached.missed() {
                runner.start(&cached, self.path.clone(), snap.clone(), now.clone());
            }
            Ok(value)
        })
    }

    /// [`Service::read_forecast`] as of `now`, in the data's time zone.
    pub(crate) fn read_forecast_at<T>(
        &self,
        now: jiff::Timestamp,
        f: impl FnOnce(&Store, &Snapshot, &Zoned, Option<&dyn SeriesForecaster>) -> crate::Result<T>,
    ) -> Result<T, String> {
        let runner = self.runner();
        self.read(|store, snap| {
            let zoned = now.to_zoned(snap.zone.clone());
            let Some(runner) = &runner else {
                return f(store, snap, &zoned, None);
            };
            let cached = runner.cached();
            let value = f(store, snap, &zoned, Some(&cached))?;
            if cached.missed() {
                runner.start(&cached, self.path.clone(), snap.clone(), zoned.clone());
            }
            Ok(value)
        })
    }

    /// Run `f` on the store and a current snapshot (loaded once, then reused
    /// until [`Service::refresh`]).
    pub(crate) fn read<T>(
        &self,
        f: impl FnOnce(&Store, &Snapshot) -> crate::Result<T>,
    ) -> Result<T, String> {
        let mut guard = self.state.lock().map_err(|_| "store-poisoned".to_owned())?;
        if guard.is_none() {
            if !self.path.exists() {
                return Err(NO_DATA.to_owned());
            }
            let store = Store::open_read_only(&self.path).map_err(|e| e.to_string())?;
            *guard = Some(Open {
                store,
                snapshot: None,
            });
        }
        let open = guard.as_mut().ok_or_else(|| NO_DATA.to_owned())?;
        if open.snapshot.is_none() {
            open.snapshot = Some(Snapshot::load(&open.store).map_err(|e| e.to_string())?);
        }
        let snapshot = open.snapshot.as_ref().ok_or_else(|| NO_DATA.to_owned())?;
        f(&open.store, snapshot).map_err(|e| e.to_string())
    }

    /// Run `f` on the store alone, without building a snapshot.
    pub(crate) fn read_store<T>(
        &self,
        f: impl FnOnce(&rusqlite::Connection) -> crate::Result<T>,
    ) -> Result<T, String> {
        let mut guard = self.state.lock().map_err(|_| "store-poisoned".to_owned())?;
        if guard.is_none() {
            if !self.path.exists() {
                return Err(NO_DATA.to_owned());
            }
            let store = Store::open_read_only(&self.path).map_err(|e| e.to_string())?;
            *guard = Some(Open {
                store,
                snapshot: None,
            });
        }
        let open = guard.as_ref().ok_or_else(|| NO_DATA.to_owned())?;
        f(open.store.connection()).map_err(|e| e.to_string())
    }

    #[cfg(test)]
    pub(crate) fn snapshot_cached(&self) -> bool {
        self.state
            .lock()
            .is_ok_and(|g| g.as_ref().is_some_and(|o| o.snapshot.is_some()))
    }

    /// Forget the cached snapshot so the next read sees the latest data.
    pub fn refresh(&self) {
        if let Ok(mut guard) = self.state.lock()
            && let Some(open) = guard.as_mut()
        {
            open.snapshot = None;
        }
    }

    /// Run `f` in one write transaction, then drop the cached snapshot so
    /// every screen sees the change. The first write of a session backs the
    /// database up first.
    pub fn write<T>(
        &self,
        f: impl FnOnce(&Writer<'_>, &Snapshot) -> crate::Result<T>,
    ) -> Result<T, String> {
        self.write_then(f, true)
    }

    /// [`Service::write`] for background work: the cached snapshot is
    /// dropped only when the transaction changed rows.
    pub(crate) fn write_if_changed<T>(
        &self,
        f: impl FnOnce(&Writer<'_>, &Snapshot) -> crate::Result<T>,
    ) -> Result<T, String> {
        self.write_then(f, false)
    }

    /// The read-write store, opened on first use. With `backup`, the database is
    /// copied first if this session has not done so yet; a layout save passes
    /// `false` and leaves the backup to the first ledger write.
    fn writer_store<'a>(
        &self,
        guard: &'a mut Option<Rw>,
        backup_now: bool,
    ) -> Result<&'a mut Store, String> {
        if guard.is_none() {
            if backup_now {
                backup(&self.path).map_err(|e| format!("backup failed: {e}"))?;
            }
            let store = Store::open(&self.path).map_err(|e| e.to_string())?;
            // A migration may have rewritten ledger rows the cached snapshot
            // (read before, on the read-only connection) still holds.
            if store.migrated() {
                self.refresh();
            }
            *guard = Some(Rw {
                store,
                backed_up: backup_now,
            });
        }
        let rw = guard.as_mut().ok_or_else(|| NO_DATA.to_owned())?;
        if backup_now && !rw.backed_up {
            backup(&self.path).map_err(|e| format!("backup failed: {e}"))?;
            rw.backed_up = true;
        }
        Ok(&mut rw.store)
    }

    /// Store the saved UI layout: no snapshot, the cached one stays, and no
    /// backup (the layout is not ledger data).
    pub fn save_ui_layout(
        &self,
        layout: this_is_giedrius_types::ui::UiLayout,
    ) -> Result<this_is_giedrius_types::ui::UiLayout, String> {
        self.write_with(false, |w| {
            crate::ui_layout::save(w, &layout)?;
            Ok(layout)
        })
    }

    pub fn ui_layout(&self) -> Result<this_is_giedrius_types::ui::UiLayout, String> {
        self.read_store(crate::ui_layout::load)
    }

    /// A write that needs no snapshot and leaves the cached one in place;
    /// the caller refreshes when its work is done.
    pub(crate) fn write_raw<T>(
        &self,
        f: impl FnOnce(&Writer<'_>) -> crate::Result<T>,
    ) -> Result<T, String> {
        self.write_with(true, f)
    }

    fn write_with<T>(
        &self,
        backup_now: bool,
        f: impl FnOnce(&Writer<'_>) -> crate::Result<T>,
    ) -> Result<T, String> {
        if !self.path.exists() {
            return Err(NO_DATA.to_owned());
        }
        let mut guard = self
            .writer
            .lock()
            .map_err(|_| "store-poisoned".to_owned())?;
        let store = self.writer_store(&mut guard, backup_now)?;
        (|| {
            let writer = Writer {
                // IMMEDIATE: take the write lock up front, so a read-then-write never
                // fails mid-way when another process (devserver, sync) writes too.
                tx: store
                    .connection_mut()
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?,
                now: Zoned::now(),
            };
            let value = f(&writer)?;
            writer.tx.commit()?;
            Ok::<T, crate::Error>(value)
        })()
        .map_err(|e| e.to_string())
    }

    fn write_then<T>(
        &self,
        f: impl FnOnce(&Writer<'_>, &Snapshot) -> crate::Result<T>,
        always_refresh: bool,
    ) -> Result<T, String> {
        if !self.path.exists() {
            return Err(NO_DATA.to_owned());
        }
        let mut guard = self
            .writer
            .lock()
            .map_err(|_| "store-poisoned".to_owned())?;
        let store = self.writer_store(&mut guard, true)?;
        // Taken under the writer lock, so it includes every write this
        // process committed before (a bank import this write waited for).
        let snapshot = {
            let mut snap = None;
            self.read(|_, s| {
                snap = Some(s.clone());
                Ok(())
            })?;
            snap.ok_or_else(|| NO_DATA.to_owned())?
        };
        let before = store.connection().total_changes();
        let result = (|| {
            let writer = Writer {
                // IMMEDIATE: take the write lock up front, so a read-then-write never
                // fails mid-way when another process (devserver, sync) writes too.
                tx: store
                    .connection_mut()
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?,
                now: Zoned::now().with_time_zone(snapshot.zone.clone()),
            };
            let value = f(&writer, &snapshot)?;
            writer.tx.commit()?;
            Ok::<T, crate::Error>(value)
        })()
        .map_err(|e| e.to_string());
        let changed = store.connection().total_changes() != before;
        drop(guard);
        if always_refresh || changed {
            self.refresh();
        }
        result
    }

    /// Run `f` on the cached snapshot.
    pub(crate) fn read_snapshot<T>(&self, f: impl FnOnce(&Snapshot) -> T) -> Result<T, String> {
        self.read(|_, snap| Ok(f(snap)))
    }

    /// Run `f` on the read-write connection, which manages its own
    /// transactions (the alert lifecycle commits per candidate). Opens and
    /// backs up like [`Service::write`]; the cached snapshot stays, as `f`
    /// writes only tables the snapshot does not hold.
    pub(crate) fn with_connection<T>(
        &self,
        f: impl FnOnce(&mut rusqlite::Connection) -> crate::Result<T>,
    ) -> Result<T, String> {
        if !self.path.exists() {
            return Err(NO_DATA.to_owned());
        }
        let mut guard = self
            .writer
            .lock()
            .map_err(|_| "store-poisoned".to_owned())?;
        let store = self.writer_store(&mut guard, true)?;
        f(store.connection_mut()).map_err(|e| e.to_string())
    }

    /// The dashboard as of `now` (the spending email builds it for its slot).
    pub fn dashboard_at(&self, now: &Zoned) -> Result<Dashboard, String> {
        self.read_forecast_at(now.timestamp(), |store, snap, now, model| {
            dashboard::dashboard(store, snap, now, model)
        })
    }

    pub fn dashboard(&self) -> Result<Dashboard, String> {
        self.read_forecast(|store, snap, now, model| dashboard::dashboard(store, snap, now, model))
    }

    pub fn wishes(&self) -> Result<WishesView, String> {
        self.read_forecast(|store, snap, now, model| {
            let dash = dashboard::dashboard(store, snap, now, model)?;
            let wishes = crate::wishes::store::load_wishes(store.connection())?;
            let settings = crate::wishes::store::load_wish_settings(store.connection())?;
            Ok(crate::wishes::wishes_view(
                &dash,
                &snap.budget_plans,
                &snap.bills,
                &wishes,
                &settings,
            ))
        })
    }

    pub fn save_wish(&self, draft: WishDraft) -> Result<Wish, String> {
        self.event_write(|w, snap| crate::writes::wishes::save_wish(w, snap, draft))
    }

    pub fn record_wish_saved(&self, wish_id: &str, saved: Decimal) -> Result<Wish, String> {
        self.write(|w, snap| crate::writes::wishes::record_saved(w, snap, wish_id, saved))
    }

    /// The events screen: wishes with dates, judged and tracked.
    pub fn events(&self) -> Result<EventsView, String> {
        // Without the calendar's entries the events list no details.
        let calendar = self.calendar().and_then(|c| {
            CalendarData::read(&c)
                .inspect_err(|why| eprintln!("calendar: details not read ({why})"))
                .ok()
        });
        self.read_forecast(|store, snap, now, model| {
            let dash = dashboard::dashboard(store, snap, now, model)?;
            let wishes = crate::wishes::store::load_wishes(store.connection())?;
            let settings = crate::wishes::store::load_wish_settings(store.connection())?;
            let details = calendar
                .as_ref()
                .map(|c| calendar_events::details_of(&wishes, &c.state()))
                .unwrap_or_default();
            Ok(crate::wishes::events_view(
                &dash,
                &snap.budget_plans,
                &snap.bills,
                &wishes,
                &settings,
                &details,
                &calendar_events::same_as(&wishes),
            ))
        })
    }

    pub fn plan_wish_as_event(
        &self,
        wish_id: &str,
        starts_on: &str,
        ends_on: &str,
    ) -> Result<Wish, String> {
        self.event_write(|w, _| {
            crate::writes::wishes::plan_as_event(w, wish_id, starts_on, ends_on)
        })
    }

    pub fn wish_back_from_event(&self, wish_id: &str) -> Result<Wish, String> {
        self.event_write(|w, _| crate::writes::wishes::back_from_event(w, wish_id))
    }

    pub fn keep_event(&self, wish_id: &str) -> Result<Wish, String> {
        self.event_write(|w, _| crate::writes::wishes::keep_event(w, wish_id))
    }

    pub fn link_calendar_event(&self, event_id: &str, into_id: &str) -> Result<Wish, String> {
        self.event_write(|w, _| crate::writes::wishes::link_calendar_event(w, event_id, into_id))
    }

    pub fn close_event(&self, wish_id: &str, close: bool) -> Result<Wish, String> {
        self.write(|w, _| crate::writes::wishes::close_event(w, wish_id, close))
    }

    pub fn move_wish(&self, wish_id: &str, event_id: Option<&str>) -> Result<Wish, String> {
        self.write(|w, _| crate::writes::wishes::move_wish(w, wish_id, event_id))
    }

    pub fn set_event_transaction(
        &self,
        wish_id: &str,
        transaction_id: &str,
        pick: EventPick,
    ) -> Result<Wish, String> {
        self.write(|w, snap| {
            crate::writes::wishes::set_event_transaction(w, snap, wish_id, transaction_id, pick)
        })
    }

    pub fn set_wish_must(&self, wish_id: &str, must: bool) -> Result<Wish, String> {
        self.write(|w, _| crate::writes::wishes::set_must(w, wish_id, must))
    }

    pub fn drop_wish(&self, wish_id: &str) -> Result<(), String> {
        self.event_write(|w, _| crate::writes::wishes::drop_wish(w, wish_id))
    }

    /// Buys a wish, recording the cuts its unsaved gap needs this month. The
    /// judging is read first and the write follows, so they do not share one
    /// lock.
    pub fn mark_wish_bought(&self, wish_id: &str, purchase: WishPurchase) -> Result<Wish, String> {
        let cuts = self.read_forecast(|store, snap, now, model| {
            let dash = dashboard::dashboard(store, snap, now, model)?;
            let wishes = crate::wishes::store::load_wishes(store.connection())?;
            let settings = crate::wishes::store::load_wish_settings(store.connection())?;
            Ok(crate::wishes::purchase_cuts(
                &dash,
                &snap.budget_plans,
                &snap.bills,
                &wishes,
                &settings,
                wish_id,
                &purchase,
            ))
        })?;
        self.write(|w, snap| {
            crate::writes::wishes::check_hold(w, wish_id, &purchase)?;
            crate::writes::wishes::mark_bought(w, snap, wish_id, purchase, &cuts)
        })
    }

    /// Starts a recurring wish or bill change, recording the cuts month 0
    /// makes for it. The view is read before the write, as for buying.
    pub fn start_wish(
        &self,
        wish_id: &str,
        match_category: Option<String>,
    ) -> Result<Wish, String> {
        let cuts = crate::wishes::month_zero_cuts(&self.wishes()?, wish_id);
        self.write(|w, snap| {
            crate::writes::wishes::mark_started(w, snap, wish_id, match_category, &cuts)
        })
    }

    pub fn save_wish_settings(&self, settings: WishSettings) -> Result<WishSettings, String> {
        self.write(|w, _| crate::writes::wishes::save_wish_settings(w, settings))
    }

    /// Who was paid in the last `days` days and how many times, by the
    /// name on the payment, the one paid most often first. Other apps
    /// read where the owner shops from this (Move: the food shops).
    pub fn payees(&self, days: i64) -> Result<Vec<(String, u32)>, String> {
        self.read(|_, snap| {
            let now = Zoned::now().timestamp();
            let since = now.as_second() - days.max(0) * 86_400;
            let mut paid: std::collections::BTreeMap<&str, u32> = std::collections::BTreeMap::new();
            for t in &snap.transactions {
                let at = t.occurred_at.timestamp().as_second();
                if t.kind == crate::model::Kind::Outflow
                    && (since..=now.as_second()).contains(&at)
                    && let Some(name) = t.counterparty_name.as_deref().map(str::trim)
                    && !name.is_empty()
                {
                    *paid.entry(name).or_default() += 1;
                }
            }
            let mut paid: Vec<(String, u32)> = paid
                .into_iter()
                .map(|(name, times)| (name.to_owned(), times))
                .collect();
            paid.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            Ok(paid)
        })
    }

    pub fn review(&self) -> Result<ReviewReport, String> {
        self.read(|_, snap| Ok(dashboard::review_report(snap, &Zoned::now())))
    }

    pub fn search(
        &self,
        query: &TransactionSearchQuery,
    ) -> Result<TransactionSearchResult, String> {
        self.read(|_, snap| review::search_transactions(&Ctx::new(snap, &Zoned::now()), query))
    }

    pub fn plot_query(
        &self,
        spec: this_is_giedrius_types::plot::PlotSpec,
    ) -> Result<this_is_giedrius_types::plot::PlotData, String> {
        self.read(|_, snap| crate::plot::plot_query(&Ctx::new(snap, &Zoned::now()), &spec))
    }

    pub fn save_budget_plan(
        &self,
        plan: this_is_giedrius_types::gateway::BudgetPlan,
    ) -> Result<this_is_giedrius_types::gateway::BudgetPlan, String> {
        self.write(|w, snap| crate::writes::budget::save_budget_plan(w, snap, plan))
    }

    pub fn create_bill(
        &self,
        request: this_is_giedrius_types::gateway::BillCreateRequest,
    ) -> Result<this_is_giedrius_types::gateway::BillSaved, String> {
        self.write(|w, snap| {
            let checks = crate::writes::bills::Checks::new(snap, &w.now)?;
            crate::writes::bills::create_bill(w, &checks, request)
        })
    }

    pub fn edit_bill(
        &self,
        request: this_is_giedrius_types::gateway::BillEditRequest,
    ) -> Result<(), String> {
        self.write(|w, snap| {
            let checks = crate::writes::bills::Checks::new(snap, &w.now)?;
            crate::writes::bills::edit_bill(w, &checks, request)
        })
    }

    pub fn archive_bill(
        &self,
        request: this_is_giedrius_types::gateway::BillRef,
    ) -> Result<(), String> {
        self.write(|w, _| crate::writes::bills::archive_bill(w, request))
    }

    pub fn save_subscription_categories(
        &self,
        request: this_is_giedrius_types::gateway::SubscriptionCategoriesRequest,
    ) -> Result<this_is_giedrius_types::gateway::SubscriptionCategoryRule, String> {
        self.write(|w, snap| {
            let checks = crate::writes::bills::Checks::new(snap, &w.now)?;
            crate::writes::bills::save_subscription_categories(w, &checks, request)
        })
    }

    pub fn link_bill_payment(
        &self,
        request: this_is_giedrius_types::gateway::BillMatchRequest,
    ) -> Result<(), String> {
        self.write(|w, snap| {
            let checks = crate::writes::bills::Checks::new(snap, &w.now)?;
            crate::writes::bills::link_bill_payment(w, &checks, request)
        })
    }

    pub fn decline_bill_match(
        &self,
        request: this_is_giedrius_types::gateway::BillMatchRequest,
    ) -> Result<(), String> {
        self.write(|w, snap| {
            let checks = crate::writes::bills::Checks::new(snap, &w.now)?;
            crate::writes::bills::decline_bill_match(w, &checks, request)
        })
    }

    pub fn create_planned_payment(
        &self,
        request: &this_is_giedrius_types::gateway::PlannedPaymentRequest,
    ) -> Result<this_is_giedrius_types::gateway::PlannedPayment, String> {
        self.write(|w, snap| crate::writes::plans::create_planned_payment(w, snap, request))
    }

    pub fn archive_planned_payment(&self, plan_id: &str) -> Result<(), String> {
        self.write(|w, _| crate::writes::plans::archive_planned_payment(w, plan_id))
    }

    pub fn tie_planned_payment(
        &self,
        plan_id: &str,
        transaction_id: Option<&str>,
    ) -> Result<this_is_giedrius_types::gateway::PlannedPayment, String> {
        self.write(|w, snap| {
            crate::writes::plans::tie_planned_payment(w, snap, plan_id, transaction_id)
        })
    }

    /// The closure screen of `month` (`YYYY-MM-01`).
    pub fn closure(&self, month: &str) -> Result<ClosureView, String> {
        self.read_forecast(|store, snap, now, model| {
            crate::closure::closure_view(
                store,
                snap,
                crate::closure::parse_month(month)?,
                now,
                model,
            )
        })
    }

    /// Run one closure step, then return the month's screen as it now stands.
    /// A sync or finalize first re-reads the data in its own write (the
    /// screen syncs the banks before it asks), so late arrivals are flagged
    /// even when the step itself is refused.
    pub fn closure_action(&self, action: ClosureAction) -> Result<ClosureView, String> {
        if matches!(
            action,
            ClosureAction::Sync { .. } | ClosureAction::Finalize { .. }
        ) {
            self.write(|w, snap| crate::writes::closure::prepare(w, snap, &action))?;
        }
        let month = self.write(|w, snap| crate::writes::closure::act(w, snap, action))?;
        self.closure(&month.to_string())
    }

    /// Save an account's closure role; open transfers follow a new route.
    pub fn save_account_role(&self, role: AccountRoleDraft) -> Result<(), String> {
        self.write(|w, snap| crate::writes::closure::save_account_role(w, snap, role))
    }

    /// The owner's own "keep" amount of an account for a month.
    pub fn save_keep_override(
        &self,
        keep: this_is_giedrius_types::report::closure::KeepOverride,
    ) -> Result<(), String> {
        self.write(|w, snap| crate::writes::closure::save_keep_override(w, snap, keep))
    }

    /// Accounts without a role, and outflows that look like savings transfers.
    pub fn unclassified_accounts(&self) -> Result<UnclassifiedAccounts, String> {
        self.read(|_, snap| Ok(crate::closure::unclassified_accounts(snap)))
    }

    pub fn status(&self) -> Result<DataStatus, String> {
        self.read(|store, _| Ok(store.status()?))
    }

    /// Spending → Organise: set (or clear, with `None`) a category's group.
    pub fn save_spending_group(
        &self,
        category: &str,
        group: Option<&str>,
        revision: u32,
    ) -> Result<(), String> {
        self.write(|w, snap| {
            crate::writes::groups::save_group_mapping(
                w,
                &crate::writes::groups::known_categories(snap),
                &snap.custom_groups,
                category,
                group,
                revision,
            )
        })
    }

    /// The Import, Status and Settings screens' data.
    pub fn manage_workspace(
        &self,
    ) -> Result<this_is_giedrius_types::manage::ManageWorkspace, String> {
        let last_write = last_write(&self.path);
        self.read(|store, snap| crate::manage::workspace(store, snap, last_write))
    }

    pub fn banks(&self) -> Result<this_is_giedrius_types::manage::BanksReport, String> {
        self.read(|store, _| crate::manage::banks(store))
    }

    pub fn preview_csv_import(
        &self,
        upload: this_is_giedrius_types::manage::CsvUpload,
    ) -> Result<this_is_giedrius_types::manage::CsvPreview, String> {
        self.read(|store, snap| {
            let conn = store.connection();
            let targets = crate::manage::import_targets(conn, snap)?;
            crate::writes::csv_import::preview(
                conn,
                &targets,
                &upload.content,
                &upload.filename,
                &upload.account_id,
            )
        })
    }

    /// Spending → Organise: add an owner-named group; returns its stored name.
    pub fn create_spending_group(&self, group: &str) -> Result<String, String> {
        self.write(|w, _| crate::writes::groups::create_spending_group(w, group))
    }

    pub fn commit_csv_import(
        &self,
        commit: this_is_giedrius_types::manage::CsvCommit,
    ) -> Result<this_is_giedrius_types::manage::CsvCommitResult, String> {
        let result = self.write(|w, snap| {
            let targets = crate::manage::import_targets(&w.tx, snap)?;
            crate::writes::csv_import::commit(w, &targets, &commit)
        });
        if result.is_ok() {
            crate::writes::csv_import::spend(&commit.preview_id);
        }
        result
    }

    pub fn preview_settings(
        &self,
        form: this_is_giedrius_types::manage::SettingsForm,
    ) -> Result<this_is_giedrius_types::manage::SettingsPreview, String> {
        self.read(|store, snap| {
            crate::writes::settings::preview(
                store.connection(),
                &form,
                &crate::manage::salary_accounts(snap),
            )
        })
    }

    pub fn apply_settings(
        &self,
        apply: this_is_giedrius_types::manage::SettingsApply,
    ) -> Result<i64, String> {
        self.write(|w, snap| {
            crate::writes::settings::apply(w, &apply, &crate::manage::salary_accounts(snap))
        })
    }

    pub fn rollback_settings(&self, revision: i64) -> Result<(), String> {
        self.write(|w, _| crate::writes::settings::rollback(w, revision))
    }

    // Transactions tab ------------------------------------------------------

    pub fn personal_transactions(&self, query: &str) -> Result<rv::PersonalTransactions, String> {
        self.read(|_, snap| crate::writes::transactions::personal_transactions(snap, query))
    }

    pub fn save_personal_choice(
        &self,
        choice: rv::PersonalChoice,
    ) -> Result<rv::PersonalSaved, String> {
        self.write(|w, snap| crate::writes::transactions::save_personal_choice(w, snap, choice))
    }

    pub fn set_transaction_category(
        &self,
        change: rv::CategoryChange,
    ) -> Result<rv::CategorySaved, String> {
        self.write(|w, snap| crate::writes::transactions::set_transaction_category(w, snap, change))
    }

    pub fn review_decisions(
        &self,
        decisions: Vec<rv::ReviewDecision>,
    ) -> Result<rv::DecisionsSaved, String> {
        self.write(|w, snap| crate::writes::review::review_decisions(w, snap, decisions))
    }

    pub fn review_batch(&self, items: Vec<rv::BatchDecision>) -> Result<rv::BatchSaved, String> {
        self.write(|w, snap| crate::writes::review::review_batch(w, snap, items))
    }

    pub fn save_review_details(
        &self,
        details: rv::DetailsSave,
    ) -> Result<this_is_giedrius_types::gateway::SavedDetails, String> {
        self.write(|w, _| crate::writes::transactions::save_review_details(w, details))
    }

    pub fn audit_daily_review(&self, transaction: &str) -> Result<rv::Audited, String> {
        self.write(|w, _| crate::writes::transactions::audit_daily_review(w, transaction))
    }

    pub fn preview_consolidation(
        &self,
        request: &rv::Consolidation,
    ) -> Result<rv::ConsolidationPreview, String> {
        self.read(|_, snap| crate::writes::transactions::preview_consolidation(snap, request))
    }

    pub fn apply_consolidation(
        &self,
        request: rv::Consolidation,
    ) -> Result<rv::ConsolidationApplied, String> {
        self.write(|w, snap| crate::writes::transactions::apply_consolidation(w, snap, request))
    }
}

/// When the database (or its write-ahead log) last changed, RFC 3339 UTC.
fn last_write(path: &std::path::Path) -> Option<String> {
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    [path.to_path_buf(), PathBuf::from(wal)]
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok()?.modified().ok())
        .max()
        .and_then(|t| jiff::Timestamp::try_from(t).ok())
        .map(|t| t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string())
}
