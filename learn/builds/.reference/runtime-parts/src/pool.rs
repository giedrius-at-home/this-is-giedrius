//! A thread pool: a fixed number of worker threads that take jobs from a
//! queue, so that a task costs a push and a pop and not the start of a
//! thread.

use std::collections::VecDeque;
use std::fmt;
use std::mem::{self, MaybeUninit};
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use crate::queue::Mpmc;

/// What a worker runs: a closure that is called once, on another thread,
/// at some later time.
type Job = Box<dyn FnOnce() + Send + 'static>;

/// A fixed number of worker threads and a queue of jobs.
///
/// - **Workers.** `new(n)` starts `n` threads, named `worker-0` to
///   `worker-{n-1}` (the name is what a debugger shows, and `top -H` on Linux).
///   Every job runs on one of them, never on the thread that submitted
///   it, and up to `n` jobs run at the same time: a worker must not hold
///   the queue's lock while it runs a job.
/// - **Order.** Jobs leave the queue in the order they entered it.
/// - **Sleeping.** A worker with nothing to do waits on a `Condvar`. It
///   does not spin and it does not poll.
/// - **Panics.** A job that panics does not take its worker with it. The
///   panic is caught, counted ([`ThreadPool::panicked`]), and the worker
///   takes the next job. That holds even when the value the job
///   panicked with panics again as it is dropped.
/// - **Shutdown.** Dropping the pool lets the workers finish every job
///   that was submitted, the queued ones included, then joins them. When
///   `drop` returns, no thread of the pool is left. You write the `Drop`.
///
/// A pool is `Send` and `Sync`: jobs can be submitted through a `&`
/// from several threads at once.
pub struct ThreadPool {
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

/// What the pool's handle and its workers share.
struct Shared {
    state: Mutex<State>,
    /// Signalled when a job is queued and when the pool shuts down.
    work: Condvar,
    /// Signalled when `pending` reaches zero.
    idle: Condvar,
    /// The queue of the pool that [`ThreadPool::lock_free`] makes. When
    /// it is `None`, the queue is the `VecDeque` in `state`.
    lock_free: Option<Mpmc<Job>>,
    /// Jobs submitted and not yet finished: queued or running.
    pending: AtomicUsize,
    /// Jobs that ended in a panic.
    panicked: AtomicUsize,
}

struct State {
    queue: VecDeque<Job>,
    shutdown: bool,
}

impl ThreadPool {
    /// A pool of `workers` threads with an unbounded queue behind a
    /// `Mutex`.
    ///
    /// # Panics
    ///
    /// When `workers` is 0, with a message that contains
    /// "at least one worker".
    pub fn new(workers: usize) -> ThreadPool {
        ThreadPool::start(workers, None)
    }

    /// Milestone 7: a pool whose queue is an [`Mpmc`] with room for
    /// `capacity` jobs (rounded as [`Mpmc::new`] rounds it). Everything
    /// said of the pool above holds for this one too, and the workers
    /// still sleep on a `Condvar` when the queue is empty: only the queue
    /// itself is taken out from under the `Mutex`.
    ///
    /// When the queue is full, [`ThreadPool::execute`] waits for room. It
    /// never drops a job and never runs it on the caller.
    ///
    /// The thing to get right is the lost wake-up: a worker finds the
    /// queue empty and is about to sleep, a job is pushed and its wake-up
    /// call finds nobody waiting, and the worker then sleeps beside a
    /// queue that is not empty. A queue under the `Mutex` cannot do this.
    /// A queue outside it can, unless the last look at the queue and the
    /// going to sleep are one step as far as the caller of `execute` can
    /// tell.
    ///
    /// # Panics
    ///
    /// When `workers` is 0, as [`ThreadPool::new`] does, and when
    /// `capacity` is 0, as [`Mpmc::new`] does.
    ///
    /// [`Mpmc`]: crate::queue::Mpmc
    /// [`Mpmc::new`]: crate::queue::Mpmc::new
    pub fn lock_free(workers: usize, capacity: usize) -> ThreadPool {
        ThreadPool::start(workers, Some(Mpmc::new(capacity)))
    }

