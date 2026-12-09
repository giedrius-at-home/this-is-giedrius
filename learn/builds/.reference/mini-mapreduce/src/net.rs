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
        DriverConfig {
            deadline: Duration::from_secs(30),
            max_attempts: 4,
        }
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
    addr: SocketAddr,
    registry: Registry,
    config: DriverConfig,
    members: Arc<Members>,
    next_shuffle: AtomicU32,
    accept: Option<JoinHandle<()>>,
}

/// The workers that have registered, numbered in the order they came.
#[derive(Debug, Default)]
struct Members {
    list: Mutex<Vec<Member>>,
    changed: Condvar,
    stopped: AtomicBool,
}

#[derive(Clone, Debug)]
struct Member {
    addr: String,
    lost: bool,
}

impl Members {
    fn list(&self) -> MutexGuard<'_, Vec<Member>> {
        self.list.lock().unwrap_or_else(|e| e.into_inner())
    }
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
        let listener = TcpListener::bind(listen)?;
        let addr = listener.local_addr()?;
        let members = Arc::new(Members::default());
        let accept = {
            let members = Arc::clone(&members);
            thread::spawn(move || accept_workers(&listener, &members))
        };
        Ok(Driver {
            addr,
            registry,
            config,
            members,
            next_shuffle: AtomicU32::new(0),
            accept: Some(accept),
        })
    }

    /// The address workers register at.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Waits until at least `n` workers are registered and not lost.
    ///
    /// # Errors
    ///
    /// [`JobError::NoWorkers`] when there are fewer after `timeout`.
    pub fn wait_for_workers(&self, n: usize, timeout: Duration) -> Result<(), JobError> {
        let live = |list: &Vec<Member>| list.iter().filter(|m| !m.lost).count();
        let list = self.members.list();
        let (list, _) = self
            .members
            .changed
            .wait_timeout_while(list, timeout, |list| live(list) < n)
            .unwrap_or_else(|e| e.into_inner());
        if live(&list) >= n {
            Ok(())
        } else {
            Err(JobError::NoWorkers)
        }
    }

    /// The workers that are not lost, by number, with their addresses.
    pub fn workers(&self) -> Vec<(u32, String)> {
        self.members
            .list()
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.lost)
            .map(|(id, m)| (id as u32, m.addr.clone()))
            .collect()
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
        job.check(&self.registry)?;
        let conf = job.conf(self.next_shuffle.fetch_add(1, Ordering::Relaxed));
        let started = Instant::now();
        let mut run = Run {
            driver: self,
            on_event,
            maps: vec![None; job.splits.len()],
            map_running: vec![false; job.splits.len()],
            reduces: vec![None; job.partitions as usize],
            reduce_running: vec![false; job.partitions as usize],
            failures: HashMap::new(),
            stats: Stats {
                input_bytes: job
                    .splits
                    .iter()
                    .flat_map(|s| &s.records)
                    .map(Record::size)
                    .sum(),
                partition_bytes: vec![0; job.partitions as usize],
                ..Stats::default()
            },
        };
        let (done, results) = mpsc::channel::<(TaskId, u32, Result<Message, String>)>();
        let mut busy = HashSet::new();
        let mut complete = false;
        let mut first_complete = None;
        loop {
            let all_maps = run.maps.iter().all(Option::is_some);
            if all_maps && !complete {
                first_complete.get_or_insert_with(|| started.elapsed());
                (run.on_event)(&Event::MapStageDone);
            }
            complete = all_maps;
            if run.reduces.iter().all(Option::is_some) {
                break;
            }

            for (worker, addr) in self.workers() {
                if busy.contains(&worker) {
                    continue;
                }
                let Some((task, message)) = run.next_task(job, &conf, worker, all_maps) else {
                    break;
                };
                busy.insert(worker);
                let deadline = match task {
                    TaskId::Map(_) => self.config.deadline,
                    TaskId::Reduce(_) => self.config.deadline * 2,
                };
                let done = done.clone();
                thread::spawn(move || {
                    let answer = call(&addr, &message, deadline);
                    // The job may be over, and nobody listening.
                    let _ = done.send((task, worker, answer));
                });
            }
            if busy.is_empty() {
                return Err(JobError::NoWorkers);
            }

            let (task, worker, answer) = results.recv().expect("this thread holds a sender");
            busy.remove(&worker);
            run.answer(task, worker, answer)?;
        }

        run.stats.map_time = first_complete.unwrap_or_default();
        run.stats.reduce_time = started.elapsed().saturating_sub(run.stats.map_time);
        for (_, _, sizes) in run.maps.iter().flatten() {
            for (p, size) in sizes.iter().enumerate() {
                run.stats.partition_bytes[p] += size;
            }
        }
        run.stats.shuffle_bytes = run.stats.partition_bytes.iter().sum();
        Ok(Output {
            partitions: run
                .reduces
                .into_iter()
                .map(Option::unwrap_or_default)
                .collect(),
            stats: run.stats,
        })
    }

    /// Marks `worker` lost. Answers whether it was not already.
    fn lose(&self, worker: u32) -> bool {
        let mut list = self.members.list();
        match list.get_mut(worker as usize) {
            Some(member) if !member.lost => {
                member.lost = true;
                true
            }
            _ => false,
        }
    }

    fn is_lost(&self, worker: u32) -> bool {
        self.members
            .list()
            .get(worker as usize)
            .is_none_or(|m| m.lost)
    }

    fn worker_at(&self, addr: &str) -> Option<u32> {
        let list = self.members.list();
        list.iter().position(|m| m.addr == addr).map(|id| id as u32)
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        self.members.stopped.store(true, Ordering::SeqCst);
        // Wake the thread that waits in `accept`, so that it sees the flag.
        let _ = TcpStream::connect(reachable(self.addr));
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
    }
}

