//! Milestones 5 and 6: a driver and workers over TCP, and what the
//! driver does when a worker is lost.
//!
//! # The cluster
//!
//! A worker listens on an address of its own, registers with the driver
//! ([`crate::wire`] has every message and conversation), and from then on
//! answers requests: the driver's `RunMap` and `RunReduce`, and other
//! workers' `Fetch` for a block of a map output on its disk. Each
//! connection it accepts is served on a thread of its own, one request
//! after the other until the other side closes it.
//!
//! The driver runs a job as two **stages**, as Spark does across a
//! shuffle (the lesson *Narrow and wide dependencies*): first a map task
//! for every split, then, once every map output is there, a reduce task
//! for every partition. The shuffle is a barrier: no reduce task starts
//! while a map output is missing. Each worker runs one task at a time;
//! the driver sends a task to every idle worker it believes alive, the
//! missing map tasks first in the order of their numbers, then the reduce
//! tasks in the order of theirs. A reduce task is told where every block
//! of its partition is that is not empty, in the order of the map tasks.
//!
//! # Losing a worker
//!
//! The driver keeps no copy of a map output: it is on the disk of the
//! worker that wrote it, and nowhere else. What it keeps is how to make
//! it again, the split and the map function: the **lineage** of the
//! lesson *Fault tolerance by lineage*. A worker is **lost** when the
//! driver cannot connect to it, when a connection to it closes before its
//! answer, when it has not answered within the deadline, or when a reduce
//! task reports that it could not fetch a block from it. Then, at once:
//!
//! - the worker is never sent a task again;
//! - every map output on it is forgotten, and its map task becomes
//!   missing again, to be run on another worker (the reduce stage waits
//!   for it, since the shuffle is a barrier);
//! - the task that failed is sent again later, to another worker.
//!
//! So exactly the map tasks whose outputs were lost run again, each
//! once, and no other. A map output that arrives from a worker already
//! lost is not used. The result is the same, byte for byte, as without
//! the loss, because every task computes the same records from the same
//! input in the same order, wherever it runs.
//!
//! Every attempt of a task that does not succeed counts against it,
//! whatever the reason; when one task has failed
//! [`DriverConfig::max_attempts`] times the job fails with
//! [`JobError::TaskFailed`]. Spark is finer: `spark.task.maxFailures`
//! (4) counts only a task's own consecutive failures, and a fetch
//! failure reruns the map stage instead, up to
//! `spark.stage.maxConsecutiveAttempts` (4) times. When work is left and no worker, the job fails with
//! [`JobError::NoWorkers`].

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::job::{Job, JobError, Output, Registry, Stats, TaskError, TaskId};
use crate::map_side::run_map_task;
use crate::record::{Record, WireError};
use crate::reduce_side::{read_block, run_reduce_task};
use crate::wire::{BlockLocation, MapTask, Message, ReduceTask, read_message, write_message};

/// How the driver treats its workers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriverConfig {
    /// How long the driver waits for a map task's answer, and a reduce
    /// task for each block it fetches. A reduce task, which may itself
    /// wait this long for a block, is given twice as long. A worker that
    /// takes longer is lost.
    pub deadline: Duration,
    /// How many failed attempts of one task fail the job.
    pub max_attempts: u32,
}

impl Default for DriverConfig {
    /// A deadline of 30 seconds and 4 attempts.
    fn default() -> DriverConfig {
        todo!()
    }
}

/// What happened while a job ran, in the order the driver saw it. The
/// driver calls the function given to [`Driver::run`] with each event on
/// its own thread, and goes on only when it returns, so a test can act at
/// an exact moment of the job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Map task `task` was sent to `worker`.
    MapStarted { task: u32, worker: u32 },
    /// Map task `task` finished, and its output is on `worker`.
    MapDone { task: u32, worker: u32 },
    /// Every map output of the job is there, and the reduce stage may
    /// start. After outputs were lost, this comes again when they have
    /// been made again.
    MapStageDone,
    /// Reduce task `partition` was sent to `worker`.
    ReduceStarted { partition: u32, worker: u32 },
    /// Reduce task `partition` finished on `worker`, and the driver has its
    /// records.
    ReduceDone { partition: u32, worker: u32 },
    /// An attempt of `task` on `worker` failed, for `reason`.
    TaskFailed {
        task: TaskId,
        worker: u32,
        reason: String,
    },
    /// The driver will send `worker` nothing again.
    WorkerLost { worker: u32 },
    /// Map task `task`'s output was on `worker`, which is lost, and the task
    /// is missing again.
    MapOutputLost { task: u32, worker: u32 },
}