    fn start(workers: usize, lock_free: Option<Mpmc<Job>>) -> ThreadPool {
        assert!(workers > 0, "a pool needs at least one worker");
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                queue: VecDeque::new(),
                shutdown: false,
            }),
            work: Condvar::new(),
            idle: Condvar::new(),
            lock_free,
            pending: AtomicUsize::new(0),
            panicked: AtomicUsize::new(0),
        });
        let workers = (0..workers)
            .map(|number| {
                let shared = Arc::clone(&shared);
                thread::Builder::new()
                    .name(format!("worker-{number}"))
                    .spawn(move || shared.work())
                    .expect("the system starts a thread")
            })
            .collect();
        ThreadPool { shared, workers }
    }

    /// How many worker threads the pool has.
    pub fn workers(&self) -> usize {
        self.workers.len()
    }

    /// Queue `job`. It runs once, on a worker, some time after this call
    /// returns.
    pub fn execute<F>(&self, job: F)
    where
        F: FnOnce() + Send + 'static,
    {
        self.shared.submit(Box::new(job));
    }

    /// Block until the pool is idle: no job queued and none running.
    /// Jobs that end in a panic count as finished. On an idle pool it
    /// returns at once, and the pool can be used again afterwards.
    ///
    /// "The queue is empty" is not "idle": the last jobs are still
    /// running when the queue empties.
    ///
    /// When it returns, the caller sees everything those jobs did, as
    /// after a `join`: every job's end must happen before the return, not
    /// only the last one's. A count of running jobs that is read and
    /// written with `Relaxed` does not give that, even where a lock makes
    /// sure that no wake-up is lost.
    pub fn wait(&self) {
        let mut state = self.shared.lock();
        // The count is read with the lock held, and with `Acquire`; see
        // `Shared::finished` for both.
        while self.shared.pending.load(Ordering::Acquire) > 0 {
            state = self
                .shared
                .idle
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// How many jobs given to [`ThreadPool::execute`] have ended in a
    /// panic since the pool was made.
    pub fn panicked(&self) -> usize {
        self.shared.panicked.load(Ordering::Relaxed)
    }

    /// Milestone 5: call `f` on every item, on the workers, and answer
    /// the results in the order of the items. It returns when all of
    /// them are done.
    ///
    /// Nothing here is `'static`: the items, the closure and the results
    /// may all borrow from the caller's stack, as with `thread::scope`.
    /// The pool's jobs are `'static`, so somewhere inside, a lifetime has
    /// to be erased with `unsafe`. What makes that sound is one
    /// invariant, and the whole function exists to keep it:
    ///
    /// > When `map` returns **or unwinds**, no job it submitted will
    /// > touch anything borrowed again.
    ///
    /// So it waits for every job even when one of them panics, and the
    /// last thing a job does before the caller may go on must not be a
    /// use of the caller's stack.
    ///
    /// Miri may ask for more than that. A job that still holds the
    /// borrowed closure and item as plain captured fields at that last
    /// moment holds references that the rules it checks want valid until
    /// the job's call ends, used or not. `std::thread::scope` meets the
    /// same rule by keeping its closure in a wrapper that promises
    /// nothing about its contents; a `MaybeUninit` that the job empties
    /// as its first step does the same here.
    ///
    /// - An empty `items` answers an empty `Vec`.
    /// - If `f` panics for an item, every other item is still processed,
    ///   and then the panic is resumed on the caller with the payload of
    ///   the panicking item (`panic::resume_unwind`). If several items
    ///   panic, the one that comes first in `items` wins. Such a panic is
    ///   the caller's and is **not** counted by
    ///   [`ThreadPool::panicked`].
    /// - Do not call it from inside a job of the same pool: the job would
    ///   wait for work that needs the worker it is occupying.
    pub fn map<T, R, F>(&self, items: Vec<T>, f: F) -> Vec<R>
    where
        T: Send,
        R: Send,
        F: Fn(T) -> R + Sync,
    {
        let batch = Arc::new(Batch {
            slots: Mutex::new(Slots {
                results: items.iter().map(|_| None).collect(),
                left: items.len(),
            }),
            done: Condvar::new(),
        });
        let f = &f;
        for (index, item) in items.into_iter().enumerate() {
            let batch = Arc::clone(&batch);
            // The borrows travel inside a `MaybeUninit`. A closure that
            // held `f` and `item` as plain fields would still hold them,
            // as arguments of its own call, in the moment after it has
            // released the batch's lock, when the caller may already have
            // returned. It would never use them there, but the rules that
            // Miri checks (Stacked and Tree Borrows) ask a reference that
            // came in as an argument to stay valid until the call ends.
            // A `MaybeUninit` promises nothing about its contents, and
            // std's scoped threads hide their closure the same way.
            let work = MaybeUninit::new((f, item));
            let job: Box<dyn FnOnce() + Send + '_> = Box::new(move || {
                // SAFETY: initialised two lines above and read once, here:
                // a job is an `FnOnce`. (A job that never ran would leak
                // its item; the pool runs every job.)
                let (f, item) = unsafe { work.assume_init() };
                let result = panic::catch_unwind(AssertUnwindSafe(move || f(item)));
                // From here on the job touches only the batch, which
                // lives on the heap for as long as any job holds it. The
                // caller is woken under the lock and cannot go on before
                // the lock is released, and after that this job uses
                // nothing that the caller's stack owns, and holds no
                // reference to it that the compiler may assume is valid.
                let mut slots = batch.lock();
                slots.results[index] = Some(result);
                slots.left -= 1;
                if slots.left == 0 {
                    batch.done.notify_one();
                }
            });
            // SAFETY: this only changes the lifetime in the type, to the
            // `'static` that a job of the pool must have. The job borrows
            // `f`, and its item and result may hold borrows too. They
            // stay valid because this function does not return, and does
            // not unwind, before every job has stored its result: the
            // wait below has no path around it (submitting cannot panic,
            // a poisoned lock is entered all the same), a job's own panic
            // is caught inside the job, and a pool runs every job it was
            // given before it shuts down, which it cannot do while
            // `&self` is borrowed here.
            let job: Job = unsafe { mem::transmute(job) };
            self.shared.submit(job);
        }

        let mut slots = batch.lock();
        while slots.left > 0 {
            slots = batch
                .done
                .wait(slots)
                .unwrap_or_else(PoisonError::into_inner);
        }
        // Take the results out: whatever is still inside the batch when
        // a worker drops the last handle to it must hold nothing borrowed.
        let results = mem::take(&mut slots.results);
        drop(slots);

        let mut values = Vec::with_capacity(results.len());
        let mut first_panic = None;
        for result in results {
            match result.expect("every job stored its result") {
                Ok(value) => values.push(value),
                Err(payload) => {
                    first_panic.get_or_insert(payload);
                }
            }
        }
        if let Some(payload) = first_panic {
            panic::resume_unwind(payload);
        }
        values
    }
}