/// The state of one job while it runs.
struct Run<'a> {
    driver: &'a Driver,
    on_event: &'a mut dyn FnMut(&Event),
    /// For each map task, the worker that holds its output, its address
    /// and its block sizes.
    maps: Vec<Option<(u32, String, Vec<u64>)>>,
    map_running: Vec<bool>,
    reduces: Vec<Option<Vec<Record>>>,
    reduce_running: Vec<bool>,
    failures: HashMap<TaskId, u32>,
    stats: Stats,
}

impl Run<'_> {
    /// The next task for `worker`, if there is one to send.
    fn next_task(
        &mut self,
        job: &Job,
        conf: &crate::wire::TaskConf,
        worker: u32,
        all_maps: bool,
    ) -> Option<(TaskId, Message)> {
        if let Some(i) =
            (0..self.maps.len()).find(|&i| self.maps[i].is_none() && !self.map_running[i])
        {
            self.map_running[i] = true;
            self.stats.map_runs += 1;
            (self.on_event)(&Event::MapStarted {
                task: i as u32,
                worker,
            });
            let task = MapTask {
                conf: conf.clone(),
                map: i as u32,
                split: job.splits[i].clone(),
                combiner: job.combiner.clone(),
            };
            return Some((TaskId::Map(i as u32), Message::RunMap(task)));
        }
        if !all_maps {
            return None;
        }
        let p = (0..self.reduces.len())
            .find(|&p| self.reduces[p].is_none() && !self.reduce_running[p])?;
        self.reduce_running[p] = true;
        self.stats.reduce_runs += 1;
        (self.on_event)(&Event::ReduceStarted {
            partition: p as u32,
            worker,
        });
        let blocks = self
            .maps
            .iter()
            .enumerate()
            .filter_map(|(m, output)| {
                let (_, addr, sizes) = output.as_ref()?;
                (sizes[p] > 0).then(|| BlockLocation {
                    map: m as u32,
                    addr: addr.clone(),
                })
            })
            .collect();
        let task = ReduceTask {
            conf: conf.clone(),
            partition: p as u32,
            reduce: job.reduce.clone(),
            blocks,
            deadline_ms: self.driver.config.deadline.as_millis() as u64,
        };
        Some((TaskId::Reduce(p as u32), Message::RunReduce(task)))
    }

    /// Takes in the answer to one task.
    fn answer(
        &mut self,
        task: TaskId,
        worker: u32,
        answer: Result<Message, String>,
    ) -> Result<(), JobError> {
        match task {
            TaskId::Map(i) => self.map_running[i as usize] = false,
            TaskId::Reduce(p) => self.reduce_running[p as usize] = false,
        }
        match (task, answer) {
            (TaskId::Map(i), Ok(Message::MapDone { sizes }))
                if sizes.len() == self.reduces.len() =>
            {
                // An output on a lost worker is as good as gone.
                if !self.driver.is_lost(worker) {
                    let addr = self.driver.members.list()[worker as usize].addr.clone();
                    self.maps[i as usize] = Some((worker, addr, sizes));
                    (self.on_event)(&Event::MapDone { task: i, worker });
                }
                Ok(())
            }
            (TaskId::Reduce(p), Ok(Message::ReduceDone { records })) => {
                self.reduces[p as usize] = Some(records);
                (self.on_event)(&Event::ReduceDone {
                    partition: p,
                    worker,
                });
                Ok(())
            }
            (_, Ok(Message::FetchFailed { map, addr, reason })) => {
                let reason = format!("the block of map task {map} at {addr}: {reason}");
                let fail = self.fail(task, worker, reason);
                if let Some(holder) = self.driver.worker_at(&addr) {
                    self.lose(holder);
                }
                fail
            }
            (_, Ok(Message::TaskFailed { reason })) => self.fail(task, worker, reason),
            (_, Ok(other)) => self.fail(
                task,
                worker,
                format!("an answer that makes no sense: {other:?}"),
            ),
            (_, Err(reason)) => {
                let fail = self.fail(task, worker, reason);
                self.lose(worker);
                fail
            }
        }
    }

    /// Counts a failed attempt, and fails the job if it was the last.
    fn fail(&mut self, task: TaskId, worker: u32, reason: String) -> Result<(), JobError> {
        let attempts = self.failures.entry(task).or_default();
        *attempts += 1;
        let attempts = *attempts;
        (self.on_event)(&Event::TaskFailed {
            task,
            worker,
            reason: reason.clone(),
        });
        if attempts >= self.driver.config.max_attempts {
            return Err(JobError::TaskFailed {
                task,
                attempts,
                reason,
            });
        }
        Ok(())
    }

    /// Loses `worker`, and with it every map output it holds.
    fn lose(&mut self, worker: u32) {
        if !self.driver.lose(worker) {
            return;
        }
        (self.on_event)(&Event::WorkerLost { worker });
        for (i, output) in self.maps.iter_mut().enumerate() {
            if output
                .as_ref()
                .is_some_and(|(holder, _, _)| *holder == worker)
            {
                *output = None;
                (self.on_event)(&Event::MapOutputLost {
                    task: i as u32,
                    worker,
                });
            }
        }
    }
}

