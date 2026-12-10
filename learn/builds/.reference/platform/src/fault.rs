//! Faults on purpose. Given: the drills of milestones 3 to 8 use this file,
//! and you do not need to change it.
//!
//! [`Faulty`] wraps any part, the log, the table, the trainer or the
//! registry, and passes every call through to it, counting the calls of all
//! the wrappers that share one [`Faults`]. The plan says what happens at a
//! given call:
//!
//! - **fail before**: the call does nothing and returns
//!   [`Error::Injected`], as when the part was down or the request was lost
//!   on its way;
//! - **fail after**: the call does its work, and then returns
//!   [`Error::Injected`] instead of its answer, as when the answer was lost
//!   on its way back or the caller crashed before reading it. This is the
//!   one that finds the bugs: the table has the commit, and the writer does
//!   not know it;
//! - **delay**: the call goes through, and the shared [`Clock`] moves on by
//!   the delay first, as a slow disk or network would;
//! - **down**: every call to one part fails before its effect until it is
//!   up again.
//!
//! Calls are numbered from 1 in the order they are made. Run a scenario once
//! without faults, read [`Faults::calls`], and you know every crash point
//! there is: a test can then try them all.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use crate::clock::Clock;
use crate::error::Error;
use crate::log::{Entry, EventLog};
use crate::record::{CheckIn, Lineage, Model, Published, TimeRange};
use crate::registry::ModelRegistry;
use crate::table::{Batch, Commit, Snapshot, Table, Version};
use crate::train::{Partial, Trainer};

/// When a planned failure strikes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    Fail(When),
    Delay(i64),
}

#[derive(Debug, Default)]
struct Plan {
    calls: u64,
    faults: BTreeMap<u64, Fault>,
    down: BTreeSet<String>,
    fired: Vec<(u64, String)>,
}

/// A plan of faults, shared by every wrapper made with it (clones share it).
#[derive(Clone, Debug, Default)]
pub struct Faults {
    plan: Arc<Mutex<Plan>>,
    clock: Option<Clock>,
}

impl Faults {
    /// A plan with no faults, which counts calls.
    pub fn new() -> Faults {
        Faults::default()
    }

    /// A plan whose delays move `clock` forward.
    pub fn with_clock(clock: Clock) -> Faults {
        Faults {
            plan: Arc::default(),
            clock: Some(clock),
        }
    }

    fn plan(&self) -> std::sync::MutexGuard<'_, Plan> {
        self.plan.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Fail call number `call` (from 1), before or after its effect.
    pub fn fail(&self, call: u64, when: When) {
        self.plan().faults.insert(call, Fault::Fail(when));
    }

    /// Delay call number `call` by `ms` on the clock.
    pub fn delay(&self, call: u64, ms: i64) {
        self.plan().faults.insert(call, Fault::Delay(ms));
    }

    /// Take the part named `part` down (every call to it fails before its
    /// effect), or bring it up again.
    pub fn down(&self, part: &str, down: bool) {
        let mut plan = self.plan();
        if down {
            plan.down.insert(part.to_owned());
        } else {
            plan.down.remove(part);
        }
    }

    /// The calls made so far through every wrapper of this plan.
    pub fn calls(&self) -> u64 {
        self.plan().calls
    }

    /// The faults that struck, in order: the call's number, and the part
    /// and method it went to (`"table.commit"`).
    pub fn fired(&self) -> Vec<(u64, String)> {
        self.plan().fired.clone()
    }

    /// Count a call to `part.method`; fail it now, or say whether to fail
    /// it after its effect.
    fn enter(&self, part: &str, method: &str) -> Result<Option<u64>, Error> {
        let mut plan = self.plan();
        plan.calls += 1;
        let call = plan.calls;
        if plan.down.contains(part) {
            plan.fired.push((call, format!("{part}.{method}")));
            return Err(Error::Injected { call, after: false });
        }
        match plan.faults.get(&call).copied() {
            Some(Fault::Fail(When::Before)) => {
                plan.fired.push((call, format!("{part}.{method}")));
                Err(Error::Injected { call, after: false })
            }
            Some(Fault::Fail(When::After)) => {
                plan.fired.push((call, format!("{part}.{method}")));
                Ok(Some(call))
            }
            Some(Fault::Delay(ms)) => {
                plan.fired.push((call, format!("{part}.{method}")));
                drop(plan);
                if let Some(clock) = &self.clock {
                    clock.advance(ms);
                }
                Ok(None)
            }
            None => Ok(None),
        }
    }

