//! GIVEN: a store in memory that a test can stop, fail and count. You do
//! not write this module.
//!
//! [`Memory`] keeps its objects in a map and does what [`Store`] promises,
//! like [`crate::store::Local`] but faster. The tests use it for what a
//! real store cannot do on demand:
//!
//! - it records every **request** it is sent, in order
//!   ([`Memory::requests`]), so that a test can count the objects a load
//!   fetched;
//! - it can be told to **fail** requests ([`Memory::fail`]): before the
//!   request is carried out, as a store that is down, or after, as a
//!   network that loses the answer to a request that did succeed;
//! - it can be told to **interrupt** a request ([`Memory::interrupt`]):
//!   when a chosen request arrives, it first runs a closure, which can
//!   be another writer's whole commit on the same store, and only then
//!   carries out the request. That is how a test sets two writers in an
//!   exact order without threads: "while A is about to create version 6,
//!   B commits".
//!
//! Its modification times come from the clock it is given.

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::clock::Clock;
use crate::store::{ObjectMeta, Store};

/// A kind of request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    Get,
    Put,
    PutIfAbsent,
    List,
    Delete,
}

/// A request as the store received it. For a listing, `path` is the
/// prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub op: Op,
    pub path: String,
}

impl Request {
    /// Whether this is a request of kind `op` for exactly `path`.
    pub fn is(&self, op: Op, path: &str) -> bool {
        self.op == op && self.path == path
    }
}

/// When a failed request fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The request is not carried out, and its caller gets an error.
    Before,
    /// The request is carried out, and its caller gets an error anyway:
    /// the answer was lost on its way back.
    After,
}

type Matcher = Box<dyn FnMut(&Request) -> bool + Send>;
type Interrupt = (Matcher, Box<dyn FnOnce() + Send>);

struct State {
    objects: BTreeMap<String, (Vec<u8>, i64)>,
    requests: Vec<Request>,
    failing: Option<(Matcher, Failure)>,
    interrupts: Vec<Interrupt>,
}

/// An object store in memory.
pub struct Memory {
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
}

impl std::fmt::Debug for Memory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Memory")
            .field("objects", &self.paths().len())
            .finish_non_exhaustive()
    }
}