/// Registers workers until the driver stops.
fn accept_workers(listener: &TcpListener, members: &Members) {
    for stream in listener.incoming() {
        if members.stopped.load(Ordering::SeqCst) {
            break;
        }
        let Ok(mut stream) = stream else { continue };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let Ok(Message::Register { addr }) = read_message(&mut stream) else {
            continue;
        };
        let mut list = members.list();
        let worker = list.len() as u32;
        list.push(Member { addr, lost: false });
        // A worker that does not hear its number does not count.
        if write_message(&mut stream, &Message::Registered { worker }).is_err() {
            list[worker as usize].lost = true;
        }
        drop(list);
        members.changed.notify_all();
    }
}

/// Sends `message` to the server at `addr` on a new connection and reads
/// its answer, waiting at most `deadline` for each step.
fn call(addr: &str, message: &Message, deadline: Duration) -> Result<Message, String> {
    let target = addr
        .to_socket_addrs()
        .map_err(|e| format!("{addr}: {e}"))?
        .next()
        .ok_or_else(|| format!("{addr} is no address"))?;
    let mut stream =
        TcpStream::connect_timeout(&target, deadline).map_err(|e| format!("{addr}: {e}"))?;
    let _ = stream.set_nodelay(true);
    stream
        .set_read_timeout(Some(deadline))
        .and_then(|()| stream.set_write_timeout(Some(deadline)))
        .map_err(|e| format!("{addr}: {e}"))?;
    write_message(&mut stream, message).map_err(|e| format!("{addr}: {e}"))?;
    read_message(&mut stream).map_err(|e| format!("{addr}: {e}"))
}

