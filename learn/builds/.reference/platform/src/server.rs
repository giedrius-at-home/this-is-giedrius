//! Milestone 6: the server core, arrows (6) and (7): answer a request with a
//! model, saying which version answered, within a deadline, from a bounded
//! queue.
//!
//! The core leaves out the network: requests come in by
//! [`ServerCore::submit`] and are answered by [`ServerCore::drain`], which
//! plays the workers, so that the tests run on a logical clock. Your
//! running server puts HTTP in front of it (or an adapter around "A
//! batching inference server" implements the trait instead).

use std::collections::VecDeque;
use std::sync::Arc;

use crate::error::Error;
use crate::record::{Answer, Outcome, Published, Refusal, Request, STATIONS};
use crate::registry::ModelRegistry;
use crate::week::hour_of_week;

/// How old, from its snapshot's time, a model may be before answers say
/// `stale`: 30 hours, from the snapshot of 00:00 to 06:00 the next day, the
/// time by which the next model was due.
pub const STALE_AFTER_MS: i64 = 30 * 3600 * 1000;

/// How long a refused client should wait, in seconds: `Retry-After: 1`.
pub const RETRY_AFTER_S: u32 = 1;

/// The server's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerConfig {
    /// The most requests that may wait; one more is refused.
    pub queue: usize,
    /// See [`STALE_AFTER_MS`].
    pub stale_after_ms: i64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            queue: 50,
            stale_after_ms: STALE_AFTER_MS,
        }
    }
}

/// The core of the forecast server.
///
/// The contract, which [`crate::contract::server`] checks:
///
/// - until a model is loaded, every request is refused,
///   [`Refusal::NotReady`];
/// - a request is queued if fewer than `queue` wait, and refused at once
///   with [`Refusal::Overloaded`] and a retry-after of [`RETRY_AFTER_S`]
///   otherwise;
/// - `drain(now)` takes every waiting request, oldest first, and gives each
///   exactly one outcome: [`Outcome::TimedOut`] if `now` is past its
///   deadline (it is dropped without its work), [`Outcome::Invalid`] for a
///   station that does not exist, and otherwise an answer from the model
///   in service when the drain began, for the station at
///   [`hour_of_week`] of the requested hour, naming the model's version and
///   the table version it was trained on, `stale` when `now` is more than
///   `stale_after_ms` past the model's snapshot time;
/// - `refresh` loads the registry's newest model when it is another
///   version than the one in service (a rollback included); when the
///   registry fails, it returns the error and the model in service stays.
pub trait ServerCore {
    /// Load the newest model if it is not the one in service. Returns the
    /// version loaded, or `None` if nothing changed.
    fn refresh<R: ModelRegistry + ?Sized>(&mut self, registry: &R) -> Result<Option<u32>, Error>;

    /// Queue a request, or refuse it at once.
    fn submit(&mut self, request: Request) -> Result<(), Refusal>;

    /// Give every waiting request its outcome, in order of arrival.
    fn drain(&mut self, now_ms: i64) -> Vec<Outcome>;

    /// The version in service, if any.
    fn version(&self) -> Option<u32>;

    /// Requests waiting.
    fn queued(&self) -> usize;
}

/// The server core in memory.
#[derive(Debug)]
pub struct Server {
    config: ServerConfig,
    model: Option<Arc<Published>>,
    queue: VecDeque<Request>,
}

impl Server {
    /// A server with no model and an empty queue.
    pub fn new(config: ServerConfig) -> Server {
        Server {
            config,
            model: None,
            queue: VecDeque::new(),
        }
    }
}

impl ServerCore for Server {
    fn refresh<R: ModelRegistry + ?Sized>(&mut self, registry: &R) -> Result<Option<u32>, Error> {
        let Some(newest) = registry.newest()? else {
            return Ok(None);
        };
        if self.version() == Some(newest.version) {
            return Ok(None);
        }
        let version = newest.version;
        // The swap: one whole model out, one whole model in.
        self.model = Some(Arc::new(newest));
        Ok(Some(version))
    }

    fn submit(&mut self, request: Request) -> Result<(), Refusal> {
        if self.model.is_none() {
            return Err(Refusal::NotReady);
        }
        if self.queue.len() >= self.config.queue {
            return Err(Refusal::Overloaded {
                retry_after_s: RETRY_AFTER_S,
            });
        }
        self.queue.push_back(request);
        Ok(())
    }

    fn drain(&mut self, now_ms: i64) -> Vec<Outcome> {
        // Every request of this drain holds the same model, whatever a
        // refresh does meanwhile.
        let model = self.model.clone();
        let mut outcomes = Vec::with_capacity(self.queue.len());
        while let Some(request) = self.queue.pop_front() {
            let outcome = if now_ms > request.deadline_ms {
                Outcome::TimedOut { id: request.id }
            } else if request.station >= STATIONS {
                Outcome::Invalid {
                    id: request.id,
                    reason: format!("no station {}", request.station),
                }
            } else if let Some(published) = &model {
                let hour = hour_of_week(request.hour);
                Outcome::Answered(Answer {
                    id: request.id,
                    station: request.station,
                    hour_of_week: hour,
                    checkins: published.model.forecast(request.station, hour),
                    model: published.version,
                    snapshot: published.lineage.version,
                    stale: now_ms - published.lineage.snapshot_ms > self.config.stale_after_ms,
                })
            } else {
                Outcome::Refused {
                    id: request.id,
                    refusal: Refusal::NotReady,
                }
            };
            outcomes.push(outcome);
        }
        outcomes
    }

    fn version(&self) -> Option<u32> {
        self.model.as_ref().map(|m| m.version)
    }

    fn queued(&self) -> usize {
        self.queue.len()
    }
}