    /// The call's result, or the planned failure after its effect.
    fn leave<T>(after: Option<u64>, result: Result<T, Error>) -> Result<T, Error> {
        match (after, result) {
            (Some(call), Ok(_)) => Err(Error::Injected { call, after: true }),
            (_, result) => result,
        }
    }
}

/// A part with faults: `Faulty::new(DirTable::open(dir)?, faults.clone(),
/// "table")` is a table whose calls count towards `faults` and fail as
/// planned. The name is the one [`Faults::down`] takes.
#[derive(Debug)]
pub struct Faulty<T> {
    inner: T,
    faults: Faults,
    part: &'static str,
}

impl<T> Faulty<T> {
    pub fn new(inner: T, faults: Faults, part: &'static str) -> Faulty<T> {
        Faulty {
            inner,
            faults,
            part,
        }
    }

    /// The part inside, to look at it without counting a call.
    pub fn inner(&self) -> &T {
        &self.inner
    }

    pub fn inner_mut(&mut self) -> &mut T {
        &mut self.inner
    }

    pub fn into_inner(self) -> T {
        self.inner
    }
}

/// One call through the wrapper: count it, maybe fail it, maybe pass it on.
macro_rules! through {
    ($self:ident, $method:literal, $call:expr) => {{
        let after = $self.faults.enter($self.part, $method)?;
        Faults::leave(after, $call)
    }};
}

impl<L: EventLog> EventLog for Faulty<L> {
    fn partitions(&self) -> u32 {
        // Not a call across the seam: the number is fixed when the log is
        // made, and every caller knows it.
        self.inner.partitions()
    }

    fn append(&mut self, partition: u32, value: &[u8]) -> Result<u64, Error> {
        through!(self, "append", self.inner.append(partition, value))
    }

    fn read(&self, partition: u32, from: u64, max: usize) -> Result<Vec<Entry>, Error> {
        through!(self, "read", self.inner.read(partition, from, max))
    }

    fn end_offset(&self, partition: u32) -> Result<u64, Error> {
        through!(self, "end_offset", self.inner.end_offset(partition))
    }
}

impl<T: Table> Table for Faulty<T> {
    fn commit(&mut self, batch: &Batch) -> Result<Commit, Error> {
        through!(self, "commit", self.inner.commit(batch))
    }

    fn latest(&self) -> Result<u64, Error> {
        through!(self, "latest", self.inner.latest())
    }

    fn sequence(&self, writer: &str) -> Result<Option<u64>, Error> {
        through!(self, "sequence", self.inner.sequence(writer))
    }

    fn snapshot(&self, version: u64) -> Result<Snapshot, Error> {
        through!(self, "snapshot", self.inner.snapshot(version))
    }

    fn scan(
        &self,
        snapshot: &Snapshot,
        file: &str,
        range: TimeRange,
    ) -> Result<Vec<CheckIn>, Error> {
        through!(self, "scan", self.inner.scan(snapshot, file, range))
    }

    fn history(&self) -> Result<Vec<Version>, Error> {
        through!(self, "history", self.inner.history())
    }

    fn version_at(&self, at_ms: i64) -> Result<u64, Error> {
        through!(self, "version_at", self.inner.version_at(at_ms))
    }
}

impl<R: Trainer> Trainer for Faulty<R> {
    fn fit_part(&mut self, files: &[String], rows: &[CheckIn]) -> Result<Partial, Error> {
        through!(self, "fit_part", self.inner.fit_part(files, rows))
    }
}

impl<R: ModelRegistry> ModelRegistry for Faulty<R> {
    fn publish(&mut self, model: &Model, lineage: &Lineage) -> Result<u32, Error> {
        through!(self, "publish", self.inner.publish(model, lineage))
    }

    fn newest(&self) -> Result<Option<Published>, Error> {
        through!(self, "newest", self.inner.newest())
    }

    fn get(&self, version: u32) -> Result<Published, Error> {
        through!(self, "get", self.inner.get(version))
    }

    fn rollback(&mut self, version: u32) -> Result<u32, Error> {
        through!(self, "rollback", self.inner.rollback(version))
    }

    fn pointers(&self) -> Result<Vec<(u32, u32)>, Error> {
        through!(self, "pointers", self.inner.pointers())
    }
}