/// An address this process can connect to: a listener on every address
/// (`0.0.0.0`) is reached at 127.0.0.1.
fn reachable(addr: SocketAddr) -> SocketAddr {
    let mut addr = addr;
    if addr.ip().is_unspecified() {
        addr.set_ip([127, 0, 0, 1].into());
    }
    addr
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
    id: u32,
    addr: SocketAddr,
    state: Arc<WorkerState>,
    accept: Mutex<Option<JoinHandle<()>>>,
}

#[derive(Debug)]
struct WorkerState {
    dir: PathBuf,
    registry: Registry,
    life: Mutex<Life>,
    changed: Condvar,
    open: Mutex<HashMap<u64, TcpStream>>,
    next: AtomicU64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Life {
    Up,
    Hung,
    Dead,
}

impl WorkerState {
    fn life(&self) -> MutexGuard<'_, Life> {
        self.life.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether the worker is dead. A hung worker waits here until it is
    /// killed: it never answers again.
    fn gone(&self) -> bool {
        let life = self.life();
        let life = self
            .changed
            .wait_while(life, |life| *life == Life::Hung)
            .unwrap_or_else(|e| e.into_inner());
        *life == Life::Dead
    }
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
    fs::create_dir_all(&config.dir)?;
    let listener = TcpListener::bind(&config.listen)?;
    let addr = listener.local_addr()?;
    let advertised = config.advertise.clone().unwrap_or_else(|| addr.to_string());

    let mut driver = TcpStream::connect(&config.driver)?;
    driver.set_read_timeout(Some(Duration::from_secs(10)))?;
    write_message(&mut driver, &Message::Register { addr: advertised })
        .map_err(io::Error::other)?;
    let id = match read_message(&mut driver) {
        Ok(Message::Registered { worker }) => worker,
        Ok(other) => return Err(io::Error::other(format!("the driver answered {other:?}"))),
        Err(error) => return Err(io::Error::other(error)),
    };

    let state = Arc::new(WorkerState {
        dir: config.dir,
        registry: config.registry,
        life: Mutex::new(Life::Up),
        changed: Condvar::new(),
        open: Mutex::new(HashMap::new()),
        next: AtomicU64::new(0),
    });
    let accept = {
        let state = Arc::clone(&state);
        thread::spawn(move || serve(&listener, &state))
    };
    Ok(WorkerHandle {
        id,
        addr,
        state,
        accept: Mutex::new(Some(accept)),
    })
}

impl WorkerHandle {
    /// The number the driver gave this worker.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The address the worker listens on.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Kills the worker, as if its machine had gone: from the moment this
    /// returns it accepts no connection, every connection it had open is
    /// closed, and no request it was serving is ever answered. Its files
    /// stay on disk, but nobody can fetch them. Killing a dead worker does
    /// nothing.
    pub fn kill(&self) {
        {
            let mut life = self.state.life();
            if *life == Life::Dead {
                return;
            }
            *life = Life::Dead;
        }
        self.state.changed.notify_all();
        for stream in self
            .state
            .open
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
        {
            let _ = stream.shutdown(Shutdown::Both);
        }
        // Wake the thread that waits in `accept`, so that it sees the worker
        // is dead and drops the listener.
        let _ = TcpStream::connect(reachable(self.addr));
        let accept = self.accept.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(accept) = accept {
            let _ = accept.join();
        }
    }