/// The driver: it accepts workers and runs jobs on them.
///
/// Dropping it stops it accepting workers.
#[derive(Debug)]
pub struct Driver {
    // Yours to choose: the listener's thread, the list of workers (shared
    // with that thread), the registry, the configuration, the next shuffle
    // number.
}

impl Driver {
    /// A driver listening for workers on `listen` (`"127.0.0.1:0"` for a
    /// port the system chooses), which knows the functions of `registry`.
    ///
    /// A worker counts as registered once it has been given its number.
    /// Workers are numbered 0, 1, 2 … in the order they register.
    ///
    /// # Errors
    ///
    /// When the address cannot be listened on.
    pub fn bind(listen: &str, registry: Registry, config: DriverConfig) -> io::Result<Driver> {
        todo!()
    }

    /// The address workers register at.
    pub fn addr(&self) -> SocketAddr {
        todo!()
    }

    /// Waits until at least `n` workers are registered and not lost.
    ///
    /// # Errors
    ///
    /// [`JobError::NoWorkers`] when there are fewer after `timeout`.
    pub fn wait_for_workers(&self, n: usize, timeout: Duration) -> Result<(), JobError> {
        todo!()
    }

    /// The workers that are not lost, by number, with their addresses.
    pub fn workers(&self) -> Vec<(u32, String)> {
        todo!()
    }

    /// Runs `job` on the workers, and calls `on_event` with every
    /// [`Event`]. The output is equal to [`crate::run_local`]'s. A worker
    /// lost during one job stays lost for the next.
    ///
    /// The driver numbers its runs 0, 1, 2 …, and a run's number is the
    /// shuffle number of its tasks, so the files of a driver's first job
    /// are named `shuffle_0_…`.
    ///
    /// # Errors
    ///
    /// What [`Job::check`] finds, before any task is sent;
    /// [`JobError::TaskFailed`] when a task has failed
    /// `config.max_attempts` times; [`JobError::NoWorkers`] when work is
    /// left and no worker is.
    pub fn run(&self, job: &Job, on_event: &mut dyn FnMut(&Event)) -> Result<Output, JobError> {
        todo!()
    }
}

/// How a worker is started.
#[derive(Clone, Debug)]
pub struct WorkerConfig {
    /// The driver's address.
    pub driver: String,
    /// The address to listen on: `"127.0.0.1:0"` for a port the system
    /// chooses, `"0.0.0.0:7071"` to be reached from other machines.
    pub listen: String,
    /// The address to give the driver and the other workers, when it is
    /// not the one listened on (a listener on `0.0.0.0` must be reached at
    /// the machine's own address). `None` gives the listener's.
    pub advertise: Option<String>,
    /// The directory for this worker's shuffle files, made if it is
    /// missing.
    pub dir: PathBuf,
    /// The same functions as the driver's.
    pub registry: Registry,
}

/// A running worker, and the means to stop it.
///
/// Dropping the handle kills the worker.
#[derive(Debug)]
pub struct WorkerHandle {
    // Yours to choose: the worker's number and address, and what its
    // threads share: whether it is up, hung or dead, its open connections,
    // its directory and registry, and the thread that accepts connections.
}

/// Starts a worker: listens on `config.listen`, registers with the
/// driver, and serves requests on threads of its own until it is killed.
/// Returns once the driver has given the worker its number.
///
/// # Errors
///
/// When the directory cannot be made, the address cannot be listened on,
/// or the driver cannot be reached or does not answer `Registered`.
pub fn start_worker(config: WorkerConfig) -> io::Result<WorkerHandle> {
    todo!()
}

impl WorkerHandle {
    /// The number the driver gave this worker.
    pub fn id(&self) -> u32 {
        todo!()
    }

    /// The address the worker listens on.
    pub fn addr(&self) -> SocketAddr {
        todo!()
    }

    /// Kills the worker, as if its machine had gone: from the moment this
    /// returns it accepts no connection, every connection it had open is
    /// closed, and no request it was serving is ever answered. Its files
    /// stay on disk, but nobody can fetch them. Killing a dead worker does
    /// nothing.
    pub fn kill(&self) {
        todo!()
    }

    /// Makes the worker stop answering, as a machine that is overloaded or
    /// cut off from the network: it still accepts connections and reads
    /// requests, and answers none of them, until it is killed.
    pub fn hang(&self) {
        todo!()
    }

    /// Waits until the worker is killed.
    pub fn wait(&self) {
        todo!()
    }
}
