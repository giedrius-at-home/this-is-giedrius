//! A thread pool: a fixed number of worker threads that take jobs from a
//! queue, so that a task costs a push and a pop and not the start of a
//! thread.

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
    // Milestone 4: your fields. The handles of the workers, to join them,
    // and what the pool shares with them: the queue of jobs and the
    // things to wait on. A job is a boxed closure:
    // `Box<dyn FnOnce() + Send + 'static>`.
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
        todo!("milestone 4: start the workers")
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
        todo!("milestone 7: the same pool, with its jobs in an Mpmc")
    }

    /// How many worker threads the pool has.
    pub fn workers(&self) -> usize {
        todo!("milestone 4: the number of workers")
    }

    /// Queue `job`. It runs once, on a worker, some time after this call
    /// returns.
    pub fn execute<F>(&self, job: F)
    where
        F: FnOnce() + Send + 'static,
    {
        todo!("milestone 4: box the job, queue it, wake a worker")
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
        todo!("milestone 4: sleep until every job that was submitted has ended")
    }

    /// How many jobs given to [`ThreadPool::execute`] have ended in a
    /// panic since the pool was made.
    pub fn panicked(&self) -> usize {
        todo!("milestone 4: the count of jobs that panicked")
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
        todo!(
            "milestone 5: one job for each item, the results in their places, and no return before the last job is done"
        )
    }
}