impl Drop for ThreadPool {
    fn drop(&mut self) {
        self.shared.lock().shutdown = true;
        self.shared.work.notify_all();
        for worker in self.workers.drain(..) {
            // A worker catches the panics of its jobs, and of the values
            // they panicked with, so it does not end in one.
            let _ = worker.join();
        }
    }
}

impl fmt::Debug for ThreadPool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ThreadPool")
            .field("workers", &self.workers.len())
            .field("lock_free", &self.shared.lock_free.is_some())
            .finish_non_exhaustive()
    }
}

impl Shared {
    /// The state, locked. No job runs while the lock is held, so a panic
    /// cannot poison it; if something else did, the state is still good.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A worker's life: take a job, run it, and again.
    fn work(&self) {
        while let Some(job) = self.next() {
            if let Err(payload) = panic::catch_unwind(AssertUnwindSafe(job)) {
                self.panicked.fetch_add(1, Ordering::Relaxed);
                // Dropping what the job panicked with runs code that is
                // not ours, and it may panic too. Uncaught, that would end
                // this worker with the job still counted as pending, and
                // `wait` would never return. What a second panic carries
                // is not dropped at all: it could go on like this.
                if let Err(second) = panic::catch_unwind(AssertUnwindSafe(move || drop(payload))) {
                    mem::forget(second);
                }
            }
            self.finished();
        }
    }

