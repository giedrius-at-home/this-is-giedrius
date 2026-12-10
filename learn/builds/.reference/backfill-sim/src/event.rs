//! Milestone 1: the event queue.
//!
//! A discrete-event simulation jumps from one event to the next. The
//! queue gives events back in this order, which the simulator relies on
//! and the tests check:
//!
//! 1. the earlier time first;
//! 2. at the same time, by [`Kind`]: every `Finish`, then every `Wake`,
//!    then every `Submit`, so that a node freed in a second is free for a
//!    job that arrives in that same second;
//! 3. at the same time and kind, the lower job id first.
//!
//! Two equal events are both kept, and both come back.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::Time;

/// What happens. The order of the variants is the order within a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A running job ends: its run is over, or its limit is reached.
    Finish,
    /// Nothing but a reason to run a pass: an advance reservation starts
    /// or ends (milestone 7).
    Wake,
    /// A job arrives in the queue.
    Submit,
}

/// One event: when, what, and which job (0 for a `Wake`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub time: Time,
    pub kind: Kind,
    pub job: u64,
}

/// Events, given back in order.
#[derive(Clone, Debug, Default)]
pub struct EventQueue {
    heap: BinaryHeap<Reverse<(Time, Kind, u64)>>,
}

impl EventQueue {
    pub fn new() -> EventQueue {
        EventQueue::default()
    }

    pub fn push(&mut self, event: Event) {
        self.heap.push(Reverse((event.time, event.kind, event.job)));
    }

    /// The first event, removed.
    pub fn pop(&mut self) -> Option<Event> {
        self.heap
            .pop()
            .map(|Reverse((time, kind, job))| Event { time, kind, job })
    }

    /// The time of the first event, if there is one.
    pub fn peek_time(&self) -> Option<Time> {
        self.heap.peek().map(|Reverse((time, _, _))| *time)
    }

    pub fn len(&self) -> usize {
        self.heap.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }
}