impl Memory {
    /// An empty store whose objects get their modification times from
    /// `clock`.
    pub fn new(clock: Arc<dyn Clock>) -> Memory {
        Memory {
            clock,
            state: Mutex::new(State {
                objects: BTreeMap::new(),
                requests: Vec::new(),
                failing: None,
                interrupts: Vec::new(),
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // A test that panics in another thread must not hide its own
        // failure behind a poisoned lock.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Every request received so far, in order.
    pub fn requests(&self) -> Vec<Request> {
        self.state().requests.clone()
    }

    /// The requests received since the last call, and starts again.
    pub fn take_requests(&self) -> Vec<Request> {
        std::mem::take(&mut self.state().requests)
    }

    /// The paths of every object, in order. Not a request: it is not
    /// recorded, never fails and is never interrupted.
    pub fn paths(&self) -> Vec<String> {
        self.state().objects.keys().cloned().collect()
    }

    /// The bytes of an object, if there is one. Not a request.
    pub fn peek(&self, path: &str) -> Option<Vec<u8>> {
        self.state().objects.get(path).map(|(data, _)| data.clone())
    }

    /// Makes an object hold `data`, with a modification time of
    /// `modified_ms`. Not a request: a test uses it to set the scene.
    pub fn plant(&self, path: &str, data: &[u8], modified_ms: i64) {
        self.state()
            .objects
            .insert(path.to_owned(), (data.to_vec(), modified_ms));
    }

    /// Removes an object, if there is one. Not a request.
    pub fn remove(&self, path: &str) {
        self.state().objects.remove(path);
    }

    /// From now on, every request for which `when` answers true fails as
    /// `failure` says, until [`Memory::heal`]. `when` sees every request,
    /// in order, so it can count them.
    pub fn fail(&self, when: impl FnMut(&Request) -> bool + Send + 'static, failure: Failure) {
        self.state().failing = Some((Box::new(when), failure));
    }

    /// No request fails any more.
    pub fn heal(&self) {
        self.state().failing = None;
    }

    /// When the first request for which `when` answers true arrives, runs
    /// `run` before carrying the request out, once. Several interrupts
    /// may wait at once; a request sets off at most one, the oldest that
    /// matches. While `run` runs, the store is not locked: it may send
    /// requests of its own, which may set off other interrupts.
    pub fn interrupt(
        &self,
        when: impl FnMut(&Request) -> bool + Send + 'static,
        run: impl FnOnce() + Send + 'static,
    ) {
        self.state()
            .interrupts
            .push((Box::new(when), Box::new(run)));
    }

    /// Whether interrupts are still waiting for their request.
    pub fn interrupts_waiting(&self) -> usize {
        self.state().interrupts.len()
    }

    /// Records the request, runs an interrupt it sets off, and says
    /// whether it fails, and how.
    fn arrive(&self, op: Op, path: &str) -> Option<Failure> {
        let request = Request {
            op,
            path: path.to_owned(),
        };
        let run = {
            let mut state = self.state();
            state.requests.push(request.clone());
            let found = state
                .interrupts
                .iter_mut()
                .position(|(when, _)| when(&request));
            found.map(|at| state.interrupts.remove(at).1)
        };
        if let Some(run) = run {
            run();
        }
        let mut state = self.state();
        let (when, failure) = state.failing.as_mut()?;
        when(&request).then_some(*failure)
    }
}

fn failed() -> io::Error {
    io::Error::other("the store failed (a test told it to)")
}

/// Carries out a request that `arrive` let through, failing after it if
/// told to.
fn finish<T>(failure: Option<Failure>, result: io::Result<T>) -> io::Result<T> {
    match (failure, result) {
        (Some(Failure::After), Ok(_)) => Err(failed()),
        (_, result) => result,
    }
}

impl Store for Memory {
    fn get(&self, path: &str) -> io::Result<Vec<u8>> {
        let failure = self.arrive(Op::Get, path);
        if failure == Some(Failure::Before) {
            return Err(failed());
        }
        let result = self.state().objects.get(path).map_or_else(
            || Err(io::Error::new(io::ErrorKind::NotFound, path.to_owned())),
            |(data, _)| Ok(data.clone()),
        );
        finish(failure, result)
    }

    fn put(&self, path: &str, data: &[u8]) -> io::Result<()> {
        let failure = self.arrive(Op::Put, path);
        if failure == Some(Failure::Before) {
            return Err(failed());
        }
        let now = self.clock.now_ms();
        self.state()
            .objects
            .insert(path.to_owned(), (data.to_vec(), now));
        finish(failure, Ok(()))
    }

    fn put_if_absent(&self, path: &str, data: &[u8]) -> io::Result<()> {
        let failure = self.arrive(Op::PutIfAbsent, path);
        if failure == Some(Failure::Before) {
            return Err(failed());
        }
        let now = self.clock.now_ms();
        let result = {
            let mut state = self.state();
            if state.objects.contains_key(path) {
                Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    path.to_owned(),
                ))
            } else {
                state.objects.insert(path.to_owned(), (data.to_vec(), now));
                Ok(())
            }
        };
        finish(failure, result)
    }

    fn list(&self, prefix: &str, start_after: Option<&str>) -> io::Result<Vec<ObjectMeta>> {
        let failure = self.arrive(Op::List, prefix);
        if failure == Some(Failure::Before) {
            return Err(failed());
        }
        let found = self
            .state()
            .objects
            .range(prefix.to_owned()..)
            .take_while(|(path, _)| path.starts_with(prefix))
            .filter(|(path, _)| start_after.is_none_or(|after| path.as_str() > after))
            .map(|(path, (data, modified_ms))| ObjectMeta {
                path: path.clone(),
                size: data.len() as u64,
                modified_ms: *modified_ms,
            })
            .collect();
        finish(failure, Ok(found))
    }

    fn delete(&self, path: &str) -> io::Result<()> {
        let failure = self.arrive(Op::Delete, path);
        if failure == Some(Failure::Before) {
            return Err(failed());
        }
        let result = match self.state().objects.remove(path) {
            Some(_) => Ok(()),
            None => Err(io::Error::new(io::ErrorKind::NotFound, path.to_owned())),
        };
        finish(failure, result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn memory() -> Arc<Memory> {
        Arc::new(Memory::new(Arc::new(ManualClock::new(5))))
    }

    #[test]
    fn it_is_a_store() {
        let m = memory();
        m.put("b/1", b"x").unwrap();
        m.put_if_absent("a", b"yy").unwrap();
        let error = m.put_if_absent("a", b"z").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(m.get("a").unwrap(), b"yy");
        let listed = m.list("", None).unwrap();
        assert_eq!(
            listed.iter().map(|o| o.path.as_str()).collect::<Vec<_>>(),
            ["a", "b/1"]
        );
        assert_eq!((listed[0].size, listed[0].modified_ms), (2, 5));
        assert_eq!(m.list("", Some("a")).unwrap().len(), 1);
        assert_eq!(m.list("b/", None).unwrap().len(), 1);
        m.delete("a").unwrap();
        assert_eq!(m.get("a").unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(m.delete("a").unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(m.requests().len(), 10);
    }

    #[test]
    fn failures_come_before_or_after() {
        let m = memory();
        m.fail(|r| r.op == Op::Put, Failure::Before);
        assert!(m.put("a", b"1").is_err());
        assert_eq!(m.peek("a"), None);
        m.fail(|r| r.op == Op::Put, Failure::After);
        assert!(m.put("a", b"1").is_err());
        assert_eq!(m.peek("a"), Some(b"1".to_vec()));
        m.heal();
        assert!(m.put("a", b"2").is_ok());
    }

    #[test]
    fn an_interrupt_runs_once_before_its_request() {
        let m = memory();
        let inner = Arc::clone(&m);
        let runs = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&runs);
        m.interrupt(
            |r| r.is(Op::PutIfAbsent, "v1"),
            move || {
                counted.fetch_add(1, Ordering::SeqCst);
                inner.put_if_absent("v1", b"B").unwrap();
            },
        );
        let error = m.put_if_absent("v1", b"A").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(m.get("v1").unwrap(), b"B");
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert_eq!(m.interrupts_waiting(), 0);
    }
}