    /// The next job, sleeping until there is one. `None` when the pool
    /// is shutting down and the queue is empty.
    fn next(&self) -> Option<Job> {
        // While there is work, the lock-free pool never takes the lock.
        if let Some(queue) = &self.lock_free
            && let Some(job) = queue.pop()
        {
            return Some(job);
        }
        let mut state = self.lock();
        loop {
            // The lock-free queue is looked at once more with the lock
            // held. `submit` takes the lock between its push and its
            // wake-up call, so that call comes either before this look
            // or after this thread is waiting, never in between. Without
            // this, a job pushed between the look and the wait would be
            // missed.
            //
            // The look may still answer `None` with a finished push in
            // the queue: `Mpmc::pop` stops at an earlier push that has
            // its place and has not written its value yet. That job is
            // not lost. The earlier push will pass the lock and make its
            // own wake-up call, and a worker that wakes pops until the
            // queue answers `None`.
            let job = match &self.lock_free {
                Some(queue) => queue.pop(),
                None => state.queue.pop_front(),
            };
            if job.is_some() {
                return job;
            }
            if state.shutdown {
                return None;
            }
            state = self
                .work
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Queue a job and wake a worker for it.
    fn submit(&self, job: Job) {
        // Counted before it is queued: a worker may finish it at once.
        self.pending.fetch_add(1, Ordering::Relaxed);
        match &self.lock_free {
            None => self.lock().queue.push_back(job),
            Some(queue) => {
                let mut job = job;
                while let Err(back) = queue.push(job) {
                    // Full: the workers are behind. Let them run.
                    job = back;
                    thread::yield_now();
                }
                // Passing through the lock puts this push before or
                // after a worker's last look at the queue, never in the
                // middle of its going to sleep (see `next`).
                drop(self.lock());
            }
        }
        self.work.notify_one();
    }

    /// A job has ended. Wake those in `wait` if it was the last.
    fn finished(&self) {
        // Two things are needed, and they have two answers.
        //
        // No lost wake-up: that is the lock. `wait` reads the count with
        // the lock held, and this thread takes the lock after its
        // subtraction and before its call: so either `wait` reads the
        // new count, or it is already waiting when the call comes.
        //
        // What the jobs did must be visible after `wait`: that is the
        // ordering. Only the last job passes the lock, so the lock orders
        // only the last job before the return. With `AcqRel` each
        // subtraction acquires what the one before it released, and the
        // `Acquire` load in `wait` that reads zero acquires the last: a
        // chain from every job's end to the caller. With `Relaxed` a
        // caller could read a stale `panicked`, or a stale counter of
        // its own, after `wait` returned.
        if self.pending.fetch_sub(1, Ordering::AcqRel) == 1 {
            drop(self.lock());
            self.idle.notify_all();
        }
    }
}

/// The results of one call of [`ThreadPool::map`], shared by its jobs.
struct Batch<R> {
    slots: Mutex<Slots<R>>,
    /// Signalled when `left` reaches zero.
    done: Condvar,
}

struct Slots<R> {
    /// One place for each item: what `f` returned, or what it panicked
    /// with.
    results: Vec<Option<thread::Result<R>>>,
    /// The jobs that have not stored their result yet.
    left: usize,
}

impl<R> Batch<R> {
    fn lock(&self) -> MutexGuard<'_, Slots<R>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