    /// Makes the worker stop answering, as a machine that is overloaded or
    /// cut off from the network: it still accepts connections and reads
    /// requests, and answers none of them, until it is killed.
    pub fn hang(&self) {
        let mut life = self.state.life();
        if *life == Life::Up {
            *life = Life::Hung;
        }
    }

    /// Waits until the worker is killed.
    pub fn wait(&self) {
        let life = self.state.life();
        let _dead = self
            .state
            .changed
            .wait_while(life, |life| *life != Life::Dead)
            .unwrap_or_else(|e| e.into_inner());
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Accepts connections until the worker is killed.
fn serve(listener: &TcpListener, state: &Arc<WorkerState>) {
    for stream in listener.incoming() {
        if *state.life() == Life::Dead {
            break;
        }
        let Ok(stream) = stream else { continue };
        let id = state.next.fetch_add(1, Ordering::Relaxed);
        if let Ok(copy) = stream.try_clone() {
            state
                .open
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id, copy);
        }
        // The worker may have been killed while the copy went in.
        if *state.life() == Life::Dead {
            let _ = stream.shutdown(Shutdown::Both);
        }
        let state = Arc::clone(state);
        thread::spawn(move || {
            answer_requests(stream, &state);
            state
                .open
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
        });
    }
}

/// Answers the requests of one connection, one after the other.
fn answer_requests(mut stream: TcpStream, state: &WorkerState) {
    let _ = stream.set_nodelay(true);
    while let Ok(request) = read_message(&mut stream) {
        if state.gone() {
            return;
        }
        let answer = answer(state, request);
        // A machine that has gone sends nothing, even a finished answer.
        if state.gone() {
            return;
        }
        match write_message(&mut stream, &answer) {
            Ok(()) => {}
            Err(WireError::Oversized { len, max }) => {
                let reason = format!("the answer of {len} bytes is over the frame limit of {max}");
                let _ = write_message(&mut stream, &Message::TaskFailed { reason });
            }
            Err(_) => return,
        }
    }
}

/// The answer to one request.
fn answer(state: &WorkerState, request: Message) -> Message {
    match request {
        Message::RunMap(task) => match run_map_task(&state.dir, &task, &state.registry) {
            Ok(output) => Message::MapDone {
                sizes: output.sizes,
            },
            Err(error) => Message::TaskFailed {
                reason: error.to_string(),
            },
        },
        Message::RunReduce(task) => {
            let deadline = Duration::from_millis(task.deadline_ms.max(1));
            let (shuffle, partition) = (task.conf.shuffle, task.partition);
            let mut fetch =
                |location: &BlockLocation| fetch_block(location, shuffle, partition, deadline);
            match run_reduce_task(&state.dir, &task, &state.registry, &mut fetch) {
                Ok(records) => Message::ReduceDone { records },
                Err(TaskError::Fetch { map, addr, reason }) => {
                    Message::FetchFailed { map, addr, reason }
                }
                Err(error) => Message::TaskFailed {
                    reason: error.to_string(),
                },
            }
        }
        Message::Fetch {
            shuffle,
            map,
            partition,
        } => match read_block(&state.dir, shuffle, map, partition) {
            Ok(bytes) => Message::Block { bytes },
            Err(error) => Message::NoBlock {
                reason: error.to_string(),
            },
        },
        other => Message::TaskFailed {
            reason: format!("a worker does not answer {other:?}"),
        },
    }
}

/// Fetches one block from the worker that holds it.
fn fetch_block(
    location: &BlockLocation,
    shuffle: u32,
    partition: u32,
    deadline: Duration,
) -> Result<Vec<u8>, TaskError> {
    let failed = |reason: String| TaskError::Fetch {
        map: location.map,
        addr: location.addr.clone(),
        reason,
    };
    let request = Message::Fetch {
        shuffle,
        map: location.map,
        partition,
    };
    match call(&location.addr, &request, deadline) {
        Ok(Message::Block { bytes }) => Ok(bytes),
        Ok(Message::NoBlock { reason }) => Err(failed(reason)),
        Ok(other) => Err(failed(format!("an answer that makes no sense: {other:?}"))),
        Err(reason) => Err(failed(reason)),
    }
}
