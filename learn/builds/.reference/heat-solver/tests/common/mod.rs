//! What the milestones' tests share: plates that are the same on every
//! run, a comparison to the bit, a time limit for code that might hang,
//! and a transport that counts the messages a collective sends and the
//! rounds it takes.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use heat_solver::{Edges, Grid, Message, Result, Transport};

/// The limit for code that must finish: far more than it needs, so that
/// a test fails only when the code really waits for ever, never because
/// the machine is busy.
pub const LIMIT: Duration = Duration::from_secs(30);

/// How long code that must hang is watched before the test believes it.
pub const WATCH: Duration = Duration::from_secs(2);

/// Runs `work` on a thread of its own and answers its result, or `None`
/// when it has not finished within `limit`. A thread that has not
/// finished is left behind, blocked; it holds nothing the test needs and
/// does not keep the test program from ending.
pub fn within<R: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> R + Send + 'static,
) -> Option<R> {
    let (done, wait) = mpsc::channel();
    thread::spawn(move || {
        // The receiver may have given up waiting; that is fine.
        let _ = done.send(work());
    });
    match wait.recv_timeout(limit) {
        Ok(result) => Some(result),
        Err(RecvTimeoutError::Timeout) => None,
        Err(RecvTimeoutError::Disconnected) => panic!("the code under test panicked"),
    }
}

/// Numbers that look random and are the same on every run (xorshift64*).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.max(1))
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A temperature from 0 to 100, with every bit of the mantissa used.
    pub fn temperature(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64 * 100.0
    }
}

/// A plate of `rows` × `cols` whose every cell, edges included, looks
/// random: no two cells alike, so a cell read from the wrong place shows.
pub fn random_plate(rows: usize, cols: usize, seed: u64) -> Grid {
    let mut rng = Rng::new(seed);
    let cells = (0..rows * cols).map(|_| rng.temperature()).collect();
    Grid::from_cells(rows, cols, cells)
}

/// The plates the solvers are tried on: the lesson's, one with four
/// different edges, and random ones, tall, wide and the smallest.
pub fn plates() -> Vec<(String, Grid)> {
    let edges = Edges {
        top: 100.0,
        bottom: 20.0,
        left: 75.0,
        right: 0.0,
    };
    vec![
        ("the lesson's 20 × 12 plate".into(), Grid::hot_top(20, 12)),
        (
            "a 9 × 7 plate of four edges".into(),
            Grid::plate(9, 7, edges, 37.5),
        ),
        ("a random 13 × 10 plate".into(), random_plate(13, 10, 1)),
        ("a random 3 × 3 plate".into(), random_plate(3, 3, 2)),
        ("a random 4 × 17 plate".into(), random_plate(4, 17, 3)),
        ("a random 31 × 5 plate".into(), random_plate(31, 5, 4)),
    ]
}

/// Asserts that two plates are the same shape and every cell the same
/// bits, and names the first cell that is not.
pub fn assert_same_bits(have: &Grid, want: &Grid, what: &str) {
    assert_eq!(
        (have.rows(), have.cols()),
        (want.rows(), want.cols()),
        "{what}: the plate has the wrong shape"
    );
    for i in 0..want.rows() {
        for j in 0..want.cols() {
            let (h, w) = (have.get(i, j), want.get(i, j));
            assert!(
                h.to_bits() == w.to_bits(),
                "{what}: cell ({i}, {j}) is {h:e}, the serial solver's is {w:e}"
            );
        }
    }
}

/// One message as the counting transport saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    pub from: usize,
    pub to: usize,
    pub tag: u32,
    /// Its round: one more than the latest round its sender had seen,
    /// in a message it received or one it sent.
    pub round: u32,
}

/// Every message a world of counting transports sent, in the order sent.
pub type Log = Arc<Mutex<Vec<Sent>>>;

/// A transport that wraps another and counts. Each message carries its
/// round in four extra bytes in front of its data, which this transport
/// adds when it delivers and takes off when it hands the message on, so
/// the layer above sees the message as it was sent. A rank's clock is the
/// latest round it has seen; a message it sends is in the round after.
///
/// So rounds are logical, carried in the messages, and do not depend on
/// timing: a broadcast from a root that sends to one rank after another
/// takes P − 1 rounds, and one down a tree, ⌈log₂ P⌉. They count the
/// chain of waiting and nothing else: a rank that has nothing to wait for
/// sends in round 1.
pub struct Counted<T> {
    inner: T,
    clock: u32,
    log: Log,
}

/// Wraps every transport of a world, all writing to one log.
pub fn counted<T: Transport>(world: Vec<T>) -> (Vec<Counted<T>>, Log) {
    let log: Log = Arc::default();
    let world = world
        .into_iter()
        .map(|inner| Counted {
            inner,
            clock: 0,
            log: Arc::clone(&log),
        })
        .collect();
    (world, log)
}

impl<T: Transport> Transport for Counted<T> {
    fn rank(&self) -> usize {
        self.inner.rank()
    }

    fn size(&self) -> usize {
        self.inner.size()
    }

    fn deliver(&mut self, dest: usize, message: Message) -> Result<()> {
        self.clock += 1;
        self.log.lock().unwrap().push(Sent {
            from: self.inner.rank(),
            to: dest,
            tag: message.tag,
            round: self.clock,
        });
        let mut data = self.clock.to_le_bytes().to_vec();
        data.extend_from_slice(&message.data);
        self.inner.deliver(dest, Message { data, ..message })
    }

    fn next(&mut self) -> Result<Message> {
        let mut message = self.inner.next()?;
        let round = u32::from_le_bytes(message.data[..4].try_into().unwrap());
        self.clock = self.clock.max(round);
        message.data.drain(..4);
        Ok(message)
    }
}

/// The largest round in a log, and the number of its messages.
pub fn rounds_and_messages(log: &Log) -> (u32, usize) {
    let log = log.lock().unwrap();
    (log.iter().map(|s| s.round).max().unwrap_or(0), log.len())
}

/// Runs `work` on one thread for each transport and answers their
/// results in rank order, or `None` when they have not all finished
/// within `limit`.
pub fn on_ranks<T, R>(
    world: Vec<T>,
    limit: Duration,
    work: impl Fn(T) -> R + Send + Sync + 'static,
) -> Option<Vec<R>>
where
    T: Transport + 'static,
    R: Send + 'static,
{
    within(limit, move || {
        let work = &work;
        thread::scope(|s| {
            let handles: Vec<_> = world
                .into_iter()
                .map(|t| s.spawn(move || work(t)))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("a rank panicked"))
                .collect()
        })
    })
}
